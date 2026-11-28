//! Bucle de captura: pide una muestra por intervalo, nunca solapa peticiones,
//! mantiene el historial en memoria y difunde cada actualización por SSE.
//! Hay un [`Collector`] por equipo, todos agrupados en un [`Hub`] con un único
//! canal de difusión; cada mensaje lleva el `id` (posición) de su equipo.
//!
//! Los tiempos (`t_ms`, `server_time_ms`, `received_at_ms`) son milisegundos
//! monotónicos desde el arranque del servicio. La Orange Pi no tiene RTC y su
//! reloj de pared puede saltar al sincronizar por NTP; el reloj monotónico no.

use crate::config::Config;
use crate::source::{CameraFetcher, Source};
use hwdash_protocol::{Container, Sample};
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{RwLock, broadcast};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LinkStatus {
    /// Aún no ha llegado ninguna muestra y no ha vencido `stale_after_ms`.
    Connecting,
    Connected,
    Disconnected,
}

/// Un punto del gráfico. `null` deja un hueco.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct HistoryPoint {
    pub t_ms: u64,
    pub cpu: Option<f64>,
    pub gpu: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Latest {
    pub sample: Sample,
    pub received_at_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SourceInfo {
    pub kind: String,
    pub label: String,
}

/// Estado completo de un equipo.
#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub id: usize,
    pub status: LinkStatus,
    pub server_time_ms: u64,
    pub latest: Option<Latest>,
    pub last_error: Option<String>,
    pub history: Vec<HistoryPoint>,
    pub source: SourceInfo,
    pub interval_ms: u64,
    pub stale_after_ms: u64,
    pub history_seconds: u64,
}

/// Actualización por tick de un equipo (sin historial).
#[derive(Debug, Clone, Serialize)]
pub struct Update {
    pub id: usize,
    pub status: LinkStatus,
    pub server_time_ms: u64,
    pub latest: Option<Latest>,
    pub last_error: Option<String>,
    pub point: HistoryPoint,
}

/// Un punto del historial de un contenedor (`GET /api/sources/{id}/containers/{name}`).
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct ContainerPoint {
    pub t_ms: u64,
    pub cpu: Option<f64>,
    pub mem: Option<u64>,
    pub rx: Option<f64>,
    pub tx: Option<f64>,
}

struct Inner {
    status: LinkStatus,
    latest: Option<Latest>,
    last_success_ms: Option<u64>,
    last_error: Option<String>,
    history: VecDeque<HistoryPoint>,
    /// Contenedores de cada tick (`None` = fallo: hueco). Sólo se envía bajo
    /// demanda, para que el snapshot inicial siga siendo pequeño.
    ct_history: VecDeque<(u64, Option<Arc<Vec<Container>>>)>,
}

pub struct Collector {
    id: usize,
    /// Común a todos los colectores: los `t_ms` de distintos equipos son comparables.
    started: Instant,
    cfg: Config,
    source_info: SourceInfo,
    inner: RwLock<Inner>,
    tx: broadcast::Sender<Arc<Update>>,
}

/// Estado de todos los equipos: `GET /api/state` y primer evento SSE.
#[derive(Debug, Clone, Serialize)]
pub struct HubSnapshot {
    /// Compilación del servidor (commit); la pantalla la compara con la de
    /// cada agente para avisar de agentes desactualizados.
    pub build: &'static str,
    pub server_time_ms: u64,
    pub rotate_seconds: u64,
    pub sources: Vec<Snapshot>,
}

pub struct Hub {
    started: Instant,
    rotate_seconds: u64,
    pub collectors: Vec<Arc<Collector>>,
    /// Uno por equipo, en el mismo orden: imágenes de cámaras de Frigate.
    pub cameras: Vec<CameraFetcher>,
    /// Pantalla encendida (true) o apagada. La aplica `screen-daemon` en la
    /// sesión del kiosco, que escucha `/api/screen/events`.
    pub screen: tokio::sync::watch::Sender<bool>,
    /// Pasa a `true` al apagar el servidor: cierra los flujos SSE, que si no
    /// impedirían el apagado ordenado (systemd esperaría hasta matarlo).
    pub shutdown: tokio::sync::watch::Sender<bool>,
    tx: broadcast::Sender<Arc<Update>>,
}

impl Hub {
    pub fn new(cfg: &Config, sources: &[Source]) -> Arc<Self> {
        let started = Instant::now();
        let (tx, _) = broadcast::channel(16 * sources.len().max(1));
        let collectors = sources
            .iter()
            .enumerate()
            .map(|(id, src)| Collector::new(cfg.clone(), src, id, started, tx.clone()))
            .collect();
        Arc::new(Self {
            started,
            rotate_seconds: cfg.rotate_seconds,
            collectors,
            cameras: sources.iter().map(Source::camera_fetcher).collect(),
            screen: tokio::sync::watch::channel(true).0,
            shutdown: tokio::sync::watch::channel(false).0,
            tx,
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Arc<Update>> {
        self.tx.subscribe()
    }

    pub fn collector(&self, id: usize) -> Option<&Arc<Collector>> {
        self.collectors.get(id)
    }

    pub async fn snapshot(&self) -> HubSnapshot {
        let mut sources = Vec::with_capacity(self.collectors.len());
        for c in &self.collectors {
            sources.push(c.snapshot().await);
        }
        HubSnapshot {
            build: crate::BUILD,
            server_time_ms: self.started.elapsed().as_millis() as u64,
            rotate_seconds: self.rotate_seconds,
            sources,
        }
    }
}

impl Collector {
    pub fn new(
        cfg: Config,
        source: &Source,
        id: usize,
        started: Instant,
        tx: broadcast::Sender<Arc<Update>>,
    ) -> Arc<Self> {
        let (kind, label) = source.describe();
        Arc::new(Self {
            id,
            started,
            source_info: SourceInfo { kind, label },
            inner: RwLock::new(Inner {
                status: LinkStatus::Connecting,
                latest: None,
                last_success_ms: None,
                last_error: None,
                history: VecDeque::new(),
                ct_history: VecDeque::new(),
            }),
            cfg,
            tx,
        })
    }

    pub fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// Historial de un contenedor por nombre; `None` si nunca se ha visto.
    pub async fn container_history(&self, name: &str) -> Option<Vec<ContainerPoint>> {
        let i = self.inner.read().await;
        let mut seen = false;
        let out = i
            .ct_history
            .iter()
            .map(|(t, cs)| {
                let c = cs
                    .as_ref()
                    .and_then(|cs| cs.iter().find(|c| c.name == name));
                seen |= c.is_some();
                ContainerPoint {
                    t_ms: *t,
                    cpu: c.and_then(|c| c.cpu_pct),
                    mem: c.and_then(|c| c.mem_bytes),
                    rx: c.and_then(|c| c.net_rx_bytes_per_s),
                    tx: c.and_then(|c| c.net_tx_bytes_per_s),
                }
            })
            .collect();
        seen.then_some(out)
    }

    pub async fn snapshot(&self) -> Snapshot {
        let i = self.inner.read().await;
        Snapshot {
            id: self.id,
            status: i.status,
            server_time_ms: self.now_ms(),
            latest: i.latest.clone(),
            last_error: i.last_error.clone(),
            history: i.history.iter().copied().collect(),
            source: self.source_info.clone(),
            interval_ms: self.cfg.interval_ms,
            stale_after_ms: self.cfg.stale_after_ms,
            history_seconds: self.cfg.history_seconds,
        }
    }

    /// Bucle principal. Cada iteración espera a que termine (o expire) la
    /// petición anterior antes de lanzar la siguiente: no hay solapamiento.
    pub async fn run(self: Arc<Self>, mut source: Source) {
        let interval = Duration::from_millis(self.cfg.interval_ms);
        let timeout = Duration::from_millis(self.cfg.timeout_ms);
        let mut tick = tokio::time::interval(interval);
        // Si una petición tarda más que el intervalo, no disparar ráfagas
        // para "recuperar" ticks perdidos.
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let result = match tokio::time::timeout(timeout, source.fetch()).await {
                Ok(r) => r,
                Err(_) => Err(format!("sin respuesta en {} ms", self.cfg.timeout_ms)),
            };
            let update = self.apply(result).await;
            let _ = self.tx.send(Arc::new(update));
        }
    }

    async fn apply(&self, result: Result<Sample, String>) -> Update {
        let now = self.now_ms();
        let mut i = self.inner.write().await;
        let prev_status = i.status;

        let mut containers = None;
        let point = match result {
            Ok(sample) => {
                containers = sample.containers.clone().map(Arc::new);
                let point = HistoryPoint {
                    t_ms: now,
                    cpu: sample.cpu.usage_pct,
                    gpu: sample.gpus.first().and_then(|g| g.usage_pct),
                };
                i.latest = Some(Latest {
                    sample,
                    received_at_ms: now,
                });
                i.last_success_ms = Some(now);
                i.last_error = None;
                i.status = LinkStatus::Connected;
                point
            }
            Err(e) => {
                i.last_error = Some(e);
                let since = i.last_success_ms.unwrap_or(0);
                if now.saturating_sub(since) >= self.cfg.stale_after_ms {
                    i.status = LinkStatus::Disconnected;
                }
                HistoryPoint {
                    t_ms: now,
                    cpu: None,
                    gpu: None,
                }
            }
        };

        if prev_status != i.status {
            match i.status {
                LinkStatus::Connected => {
                    tracing::info!("equipo conectado ({})", self.source_info.label)
                }
                LinkStatus::Disconnected => tracing::warn!(
                    "equipo desconectado ({}): {}",
                    self.source_info.label,
                    i.last_error.as_deref().unwrap_or("?")
                ),
                LinkStatus::Connecting => {}
            }
        }

        i.history.push_back(point);
        let window = self.cfg.history_seconds * 1000;
        while i
            .history
            .front()
            .is_some_and(|p| now.saturating_sub(p.t_ms) > window)
        {
            i.history.pop_front();
        }
        // Sólo equipos con contenedores: un PC no llena esta cola.
        if containers.is_some() || !i.ct_history.is_empty() {
            i.ct_history.push_back((now, containers));
            while i
                .ct_history
                .front()
                .is_some_and(|(t, _)| now.saturating_sub(*t) > window)
            {
                i.ct_history.pop_front();
            }
        }

        Update {
            id: self.id,
            status: i.status,
            server_time_ms: now,
            latest: i.latest.clone(),
            last_error: i.last_error.clone(),
            point,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{MockScenario, SourceConfig};
    use hwdash_protocol::*;

    fn sample(cpu: f64) -> Sample {
        Sample {
            schema: SCHEMA_VERSION,
            host: HostInfo {
                name: "pc".into(),
                os: Os::Windows,
                os_version: None,
                agent: None,
            },
            captured_at_ms: 0,
            cpu: CpuMetrics {
                usage_pct: Some(cpu),
                ..Default::default()
            },
            gpus: vec![],
            memory: MemoryMetrics::default(),
            network: None,
            sources: Default::default(),
            disk: None,
            containers: None,
            frigate: None,
            router: None,
        }
    }

    fn collector(stale_after_ms: u64) -> Arc<Collector> {
        let cfg = Config {
            stale_after_ms,
            ..Config::default()
        };
        let src = Source::from_config(
            &SourceConfig::Mock {
                scenario: MockScenario::Full,
            },
            Duration::from_millis(100),
        );
        Hub::new(&cfg, &[src]).collectors[0].clone()
    }

    #[tokio::test]
    async fn failure_leaves_gap_and_keeps_last_reading() {
        let c = collector(0);
        let u = c.apply(Ok(sample(40.0))).await;
        assert_eq!(u.status, LinkStatus::Connected);
        assert_eq!(u.point.cpu, Some(40.0));

        let u = c.apply(Err("caído".into())).await;
        assert_eq!(u.status, LinkStatus::Disconnected);
        assert_eq!(u.point.cpu, None, "debe quedar un hueco en el gráfico");
        assert_eq!(
            u.latest.unwrap().sample.cpu.usage_pct,
            Some(40.0),
            "conserva la última lectura"
        );

        let u = c.apply(Ok(sample(55.0))).await;
        assert_eq!(u.status, LinkStatus::Connected, "reconecta solo");
        assert_eq!(c.snapshot().await.history.len(), 3);
    }

    #[tokio::test]
    async fn single_blip_within_grace_does_not_disconnect() {
        let c = collector(60_000);
        c.apply(Ok(sample(40.0))).await;
        let u = c.apply(Err("timeout".into())).await;
        assert_eq!(u.status, LinkStatus::Connected);
        assert_eq!(u.point.cpu, None);
    }

    #[tokio::test]
    async fn hub_tags_updates_and_snapshots_with_source_id() {
        let cfg = Config::default();
        let mk = || {
            Source::from_config(
                &SourceConfig::Mock {
                    scenario: MockScenario::Full,
                },
                Duration::from_millis(100),
            )
        };
        let hub = Hub::new(&cfg, &[mk(), mk()]);
        let mut rx = hub.subscribe();
        let u = hub.collectors[1].apply(Ok(sample(10.0))).await;
        hub.collectors[1].tx.send(Arc::new(u)).unwrap();
        assert_eq!(rx.recv().await.unwrap().id, 1);
        let snap = hub.snapshot().await;
        assert_eq!(snap.sources.len(), 2);
        assert_eq!(snap.sources[0].status, LinkStatus::Connecting);
        assert_eq!(snap.sources[1].status, LinkStatus::Connected);
        assert_eq!(snap.sources[1].id, 1);
    }

    #[tokio::test]
    async fn container_history_keeps_gaps_and_unknown_names() {
        let c = collector(0);
        let mut s = sample(10.0);
        s.containers = Some(vec![Container {
            name: "frigate".into(),
            state: hwdash_protocol::ContainerState::Running,
            health: None,
            uptime_s: Some(1),
            exit_code: None,
            cpu_pct: Some(70.0),
            mem_bytes: Some(3),
            net_rx_bytes_per_s: Some(1.0),
            net_tx_bytes_per_s: None,
        }]);
        c.apply(Ok(s)).await;
        c.apply(Err("caído".into())).await;
        let h = c.container_history("frigate").await.unwrap();
        assert_eq!(h.len(), 2);
        assert_eq!((h[0].cpu, h[0].mem), (Some(70.0), Some(3)));
        assert_eq!(h[1].cpu, None, "el fallo deja hueco");
        assert!(c.container_history("no-existe").await.is_none());
    }

    #[tokio::test]
    async fn never_connected_stays_connecting_until_stale() {
        let c = collector(60_000);
        let u = c.apply(Err("no se pudo conectar".into())).await;
        assert_eq!(u.status, LinkStatus::Connecting);
    }
}
