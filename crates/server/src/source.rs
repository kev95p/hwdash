//! Fuentes de muestras: un agente remoto por HTTP o el simulador.

use crate::config::{MockScenario, SourceConfig};
use hwdash_protocol::*;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub enum Source {
    Agent(AgentSource),
    Mock(MockSource),
}

impl Source {
    pub fn from_config(cfg: &SourceConfig, timeout: Duration) -> Self {
        match cfg {
            SourceConfig::Agent { url, token, .. } => {
                Source::Agent(AgentSource::new(url.clone(), token.clone(), timeout))
            }
            SourceConfig::Mock { scenario } => Source::Mock(MockSource::new(*scenario)),
        }
    }

    /// Etiqueta legible para logs y para la API.
    pub fn describe(&self) -> (String, String) {
        match self {
            Source::Agent(a) => ("agent".into(), a.url.clone()),
            Source::Mock(m) => ("mock".into(), format!("{:?}", m.scenario).to_lowercase()),
        }
    }

    /// Cliente para pedir imágenes de cámaras de Frigate a este equipo.
    pub fn camera_fetcher(&self) -> CameraFetcher {
        match self {
            Source::Agent(a) => CameraFetcher::Agent {
                base: a.url.trim_end_matches("/v1/sample").to_string(),
                token: a.token.clone(),
                http: a.http.clone(),
            },
            Source::Mock(_) => CameraFetcher::Mock,
        }
    }

    /// Obtiene una muestra. El llamador aplica el timeout global.
    pub async fn fetch(&mut self) -> Result<Sample, String> {
        let mut s = match self {
            Source::Agent(a) => a.fetch().await?,
            Source::Mock(m) => m.fetch().await?,
        };
        if s.schema != SCHEMA_VERSION {
            return Err(format!(
                "esquema {} no soportado (se espera {SCHEMA_VERSION})",
                s.schema
            ));
        }
        s.sanitize();
        Ok(s)
    }
}

pub struct AgentSource {
    url: String,
    token: Option<String>,
    http: reqwest::Client,
}

impl AgentSource {
    fn new(url: String, token: Option<String>, timeout: Duration) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(timeout)
            .timeout(timeout)
            // Tras una suspensión del equipo, las conexiones keep-alive quedan
            // medio abiertas: no reutilizarlas durante mucho tiempo.
            .pool_idle_timeout(Duration::from_secs(5))
            .pool_max_idle_per_host(1)
            .tcp_nodelay(true)
            .build()
            .expect("cliente HTTP");
        Self {
            url,
            token: token.filter(|t| !t.is_empty()),
            http,
        }
    }

    async fn fetch(&self) -> Result<Sample, String> {
        let mut req = self.http.get(&self.url);
        if let Some(t) = &self.token {
            req = req.bearer_auth(t);
        }
        let resp = req.send().await.map_err(describe_reqwest)?;
        let status = resp.status();
        if !status.is_success() {
            return Err(format!("el agente respondió HTTP {}", status.as_u16()));
        }
        resp.json::<Sample>()
            .await
            .map_err(|e| format!("respuesta inválida: {e}"))
    }
}

/// Pide la última imagen de una cámara de Frigate al agente del equipo
/// (`GET /v1/frigate/{camera}/latest.jpg`, con el token del agente).
pub enum CameraFetcher {
    Agent {
        base: String,
        token: Option<String>,
        http: reqwest::Client,
    },
    /// Modo simulado: una imagen SVG con el nombre de la cámara.
    Mock,
}

/// Nombre de cámara aceptable en una URL (Frigate usa `[a-zA-Z0-9_-]`).
pub fn valid_camera(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl CameraFetcher {
    /// (content-type, bytes). El nombre ya debe estar validado.
    pub async fn latest(&self, camera: &str) -> Result<(String, Vec<u8>), String> {
        match self {
            CameraFetcher::Agent { base, token, http } => {
                let mut req = http
                    .get(format!("{base}/v1/frigate/{camera}/latest.jpg"))
                    .timeout(Duration::from_secs(4));
                if let Some(t) = token {
                    req = req.bearer_auth(t);
                }
                let r = req.send().await.map_err(describe_reqwest)?;
                if !r.status().is_success() {
                    return Err(format!("el agente respondió HTTP {}", r.status().as_u16()));
                }
                let ct = r
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("image/jpeg")
                    .to_string();
                let body = r.bytes().await.map_err(|e| e.to_string())?;
                Ok((ct, body.to_vec()))
            }
            CameraFetcher::Mock => {
                let secs = std::time::SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs() % 60)
                    .unwrap_or(0);
                let svg = format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" width="640" height="360" viewBox="0 0 640 360"><rect width="640" height="360" fill="#1b2330"/><circle cx="{x}" cy="200" r="40" fill="#4da3ff"/><text x="24" y="48" fill="#eef2f7" font-family="sans-serif" font-size="32">{camera} (simulada)</text></svg>"##,
                    x = 80 + secs * 8
                );
                Ok(("image/svg+xml".into(), svg.into_bytes()))
            }
        }
    }
}

fn describe_reqwest(e: reqwest::Error) -> String {
    if e.is_timeout() {
        "tiempo de espera agotado".into()
    } else if e.is_connect() {
        "no se pudo conectar".into()
    } else {
        e.to_string()
    }
}

/// Generador de datos simulados. Es determinista salvo por el tiempo, para que
/// la interfaz se pueda probar sin otro equipo.
pub struct MockSource {
    scenario: MockScenario,
    start: Instant,
    rng: u64,
}

const GIB: u64 = 1024 * 1024 * 1024;
const MIB: u64 = 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Router,
    Alerts,
    Server,
    Full,
    Partial,
    Unified,
    Offline,
}

impl MockSource {
    pub fn new(scenario: MockScenario) -> Self {
        Self {
            scenario,
            start: Instant::now(),
            rng: 0x9E37_79B9_7F4A_7C15,
        }
    }

    fn noise(&mut self) -> f64 {
        // xorshift64*: suficiente para ruido visual.
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let v = self.rng.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (v >> 11) as f64 / (1u64 << 53) as f64 - 0.5
    }

    fn phase(&self, t: f64) -> Phase {
        match self.scenario {
            MockScenario::Full => Phase::Full,
            MockScenario::Partial => Phase::Partial,
            MockScenario::Unified => Phase::Unified,
            MockScenario::Flaky => {
                if t % 30.0 >= 20.0 {
                    Phase::Offline
                } else {
                    Phase::Full
                }
            }
            MockScenario::Server => Phase::Server,
            MockScenario::Router => Phase::Router,
            MockScenario::Alerts => Phase::Alerts,
            MockScenario::Cycle => match ((t / 15.0) as u64) % 4 {
                0 => Phase::Full,
                1 => Phase::Partial,
                2 => Phase::Unified,
                _ => Phase::Offline,
            },
        }
    }

    async fn fetch(&mut self) -> Result<Sample, String> {
        let t = self.start.elapsed().as_secs_f64();
        let phase = self.phase(t);
        if phase == Phase::Offline {
            // Igual que un equipo apagado: no responde y salta el timeout.
            tokio::time::sleep(Duration::from_secs(30)).await;
            return Err("simulado: equipo sin respuesta".into());
        }
        Ok(self.build(t, phase))
    }

    fn build(&mut self, t: f64, phase: Phase) -> Sample {
        let cpu_u = (32.0 + 22.0 * (t / 7.0).sin() + 9.0 * (t / 1.7).sin() + 8.0 * self.noise())
            .clamp(1.0, 100.0);
        let gpu_u = (58.0 + 38.0 * (t / 11.0).sin() + 6.0 * self.noise()).clamp(0.0, 100.0);
        let ram_used = (15.2 + 1.5 * (t / 23.0).sin()) * GIB as f64;
        let vram_used = (5.5 + 3.5 * (t / 13.0).sin()) * GIB as f64;
        let captured_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let mut s = Sample {
            schema: SCHEMA_VERSION,
            host: HostInfo {
                name: "PC-SIMULADO".into(),
                os: Os::Windows,
                os_version: Some("Windows 11 (simulado)".into()),
                agent: Some("hwdash-mock".into()),
            },
            captured_at_ms,
            cpu: CpuMetrics {
                name: Some("AMD Ryzen 5 9600X".into()),
                usage_pct: Some(cpu_u),
                temp_c: Some(42.0 + 0.38 * cpu_u + self.noise()),
                power_w: Some(22.0 + 0.62 * cpu_u + 2.0 * self.noise()),
            },
            gpus: vec![GpuMetrics {
                name: Some("NVIDIA GeForce RTX 5070 Ti".into()),
                vendor: GpuVendor::Nvidia,
                usage_pct: Some(gpu_u),
                temp_c: Some(36.0 + 0.36 * gpu_u + self.noise()),
                power_w: Some(28.0 + 2.6 * gpu_u + 4.0 * self.noise()),
                vram: Some(MemUsage {
                    used_bytes: Some(vram_used as u64),
                    total_bytes: Some(16303 * MIB),
                }),
            }],
            memory: MemoryMetrics {
                used_bytes: Some(ram_used as u64),
                total_bytes: Some(32 * GIB),
                unified: false,
            },
            sources: [("all".to_string(), "mock".to_string())].into(),
            network: Some(NetworkMetrics {
                rx_bytes_per_s: Some((2.4 + (t / 5.0).sin()) * MIB as f64),
                tx_bytes_per_s: Some((0.4 + 0.2 * (t / 7.0).sin()) * MIB as f64),
            }),
            disk: Some(MemUsage {
                used_bytes: Some(412 * GIB),
                total_bytes: Some(931 * GIB),
            }),
            containers: None,
            frigate: None,
            router: None,
        };

        match phase {
            Phase::Router => {
                s.host.name = "ROUTER-SIMULADO".into();
                s.host.os = Os::Linux;
                s.host.os_version = Some("OpenWrt (simulado)".into());
                s.cpu.name = Some("MediaTek MT7987".into());
                s.gpus.clear();
                s.router = Some(RouterMetrics {
                    wan_up: Some(true),
                    clients: Some(
                        (0..21)
                            .map(|i| RouterClient {
                                id: format!("cliente-{i}"),
                                name: format!("Dispositivo de la red {i:02}"),
                                ip: Some(format!("192.0.2.{}", 10 + i)),
                                rx_bytes_per_s: Some(
                                    (21 - i) as f64 * (20000.0 + 10000.0 * (t / 5.0).sin()),
                                ),
                                tx_bytes_per_s: Some((i + 1) as f64 * 2000.0),
                            })
                            .collect(),
                    ),
                });
            }
            Phase::Partial => {
                s.network = None;
                s.host.name = "PC-SIN-LHM".into();
                s.cpu.temp_c = None;
                s.cpu.power_w = None;
                let g = &mut s.gpus[0];
                g.name = Some("AMD Radeon RX 7800 XT".into());
                g.vendor = GpuVendor::Amd;
                g.power_w = None;
                g.vram = Some(MemUsage {
                    used_bytes: None,
                    total_bytes: Some(16 * GIB),
                });
            }
            Phase::Unified => {
                s.host = HostInfo {
                    name: "MacBook-Pro".into(),
                    os: Os::Macos,
                    os_version: Some("macOS (simulado)".into()),
                    agent: Some("hwdash-mock".into()),
                };
                s.cpu.name = Some("Apple M4 Pro".into());
                s.cpu.temp_c = None;
                s.cpu.power_w = Some(4.0 + 0.25 * cpu_u);
                let g = &mut s.gpus[0];
                g.name = Some("Apple M4 Pro GPU".into());
                g.vendor = GpuVendor::Apple;
                g.temp_c = None;
                g.power_w = Some(1.0 + 0.2 * gpu_u);
                g.vram = None;
                s.memory = MemoryMetrics {
                    used_bytes: Some((14.0 * GIB as f64) as u64),
                    total_bytes: Some(24 * GIB),
                    unified: true,
                };
            }
            Phase::Server => self.server(&mut s, t),
            Phase::Alerts => {
                s.host.name = "PC-CALIENTE".into();
                s.cpu.temp_c = Some(88.0 + self.noise());
                let g = &mut s.gpus[0];
                g.usage_pct = Some(99.0);
                g.temp_c = Some(92.0 + self.noise());
                g.power_w = Some(298.0);
                s.disk = Some(MemUsage {
                    used_bytes: Some(894 * GIB),
                    total_bytes: Some(931 * GIB),
                });
            }
            _ => {}
        }
        s
    }

    /// Beelink con Ryzen 5 5560U, APU y contenedores (vista «Servidor»).
    fn server(&mut self, s: &mut Sample, t: f64) {
        s.host = HostInfo {
            name: "servidor-simulado".into(),
            os: Os::Linux,
            os_version: Some("Linux (Ubuntu 26.04)".into()),
            agent: Some("hwdash-mock".into()),
        };
        s.cpu.name = Some("AMD Ryzen 5 5560U".into());
        s.cpu.usage_pct = Some((7.0 + 3.0 * (t / 5.0).sin() + self.noise()).max(0.5));
        s.cpu.temp_c = Some(58.0 + self.noise());
        s.cpu.power_w = Some(4.2 + self.noise());
        s.gpus = vec![GpuMetrics {
            name: Some("AMD Radeon Vega Series".into()),
            vendor: GpuVendor::Amd,
            usage_pct: Some(0.0),
            temp_c: Some(56.0),
            power_w: Some(3.0),
            vram: None,
        }];
        s.memory = MemoryMetrics {
            used_bytes: Some((4.6 * GIB as f64) as u64),
            total_bytes: Some(16 * GIB),
            unified: true,
        };
        s.disk = Some(MemUsage {
            used_bytes: Some(177 * GIB),
            total_bytes: Some(915 * GIB),
        });
        const WEEK: u64 = 7 * 86_400;
        let unhealthy = (t / 20.0) as u64 % 2 == 1;
        // (nombre, CPU % de un núcleo, MiB, KB/s ↓, KB/s ↑, en marcha desde)
        let table: [(&str, f64, u64, f64, f64, u64); 11] = [
            ("frigate", 68.0, 2790, 3100.0, 95.0, 4 * WEEK),
            ("gitea-private-postgres-1", 5.0, 50, 2.0, 3.0, 4 * WEEK),
            ("gitea-private-mirror-1", 0.7, 112, 0.5, 0.1, 4 * WEEK),
            ("uptime-kuma", 0.5, 118, 0.3, 0.2, 4 * WEEK),
            ("gitea-private-gitea-1", 0.2, 1135, 1.2, 0.4, 4 * WEEK),
            ("traefik", 0.1, 32, 18.0, 17.0, 4 * WEEK),
            (
                "n8n",
                0.1,
                278,
                0.1,
                0.1,
                if unhealthy { 95 } else { 4 * WEEK },
            ),
            ("mosquitto", 0.1, 4, 4.0, 5.0, 4 * WEEK),
            ("homeassistant", 0.0, 495, 0.0, 0.0, 4 * WEEK),
            ("code-server", 0.0, 41, 0.0, 0.0, 4 * WEEK),
            ("glance", 0.0, 8, 0.0, 0.0, 4 * WEEK),
        ];
        let mut containers: Vec<Container> = table
            .iter()
            .map(|&(name, cpu, mib, rx, tx, up)| {
                let wobble = 1.0 + 0.15 * self.noise();
                Container {
                    name: name.into(),
                    state: ContainerState::Running,
                    health: match name {
                        "n8n" if unhealthy => Some(ContainerHealth::Unhealthy),
                        "glance" | "traefik" | "homeassistant" | "code-server" | "n8n"
                        | "mosquitto" => None,
                        _ => Some(ContainerHealth::Healthy),
                    },
                    uptime_s: Some(up),
                    exit_code: None,
                    cpu_pct: Some(cpu * wobble),
                    mem_bytes: Some(mib * MIB),
                    net_rx_bytes_per_s: (name != "homeassistant").then_some(rx * 1024.0 * wobble),
                    net_tx_bytes_per_s: (name != "homeassistant").then_some(tx * 1024.0 * wobble),
                }
            })
            .collect();
        for (name, code) in [("backup-nocturno", 0), ("importador", 1)] {
            containers.push(Container {
                name: name.into(),
                state: ContainerState::Exited,
                health: None,
                uptime_s: None,
                exit_code: Some(code),
                cpu_pct: None,
                mem_bytes: None,
                net_rx_bytes_per_s: None,
                net_tx_bytes_per_s: None,
            });
        }
        s.containers = Some(containers);
        let mut cam = |name: &str, det: f64| FrigateCamera {
            name: name.into(),
            camera_fps: Some(5.0 + 0.1 * self.noise().abs()),
            detection_fps: Some(det),
            skipped_fps: Some(0.0),
        };
        s.frigate = Some(FrigateStats {
            cameras: vec![cam("frente", 0.0), cam("lado", 5.1), cam("patio", 6.4)],
            detectors: vec![FrigateDetector {
                name: "coral".into(),
                inference_ms: Some(8.0 + self.noise()),
            }],
            gpu_pct: Some(0.8),
            recordings: Some(MemUsage {
                used_bytes: Some(177 * GIB),
                total_bytes: Some(915 * GIB),
            }),
        });
        s.sources.insert("containers".into(), "mock".into());
        s.sources.insert("frigate".into(), "mock".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_names_are_restricted() {
        assert!(valid_camera("patio"));
        assert!(valid_camera("cam_2-norte"));
        assert!(!valid_camera(""));
        assert!(!valid_camera("../api/config"));
        assert!(!valid_camera("patio?h=1"));
        assert!(!valid_camera(&"a".repeat(65)));
    }

    #[test]
    fn cycle_covers_all_phases() {
        let m = MockSource::new(MockScenario::Cycle);
        assert_eq!(m.phase(1.0), Phase::Full);
        assert_eq!(m.phase(16.0), Phase::Partial);
        assert_eq!(m.phase(31.0), Phase::Unified);
        assert_eq!(m.phase(46.0), Phase::Offline);
        assert_eq!(m.phase(61.0), Phase::Full);
    }

    #[test]
    fn unified_has_no_vram() {
        let mut m = MockSource::new(MockScenario::Unified);
        let s = m.build(3.0, Phase::Unified);
        assert!(s.memory.unified);
        assert!(s.gpus[0].vram.is_none());
    }
}
