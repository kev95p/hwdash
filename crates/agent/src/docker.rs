//! Contenedores Docker y Frigate.
//!
//! - Lista de contenedores (nombre, estado, salud, tiempo en marcha): API de
//!   Docker a través de un proxy de sólo lectura que únicamente permite
//!   `GET /containers/json` (ver `deploy/linux/docker-socket-proxy.compose.yaml`).
//!   El agente nunca toca el socket de Docker, que equivale a ser root.
//! - CPU, memoria y red de cada contenedor: cgroups v2 y `/proc/<pid>/net/dev`,
//!   legibles sin privilegios (sólo Linux; en otros sistemas quedan en `null`).
//! - Frigate: `GET /api/stats` de su API interna (puerto 5000 del contenedor,
//!   sin autenticación). Se indica por nombre de contenedor (su IP se toma de
//!   la lista de Docker, así sobrevive a recrearlo) o por URL.
//!
//! Todo corre en una tarea de fondo con timeouts; el muestreo sólo lee la
//! última foto, así que un Docker o un Frigate lentos no lo retrasan.

use hwdash_protocol::{
    Container, ContainerHealth, ContainerState, FrigateCamera, FrigateDetector, FrigateStats,
    MemUsage,
};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Cada cuántos ticks (1 s) se pide la lista a Docker y las stats a Frigate.
const LIST_EVERY: u32 = 5;
const HTTP_TIMEOUT: Duration = Duration::from_millis(1500);
/// Una foto más antigua que esto no se envía como actual.
const MAX_AGE: Duration = Duration::from_secs(10);
const MIB: f64 = 1024.0 * 1024.0;

/// Lo que devuelve la API de Docker para un contenedor, ya interpretado.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub id: String,
    pub name: String,
    pub state: ContainerState,
    pub health: Option<ContainerHealth>,
    pub uptime_s: Option<u64>,
    pub exit_code: Option<i64>,
    pub host_network: bool,
    pub ips: Vec<String>,
}

/// «Up 4 weeks (healthy)» -> (segundos aprox., salud).
pub fn parse_status(status: &str) -> (Option<u64>, Option<ContainerHealth>) {
    let health = if status.contains("(healthy)") {
        Some(ContainerHealth::Healthy)
    } else if status.contains("(unhealthy)") {
        Some(ContainerHealth::Unhealthy)
    } else if status.contains("health: starting") {
        Some(ContainerHealth::Starting)
    } else {
        None
    };
    let uptime = status.strip_prefix("Up ").and_then(|rest| {
        let rest = rest.split(" (").next().unwrap_or(rest).trim();
        let (n, unit) = if let Some(u) = rest.strip_prefix("Less than a ") {
            (0, u)
        } else if let Some(u) = rest
            .strip_prefix("About an ")
            .or_else(|| rest.strip_prefix("About a "))
            .or_else(|| rest.strip_prefix("an "))
            .or_else(|| rest.strip_prefix("a "))
        {
            (1, u)
        } else {
            let (num, u) = rest.split_once(' ')?;
            (num.parse::<u64>().ok()?, u)
        };
        let secs = match unit.trim_end_matches('s') {
            "second" => 1,
            "minute" => 60,
            "hour" => 3600,
            "day" => 86_400,
            "week" => 7 * 86_400,
            "month" => 30 * 86_400,
            "year" => 365 * 86_400,
            _ => return None,
        };
        Some(n * secs)
    });
    (uptime, health)
}

/// «Exited (137) 2 minutes ago» -> 137.
pub fn parse_exit_code(status: &str) -> Option<i64> {
    let rest = status.strip_prefix("Exited (")?;
    rest[..rest.find(')')?].trim().parse().ok()
}

fn parse_state(s: &str) -> ContainerState {
    serde_json::from_value(Value::String(s.to_ascii_lowercase())).unwrap_or(ContainerState::Other)
}

/// Respuesta de `GET /containers/json?all=1`.
pub fn parse_list(v: &Value) -> Vec<Listed> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let id = c.get("Id")?.as_str()?.to_string();
            let name = c
                .get("Names")
                .and_then(|n| n.get(0))
                .and_then(Value::as_str)
                .unwrap_or(&id[..12.min(id.len())])
                .trim_start_matches('/')
                .to_string();
            let state = parse_state(c.get("State").and_then(Value::as_str).unwrap_or(""));
            let status = c.get("Status").and_then(Value::as_str).unwrap_or("");
            let (uptime_s, health) = parse_status(status);
            let host_network = c
                .pointer("/HostConfig/NetworkMode")
                .and_then(Value::as_str)
                .is_some_and(|m| m == "host");
            let ips = c
                .pointer("/NetworkSettings/Networks")
                .and_then(Value::as_object)
                .map(|nets| {
                    nets.values()
                        .filter_map(|n| n.get("IPAddress")?.as_str())
                        .filter(|ip| !ip.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            Some(Listed {
                id,
                name,
                state,
                health,
                uptime_s: (state == ContainerState::Running)
                    .then_some(uptime_s)
                    .flatten(),
                exit_code: parse_exit_code(status),
                host_network,
                ips,
            })
        })
        .collect()
}

/// Respuesta de `GET /api/stats` de Frigate (0.14–0.17).
pub fn parse_frigate(v: &Value) -> FrigateStats {
    let num = |x: Option<&Value>| x.and_then(Value::as_f64);
    let cameras = v
        .get("cameras")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .map(|(name, c)| FrigateCamera {
                    name: name.clone(),
                    camera_fps: num(c.get("camera_fps")),
                    detection_fps: num(c.get("detection_fps")),
                    skipped_fps: num(c.get("skipped_fps")),
                })
                .collect()
        })
        .unwrap_or_default();
    let detectors = v
        .get("detectors")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .map(|(name, d)| FrigateDetector {
                    name: name.clone(),
                    inference_ms: num(d.get("inference_speed")),
                })
                .collect()
        })
        .unwrap_or_default();
    // {"amd-vaapi": {"gpu": "0.83%", "mem": "84.02%"}}
    let gpu_pct = v
        .get("gpu_usages")
        .and_then(Value::as_object)
        .and_then(|m| m.values().next())
        .and_then(|g| g.get("gpu"))
        .and_then(|g| match g {
            Value::String(s) => s.trim().trim_end_matches('%').trim().parse().ok(),
            other => other.as_f64(),
        });
    // Frigate da el almacenamiento en MiB.
    let recordings = v
        .pointer("/service/storage")
        .and_then(Value::as_object)
        .and_then(|m| m.get("/media/frigate/recordings"))
        .map(|r| MemUsage {
            used_bytes: num(r.get("used")).map(|x| (x * MIB) as u64),
            total_bytes: num(r.get("total")).map(|x| (x * MIB) as u64),
        });
    FrigateStats {
        cameras,
        detectors,
        gpu_pct,
        recordings,
    }
}

// ---------- cgroups (Linux) ----------

fn cgroup_dir(root: &Path, id: &str) -> Option<PathBuf> {
    [
        format!("sys/fs/cgroup/system.slice/docker-{id}.scope"), // driver systemd
        format!("sys/fs/cgroup/docker/{id}"),                    // driver cgroupfs
    ]
    .into_iter()
    .map(|p| root.join(p))
    .find(|p| p.is_dir())
}

fn kv(text: &str, key: &str) -> Option<u64> {
    text.lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(' ')?.trim().parse().ok())
}

/// Bytes recibidos y enviados por las interfaces de un netns (sin `lo`).
fn net_dev(text: &str) -> (u64, u64) {
    text.lines()
        .skip(2)
        .filter_map(|l| {
            let (iface, rest) = l.split_once(':')?;
            if iface.trim() == "lo" {
                return None;
            }
            let f: Vec<u64> = rest
                .split_whitespace()
                .filter_map(|x| x.parse().ok())
                .collect();
            Some((*f.first()?, *f.get(8)?))
        })
        .fold((0, 0), |(r, t), (a, b)| (r + a, t + b))
}

#[derive(Debug, Clone, Copy)]
struct Counters {
    at: Instant,
    cpu_usec: Option<u64>,
    net: Option<(u64, u64)>,
}

/// Lee contadores de un contenedor y devuelve (memoria, contadores).
fn read_counters(root: &Path, l: &Listed, now: Instant) -> (Option<u64>, Counters) {
    let Some(dir) = cgroup_dir(root, &l.id) else {
        return (
            None,
            Counters {
                at: now,
                cpu_usec: None,
                net: None,
            },
        );
    };
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).ok();
    let cpu_usec = read("cpu.stat").and_then(|t| kv(&t, "usage_usec"));
    // Como `docker stats`: memoria actual menos la caché inactiva.
    let mem = read("memory.current")
        .and_then(|t| t.trim().parse::<u64>().ok())
        .map(|cur| {
            let inactive = read("memory.stat")
                .and_then(|t| kv(&t, "inactive_file"))
                .unwrap_or(0);
            cur.saturating_sub(inactive)
        });
    let net = if l.host_network {
        None
    } else {
        read("cgroup.procs")
            .and_then(|t| t.lines().next().map(str::to_string))
            .and_then(|pid| std::fs::read_to_string(root.join(format!("proc/{pid}/net/dev"))).ok())
            .map(|t| net_dev(&t))
    };
    (
        mem,
        Counters {
            at: now,
            cpu_usec,
            net,
        },
    )
}

/// Estado entre ticks: contadores anteriores para calcular tasas.
#[derive(Default)]
pub struct Rates {
    prev: HashMap<String, Counters>,
}

impl Rates {
    /// Construye la lista final con CPU, memoria y red a partir de cgroups.
    pub fn measure(&mut self, root: &Path, list: &[Listed], now: Instant) -> Vec<Container> {
        let mut next = HashMap::new();
        let out = list
            .iter()
            .map(|l| {
                let running = l.state == ContainerState::Running;
                let (mem, cur) = if running {
                    read_counters(root, l, now)
                } else {
                    (
                        None,
                        Counters {
                            at: now,
                            cpu_usec: None,
                            net: None,
                        },
                    )
                };
                let prev = self.prev.get(&l.id);
                let dt = prev
                    .map(|p| now.duration_since(p.at).as_secs_f64())
                    .filter(|d| *d > 0.05);
                let cpu_pct = match (prev.and_then(|p| p.cpu_usec), cur.cpu_usec, dt) {
                    (Some(a), Some(b), Some(dt)) if b >= a => {
                        Some((b - a) as f64 / 1e6 / dt * 100.0)
                    }
                    _ => None,
                };
                let (rx, tx) = match (prev.and_then(|p| p.net), cur.net, dt) {
                    (Some((r0, t0)), Some((r1, t1)), Some(dt)) if r1 >= r0 && t1 >= t0 => {
                        (Some((r1 - r0) as f64 / dt), Some((t1 - t0) as f64 / dt))
                    }
                    _ => (None, None),
                };
                if running {
                    next.insert(l.id.clone(), cur);
                }
                Container {
                    name: l.name.clone(),
                    state: l.state,
                    health: l.health,
                    uptime_s: l.uptime_s,
                    exit_code: l.exit_code,
                    cpu_pct,
                    mem_bytes: mem,
                    net_rx_bytes_per_s: rx,
                    net_tx_bytes_per_s: tx,
                }
            })
            .collect();
        self.prev = next;
        out
    }
}

// ---------- tarea de fondo ----------

#[derive(Debug, Clone, Default)]
pub struct DockerSnapshot {
    /// `None` si Docker no respondió (el agente sigue enviando `[]`).
    pub containers: Option<Vec<Container>>,
    pub frigate: Option<FrigateStats>,
    pub frigate_ok: bool,
}

type Slot = Arc<Mutex<Option<(Instant, DockerSnapshot)>>>;

pub struct DockerView {
    pub containers: Vec<Container>,
    pub frigate: Option<FrigateStats>,
    pub sources: Vec<(String, String)>,
}

/// Base de la API de Frigate y cámaras que ha listado (para servir imágenes
/// sólo de cámaras conocidas, nunca de una ruta arbitraria).
type FrigateTarget = Arc<Mutex<Option<(String, Vec<String>)>>>;

pub struct DockerWatch {
    slot: Slot,
    frigate_configured: bool,
    target: FrigateTarget,
    http: reqwest::Client,
}

/// Tamaño máximo de una imagen de cámara reenviada.
const MAX_IMAGE: usize = 4 * 1024 * 1024;

impl DockerWatch {
    /// `docker_url`: el proxy (p. ej. `http://127.0.0.1:2375`).
    /// `frigate`: nombre del contenedor de Frigate o URL de su API.
    pub fn start(docker_url: String, frigate: Option<String>) -> Self {
        let slot: Slot = Arc::new(Mutex::new(None));
        let target: FrigateTarget = Arc::new(Mutex::new(None));
        let frigate_configured = frigate.is_some();
        tokio::spawn(run(
            docker_url.trim_end_matches('/').to_string(),
            frigate,
            slot.clone(),
            target.clone(),
        ));
        Self {
            slot,
            frigate_configured,
            target,
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(3))
                .build()
                .expect("cliente HTTP"),
        }
    }

    /// Última imagen de una cámara de Frigate (`/api/{cámara}/latest.jpg`).
    /// Sólo cámaras que Frigate ha listado en sus estadísticas.
    pub async fn frigate_image(&self, camera: &str) -> Result<(String, Vec<u8>), (u16, String)> {
        let base = {
            let t = self.target.lock().unwrap();
            match t.as_ref() {
                None => return Err((503, "Frigate no disponible".into())),
                Some((_, cams)) if !cams.iter().any(|c| c == camera) => {
                    return Err((404, "cámara desconocida".into()));
                }
                Some((base, _)) => base.clone(),
            }
        };
        let r = self
            .http
            .get(format!("{base}/api/{camera}/latest.jpg?h=480"))
            .send()
            .await
            .map_err(|e| (502, e.to_string()))?;
        if !r.status().is_success() {
            return Err((
                502,
                format!("Frigate respondió HTTP {}", r.status().as_u16()),
            ));
        }
        let ct = r
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        if !ct.starts_with("image/") {
            return Err((502, format!("Frigate no devolvió una imagen ({ct})")));
        }
        let body = r.bytes().await.map_err(|e| (502, e.to_string()))?;
        if body.len() > MAX_IMAGE {
            return Err((502, "imagen demasiado grande".into()));
        }
        Ok((ct, body.to_vec()))
    }

    /// Última foto para la muestra: contenedores, Frigate y entradas de `sources`.
    pub fn latest(&self) -> DockerView {
        let snap = self
            .slot
            .lock()
            .unwrap()
            .clone()
            .filter(|(at, _)| at.elapsed() < MAX_AGE)
            .map(|(_, s)| s)
            .unwrap_or_default();
        let mut src = vec![(
            "containers".to_string(),
            if snap.containers.is_some() {
                "docker".to_string()
            } else {
                "error: Docker no responde".to_string()
            },
        )];
        let frigate = if self.frigate_configured {
            src.push((
                "frigate".into(),
                if snap.frigate_ok {
                    "frigate".into()
                } else {
                    "error: Frigate no responde".into()
                },
            ));
            Some(snap.frigate.unwrap_or_default())
        } else {
            None
        };
        // Con Docker configurado siempre hay lista (vacía si no responde):
        // así el dashboard mantiene la vista de servidor.
        DockerView {
            containers: snap.containers.unwrap_or_default(),
            frigate,
            sources: src,
        }
    }
}

async fn get_json(http: &reqwest::Client, url: &str) -> Result<Value, String> {
    let r = http.get(url).send().await.map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!("HTTP {}", r.status().as_u16()));
    }
    r.json::<Value>().await.map_err(|e| e.to_string())
}

fn frigate_url(spec: &str, list: &[Listed]) -> Option<String> {
    if spec.starts_with("http://") || spec.starts_with("https://") {
        let base = spec.trim_end_matches('/');
        return Some(if base.ends_with("/api/stats") {
            base.to_string()
        } else {
            format!("{base}/api/stats")
        });
    }
    let ip = list.iter().find(|l| l.name == spec)?.ips.first()?;
    Some(format!("http://{ip}:5000/api/stats"))
}

async fn run(docker_url: String, frigate: Option<String>, slot: Slot, target: FrigateTarget) {
    let http = reqwest::Client::builder()
        .timeout(HTTP_TIMEOUT)
        .connect_timeout(HTTP_TIMEOUT)
        .build()
        .expect("cliente HTTP");
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut n: u32 = 0;
    let mut list: Option<Vec<Listed>> = None;
    let mut rates = Rates::default();
    let mut frigate_stats: Option<(Instant, FrigateStats)> = None;
    let (mut docker_ok, mut frigate_ok): (Option<bool>, Option<bool>) = (None, None);

    loop {
        tick.tick().await;
        if n.is_multiple_of(LIST_EVERY) {
            match get_json(&http, &format!("{docker_url}/containers/json?all=1")).await {
                Ok(v) => {
                    list = Some(parse_list(&v));
                    if docker_ok != Some(true) {
                        tracing::info!(
                            "Docker: {} contenedores ({docker_url})",
                            list.as_ref().map_or(0, Vec::len)
                        );
                        docker_ok = Some(true);
                    }
                }
                Err(e) => {
                    list = None;
                    if docker_ok != Some(false) {
                        tracing::warn!("Docker no responde en {docker_url}: {e}");
                        docker_ok = Some(false);
                    }
                }
            }
            if let Some(spec) = &frigate {
                let url = frigate_url(spec, list.as_deref().unwrap_or(&[]));
                let result = match &url {
                    Some(u) => get_json(&http, u).await.map(|v| parse_frigate(&v)),
                    None => Err(format!("no se encontró el contenedor «{spec}»")),
                };
                match result {
                    Ok(f) => {
                        if let Some(u) = &url {
                            *target.lock().unwrap() = Some((
                                u.trim_end_matches("/api/stats").to_string(),
                                f.cameras.iter().map(|c| c.name.clone()).collect(),
                            ));
                        }
                        frigate_stats = Some((Instant::now(), f));
                        if frigate_ok != Some(true) {
                            tracing::info!("Frigate: {}", url.as_deref().unwrap_or("?"));
                            frigate_ok = Some(true);
                        }
                    }
                    Err(e) => {
                        if frigate_ok != Some(false) {
                            tracing::warn!("Frigate no responde ({spec}): {e}");
                            frigate_ok = Some(false);
                        }
                    }
                }
            }
        }
        n = n.wrapping_add(1);

        let containers = match list.clone() {
            Some(l) => {
                // Lecturas de /sys y /proc: rápidas, pero fuera del runtime.
                let mut r = std::mem::take(&mut rates);
                let task = tokio::task::spawn_blocking(move || {
                    let out = r.measure(Path::new("/"), &l, Instant::now());
                    (r, out)
                });
                match tokio::time::timeout(Duration::from_millis(800), task).await {
                    Ok(Ok((r, out))) => {
                        rates = r;
                        Some(out)
                    }
                    _ => None,
                }
            }
            None => None,
        };
        let fresh_frigate = frigate_stats
            .as_ref()
            .filter(|(at, _)| at.elapsed() < Duration::from_secs(30))
            .map(|(_, f)| f.clone());
        *slot.lock().unwrap() = Some((
            Instant::now(),
            DockerSnapshot {
                containers,
                frigate_ok: fresh_frigate.is_some(),
                frigate: fresh_frigate,
            },
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_docker_status_text() {
        use ContainerHealth::*;
        assert_eq!(
            parse_status("Up 4 weeks (healthy)"),
            (Some(4 * 7 * 86_400), Some(Healthy))
        );
        assert_eq!(parse_status("Up About an hour"), (Some(3600), None));
        assert_eq!(parse_status("Up Less than a second"), (Some(0), None));
        assert_eq!(
            parse_status("Up 3 minutes (health: starting)"),
            (Some(180), Some(Starting))
        );
        assert_eq!(
            parse_status("Up 2 hours (unhealthy)"),
            (Some(7200), Some(Unhealthy))
        );
        assert_eq!(parse_status("Exited (1) 2 minutes ago"), (None, None));
        assert_eq!(parse_status("Restarting (1) 5 seconds ago"), (None, None));
    }

    #[test]
    fn parses_container_list() {
        let v = json!([
            {"Id": "abc123", "Names": ["/frigate"], "State": "running", "Status": "Up 4 weeks (healthy)",
             "HostConfig": {"NetworkMode": "my-shared-net"},
             "NetworkSettings": {"Networks": {"my-shared-net": {"IPAddress": "172.18.0.3"}}}},
            {"Id": "def456", "Names": ["/homeassistant"], "State": "running", "Status": "Up 4 weeks",
             "HostConfig": {"NetworkMode": "host"}, "NetworkSettings": {"Networks": {"host": {"IPAddress": ""}}}},
            {"Id": "0123456789abcdef", "Names": [], "State": "exited", "Status": "Exited (0) 3 days ago"}
        ]);
        let l = parse_list(&v);
        assert_eq!(l[0].name, "frigate");
        assert_eq!(l[0].ips, vec!["172.18.0.3"]);
        assert_eq!(l[0].health, Some(ContainerHealth::Healthy));
        assert!(l[1].host_network && l[1].ips.is_empty());
        assert_eq!(l[2].name, "0123456789ab");
        assert_eq!(l[2].state, ContainerState::Exited);
        assert_eq!(l[2].uptime_s, None);
        assert_eq!(l[2].exit_code, Some(0));
        assert_eq!(parse_exit_code("Exited (137) 2 minutes ago"), Some(137));
        assert_eq!(parse_exit_code("Up 2 hours"), None);
        assert_eq!(
            frigate_url("frigate", &l).as_deref(),
            Some("http://172.18.0.3:5000/api/stats")
        );
        assert_eq!(
            frigate_url("http://nvr:5000/", &l).as_deref(),
            Some("http://nvr:5000/api/stats")
        );
        assert_eq!(frigate_url("noexiste", &l), None);
    }

    #[test]
    fn parses_frigate_stats() {
        let v = json!({
            "cameras": {"frente": {"camera_fps": 5.1, "detection_fps": 0.0, "skipped_fps": 0.0}},
            "detectors": {"coral": {"inference_speed": 7.99, "temperature": null}},
            "gpu_usages": {"amd-vaapi": {"gpu": "0.83%", "mem": "84.02%"}},
            "service": {"storage": {"/media/frigate/recordings": {"used": 181149.3, "total": 936737.1}}}
        });
        let f = parse_frigate(&v);
        assert_eq!(f.cameras[0].name, "frente");
        assert_eq!(f.cameras[0].camera_fps, Some(5.1));
        assert_eq!(f.detectors[0].inference_ms, Some(7.99));
        assert_eq!(f.gpu_pct, Some(0.83));
        let r = f.recordings.unwrap();
        assert_eq!(r.total_bytes, Some((936737.1 * MIB) as u64));
    }

    #[test]
    fn rates_from_cgroup_counters() {
        let root = std::env::temp_dir().join(format!("hwdash-docker-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let cg = root.join("sys/fs/cgroup/system.slice/docker-abc.scope");
        std::fs::create_dir_all(&cg).unwrap();
        std::fs::create_dir_all(root.join("proc/42/net")).unwrap();
        let put = |p: &Path, s: &str| std::fs::write(p, s).unwrap();
        put(&cg.join("cpu.stat"), "usage_usec 1000000\nuser_usec 1\n");
        put(&cg.join("memory.current"), "7447281664\n");
        put(
            &cg.join("memory.stat"),
            "anon 1\ninactive_file 4514439168\n",
        );
        put(&cg.join("cgroup.procs"), "42\n43\n");
        let dev = "Inter-| Receive\n face |bytes\n    lo: 500 1 0 0 0 0 0 0 500 1 0 0 0 0 0 0\n  eth0: 1000 5 0 0 0 0 0 0 2000 7 0 0 0 0 0 0\n";
        put(&root.join("proc/42/net/dev"), dev);

        let l = Listed {
            id: "abc".into(),
            name: "frigate".into(),
            state: ContainerState::Running,
            health: None,
            uptime_s: Some(60),
            exit_code: None,
            host_network: false,
            ips: vec![],
        };
        let mut r = Rates::default();
        let t0 = Instant::now();
        let first = r.measure(&root, std::slice::from_ref(&l), t0);
        assert_eq!(first[0].cpu_pct, None, "sin delta todavía");
        assert_eq!(first[0].mem_bytes, Some(7447281664 - 4514439168));

        put(&cg.join("cpu.stat"), "usage_usec 1680000\n");
        put(
            &root.join("proc/42/net/dev"),
            &dev.replace("1000 5", "4000 5").replace("2000 7", "2500 7"),
        );
        let second = r.measure(&root, std::slice::from_ref(&l), t0 + Duration::from_secs(1));
        let c = &second[0];
        assert!((c.cpu_pct.unwrap() - 68.0).abs() < 1e-6, "{:?}", c.cpu_pct);
        assert_eq!(
            (c.net_rx_bytes_per_s, c.net_tx_bytes_per_s),
            (Some(3000.0), Some(500.0))
        );

        let host = Listed {
            host_network: true,
            ..l
        };
        let third = r.measure(&root, &[host], t0 + Duration::from_secs(2));
        assert_eq!(
            third[0].net_rx_bytes_per_s, None,
            "network_mode: host no tiene red propia"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
