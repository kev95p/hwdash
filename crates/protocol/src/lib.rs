//! Formato común de muestras de hwdash (`schema = 1`).
//!
//! Toda fuente de métricas (agente propio en Windows/macOS/Linux, servicio
//! de terceros adaptado, o el modo simulado) produce un [`Sample`]. El
//! dashboard sólo entiende este formato, así que añadir una plataforma nueva
//! nunca obliga a tocar el frontend.
//!
//! Reglas:
//! - Unidades fijas en el nombre del campo: `_pct` (0–100), `_c` (°C),
//!   `_w` (vatios), `_bytes`.
//! - Una métrica que la fuente no reporta se serializa como `null`, nunca
//!   como `0`. El dashboard la muestra como «—».
//! - `memory.unified = true` indica memoria unificada (Apple Silicon, APUs):
//!   la GPU no tiene VRAM propia y `gpus[].vram` es `null`.
//! - Los bloques opcionales (`disk`, `containers`, `frigate`) se omiten si la
//!   fuente no los tiene. Añadirlos no cambió el `schema`: un servidor
//!   anterior los ignora y uno nuevo acepta agentes anteriores.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    /// Versión del formato. Las fuentes deben enviar [`SCHEMA_VERSION`].
    pub schema: u32,
    pub host: HostInfo,
    /// Momento de captura en ms desde UNIX epoch, según el reloj del equipo
    /// de origen. Sólo informativo: el dashboard usa su propio reloj para
    /// decidir si una lectura está desactualizada.
    pub captured_at_ms: u64,
    pub cpu: CpuMetrics,
    /// GPUs detectadas. La primera es la principal (la que muestra el
    /// dashboard). Puede estar vacía.
    #[serde(default)]
    pub gpus: Vec<GpuMetrics>,
    pub memory: MemoryMetrics,
    /// Tráfico de las interfaces físicas del host, sin loopback ni túneles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<NetworkMetrics>,
    /// Vista de red local de un router GL.iNet/OpenWrt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub router: Option<RouterMetrics>,
    /// Procedencia de cada métrica, p. ej. `"cpu.temp_c": "lhm"`. Útil para
    /// diagnosticar por qué falta un valor.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sources: BTreeMap<String, String>,
    /// Disco del sistema (`/` o `C:\`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk: Option<MemUsage>,
    /// Contenedores Docker. `None`: el agente no los consulta (la vista es
    /// la de un PC). `Some(vec![])`: los consulta y no hay ninguno.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub containers: Option<Vec<Container>>,
    /// Estadísticas de Frigate (NVR), si el agente lo tiene configurado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frigate: Option<FrigateStats>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NetworkMetrics {
    #[serde(default)]
    pub rx_bytes_per_s: Option<f64>,
    #[serde(default)]
    pub tx_bytes_per_s: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RouterMetrics {
    pub wan_up: Option<bool>,
    /// None: la consulta falló; lista vacía: no hay clientes conectados.
    pub clients: Option<Vec<RouterClient>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RouterClient {
    pub id: String,
    pub name: String,
    pub ip: Option<String>,
    pub rx_bytes_per_s: Option<f64>,
    pub tx_bytes_per_s: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContainerState {
    Running,
    Restarting,
    Paused,
    Created,
    Exited,
    Dead,
    Removing,
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContainerHealth {
    Healthy,
    Unhealthy,
    Starting,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Container {
    pub name: String,
    pub state: ContainerState,
    /// Sólo si el contenedor define un healthcheck.
    #[serde(default)]
    pub health: Option<ContainerHealth>,
    /// Tiempo en marcha (aproximado, del texto de Docker: «Up 4 weeks»).
    #[serde(default)]
    pub uptime_s: Option<u64>,
    /// Código de salida si está parado («Exited (1) …»): 0 = terminó bien.
    #[serde(default)]
    pub exit_code: Option<i64>,
    /// CPU en % de un núcleo, como `docker stats` (puede pasar de 100).
    #[serde(default)]
    pub cpu_pct: Option<f64>,
    /// Memoria sin la caché de ficheros inactiva, como `docker stats`.
    #[serde(default)]
    pub mem_bytes: Option<u64>,
    /// Red propia del contenedor; `null` con `network_mode: host`.
    #[serde(default)]
    pub net_rx_bytes_per_s: Option<f64>,
    #[serde(default)]
    pub net_tx_bytes_per_s: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FrigateStats {
    #[serde(default)]
    pub cameras: Vec<FrigateCamera>,
    #[serde(default)]
    pub detectors: Vec<FrigateDetector>,
    /// Uso de la GPU que mide Frigate (decodificación de vídeo incluida).
    #[serde(default)]
    pub gpu_pct: Option<f64>,
    /// Disco de las grabaciones.
    #[serde(default)]
    pub recordings: Option<MemUsage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrigateCamera {
    pub name: String,
    #[serde(default)]
    pub camera_fps: Option<f64>,
    #[serde(default)]
    pub detection_fps: Option<f64>,
    #[serde(default)]
    pub skipped_fps: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrigateDetector {
    pub name: String,
    #[serde(default)]
    pub inference_ms: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostInfo {
    pub name: String,
    pub os: Os,
    #[serde(default)]
    pub os_version: Option<String>,
    /// Programa que generó la muestra, p. ej. `hwdash-agent/0.1.0`.
    #[serde(default)]
    pub agent: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Windows,
    Macos,
    Linux,
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CpuMetrics {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub usage_pct: Option<f64>,
    #[serde(default)]
    pub temp_c: Option<f64>,
    /// Potencia del paquete (package power).
    #[serde(default)]
    pub power_w: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Apple,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GpuMetrics {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub vendor: GpuVendor,
    #[serde(default)]
    pub usage_pct: Option<f64>,
    #[serde(default)]
    pub temp_c: Option<f64>,
    #[serde(default)]
    pub power_w: Option<f64>,
    /// VRAM dedicada. `null` si no existe (memoria unificada) o no se conoce.
    #[serde(default)]
    pub vram: Option<MemUsage>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct MemUsage {
    #[serde(default)]
    pub used_bytes: Option<u64>,
    #[serde(default)]
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MemoryMetrics {
    #[serde(default)]
    pub used_bytes: Option<u64>,
    #[serde(default)]
    pub total_bytes: Option<u64>,
    /// `true` si CPU y GPU comparten la misma memoria física.
    #[serde(default)]
    pub unified: bool,
}

impl Sample {
    /// Limpia valores imposibles (NaN, negativos, porcentajes > 100) para
    /// que una fuente defectuosa no rompa la vista. Los convierte en `null`
    /// o los acota.
    pub fn sanitize(&mut self) {
        fn pct(v: &mut Option<f64>) {
            *v = v.filter(|x| x.is_finite()).map(|x| x.clamp(0.0, 100.0));
        }
        fn positive(v: &mut Option<f64>) {
            *v = v.filter(|x| x.is_finite() && *x >= 0.0);
        }
        fn temp(v: &mut Option<f64>) {
            // Sensores sin lectura suelen reportar 0 o valores absurdos.
            *v = v.filter(|x| x.is_finite() && *x > 0.0 && *x < 150.0);
        }
        pct(&mut self.cpu.usage_pct);
        temp(&mut self.cpu.temp_c);
        positive(&mut self.cpu.power_w);
        if let Some(n) = &mut self.network {
            positive(&mut n.rx_bytes_per_s);
            positive(&mut n.tx_bytes_per_s);
        }
        if let Some(clients) = self.router.as_mut().and_then(|r| r.clients.as_mut()) {
            for c in clients {
                positive(&mut c.rx_bytes_per_s);
                positive(&mut c.tx_bytes_per_s);
            }
        }
        for g in &mut self.gpus {
            pct(&mut g.usage_pct);
            temp(&mut g.temp_c);
            positive(&mut g.power_w);
        }
        for c in self.containers.iter_mut().flatten() {
            positive(&mut c.cpu_pct);
            positive(&mut c.net_rx_bytes_per_s);
            positive(&mut c.net_tx_bytes_per_s);
        }
        if let Some(f) = &mut self.frigate {
            pct(&mut f.gpu_pct);
            for c in &mut f.cameras {
                positive(&mut c.camera_fps);
                positive(&mut c.detection_fps);
                positive(&mut c.skipped_fps);
            }
            for d in &mut f.detectors {
                positive(&mut d.inference_ms);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_deserialize_as_null() {
        let json = r#"{
            "schema": 1,
            "host": {"name": "mac", "os": "macos"},
            "captured_at_ms": 1,
            "cpu": {"usage_pct": 12.5},
            "memory": {"used_bytes": 10, "total_bytes": 20, "unified": true}
        }"#;
        let s: Sample = serde_json::from_str(json).unwrap();
        assert_eq!(s.cpu.temp_c, None);
        assert!(s.gpus.is_empty());
        assert!(s.memory.unified);
        assert!(s.containers.is_none() && s.frigate.is_none() && s.disk.is_none());
    }

    #[test]
    fn container_states_round_trip_and_tolerate_unknown() {
        let c: Container =
            serde_json::from_str(r#"{"name":"n8n","state":"restarting","health":"unhealthy"}"#)
                .unwrap();
        assert_eq!(c.state, ContainerState::Restarting);
        assert_eq!(c.health, Some(ContainerHealth::Unhealthy));
        assert_eq!(c.cpu_pct, None);
        let c: Container = serde_json::from_str(r#"{"name":"x","state":"zombie"}"#).unwrap();
        assert_eq!(c.state, ContainerState::Other);
    }

    #[test]
    fn unknown_os_and_vendor_are_tolerated() {
        let json = r#"{
            "schema": 1,
            "host": {"name": "x", "os": "freebsd"},
            "captured_at_ms": 1,
            "cpu": {},
            "gpus": [{"vendor": "matrox"}],
            "memory": {}
        }"#;
        let s: Sample = serde_json::from_str(json).unwrap();
        assert_eq!(s.host.os, Os::Other);
        assert_eq!(s.network, None);
        assert_eq!(s.gpus[0].vendor, GpuVendor::Unknown);
    }

    #[test]
    fn sanitize_drops_impossible_values() {
        let mut s = Sample {
            schema: 1,
            host: HostInfo {
                name: "x".into(),
                os: Os::Linux,
                os_version: None,
                agent: None,
            },
            captured_at_ms: 0,
            cpu: CpuMetrics {
                name: None,
                usage_pct: Some(130.0),
                temp_c: Some(0.0),
                power_w: Some(-1.0),
            },
            gpus: vec![GpuMetrics {
                usage_pct: Some(f64::NAN),
                temp_c: Some(55.0),
                ..Default::default()
            }],
            memory: MemoryMetrics::default(),
            network: Some(NetworkMetrics {
                rx_bytes_per_s: Some(f64::NAN),
                tx_bytes_per_s: Some(-1.0),
            }),
            sources: Default::default(),
            disk: None,
            containers: Some(vec![Container {
                name: "frigate".into(),
                state: ContainerState::Running,
                health: Some(ContainerHealth::Healthy),
                uptime_s: Some(60),
                exit_code: None,
                cpu_pct: Some(-3.0),
                mem_bytes: Some(1),
                net_rx_bytes_per_s: Some(f64::INFINITY),
                net_tx_bytes_per_s: Some(10.0),
            }]),
            frigate: None,
            router: None,
        };
        s.sanitize();
        assert_eq!(s.network.as_ref().unwrap().rx_bytes_per_s, None);
        assert_eq!(s.network.as_ref().unwrap().tx_bytes_per_s, None);
        let c = &s.containers.as_ref().unwrap()[0];
        assert_eq!((c.cpu_pct, c.net_rx_bytes_per_s), (None, None));
        assert_eq!(s.cpu.usage_pct, Some(100.0));
        assert_eq!(s.cpu.temp_c, None);
        assert_eq!(s.cpu.power_w, None);
        assert_eq!(s.gpus[0].usage_pct, None);
        assert_eq!(s.gpus[0].temp_c, Some(55.0));
    }
}
