//! Construye una [`Sample`] combinando las fuentes disponibles en el equipo:
//!
//! | Métrica            | Windows                 | Linux            | macOS            |
//! |--------------------|-------------------------|------------------|------------------|
//! | CPU uso, RAM       | sysinfo (PDH/NtQuery)   | sysinfo (/proc)  | sysinfo (Mach)   |
//! | CPU temperatura    | hwdash-sensors (LHMLib) | sysfs (hwmon)    | sensores HID     |
//! | CPU potencia       | hwdash-sensors (LHMLib) | RAPL / PMIC Pi 5 | powermetrics     |
//! | GPU NVIDIA         | NVML                    | NVML             | n/a              |
//! | GPU AMD            | hwdash-sensors (LHMLib) | sysfs (amdgpu)   | —                |
//! | GPU Apple          | n/a                     | n/a              | IOAccelerator + powermetrics |
//! | GPU Intel          | hwdash-sensors (LHMLib) | —                | —                |
//!
//! En Windows, `hwdash-sensors` puede sustituirse por la app
//! LibreHardwareMonitor con su servidor web (`--lhm-url`).

use crate::lhm::{LhmReading, LhmSource};
use hwdash_protocol::*;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use sysinfo::System;

pub struct Sampler {
    sys: System,
    host: HostInfo,
    cpu_name: Option<String>,
    unified_memory: bool,
    lhm: Option<LhmSource>,
    lhm_ok: Option<bool>,
    cpu_sensors_ok: Option<bool>,
    #[cfg(any(windows, all(target_os = "linux", not(target_env = "musl"))))]
    nvml: Option<crate::nvml::NvmlSource>,
    /// Se lee en un hilo bloqueante con timeout; el `Mutex` evita lecturas
    /// solapadas si una se queda colgada (p. ej. una GPU despertando).
    #[cfg(target_os = "linux")]
    sysfs: Arc<Mutex<crate::sysfs::SysfsSensors>>,
    #[cfg(target_os = "linux")]
    rpi_pmic: bool,
    #[cfg(target_os = "macos")]
    mac: Arc<Mutex<crate::macos::MacSensors>>,
    docker: Option<Arc<crate::docker::DockerWatch>>,
    disks: Option<sysinfo::Disks>,
    disk_refreshed: Option<std::time::Instant>,
    network: Arc<Mutex<crate::network::NetworkSampler>>,
    router: Option<crate::router::RouterSampler>,
}

pub struct SamplerOptions {
    pub router: bool,
    pub lhm: Option<LhmSource>,
    pub nvml: bool,
    /// Contenedores y Frigate (compartido con el servidor HTTP del agente).
    pub docker: Option<Arc<crate::docker::DockerWatch>>,
}

fn current_os() -> Os {
    if cfg!(windows) {
        Os::Windows
    } else if cfg!(target_os = "macos") {
        Os::Macos
    } else if cfg!(target_os = "linux") {
        Os::Linux
    } else {
        Os::Other
    }
}

impl Sampler {
    pub fn new(opts: SamplerOptions) -> Self {
        let mut sys = System::new().expect("no se pudo inicializar sysinfo");
        sys.refresh_cpu_all();
        sys.refresh_memory();
        let cpu_name = sys
            .cpus()
            .first()
            .map(|c| clean_cpu_name(c.brand()))
            .filter(|s| !s.is_empty());

        let host = HostInfo {
            // macOS añade «.local» (Bonjour): sobra en la pantalla.
            name: System::host_name()
                .map(|h| h.trim_end_matches(".local").to_string())
                .unwrap_or_else(|_| "equipo".into()),
            os: current_os(),
            os_version: System::long_os_version().ok(),
            agent: Some(crate::agent_version()),
        };

        // Apple Silicon: CPU y GPU comparten memoria, no hay VRAM dedicada.
        let unified_memory = cfg!(all(target_os = "macos", target_arch = "aarch64"));

        #[cfg(any(windows, all(target_os = "linux", not(target_env = "musl"))))]
        let nvml = if opts.nvml {
            match crate::nvml::NvmlSource::init() {
                Ok(n) => {
                    tracing::info!("NVML disponible");
                    Some(n)
                }
                Err(e) => {
                    tracing::info!("NVML no disponible ({e}); sin métricas de GPU NVIDIA");
                    None
                }
            }
        } else {
            None
        };
        #[cfg(not(any(windows, all(target_os = "linux", not(target_env = "musl")))))]
        let _ = opts.nvml;

        if let Some(l) = &opts.lhm {
            tracing::info!("sensores de CPU: {}", l.describe());
        }

        #[cfg(target_os = "macos")]
        let mac = {
            let m = crate::macos::MacSensors::new();
            tracing::info!("sensores macOS: {}", m.describe());
            Arc::new(Mutex::new(m))
        };

        #[cfg(target_os = "linux")]
        let sysfs = {
            let s = crate::sysfs::SysfsSensors::discover(std::path::Path::new("/"));
            tracing::info!("sensores sysfs: {}", s.describe());
            Arc::new(Mutex::new(s))
        };

        Self {
            sys,
            host,
            cpu_name,
            unified_memory,
            lhm: opts.lhm,
            lhm_ok: None,
            cpu_sensors_ok: None,
            #[cfg(any(windows, all(target_os = "linux", not(target_env = "musl"))))]
            nvml,
            #[cfg(target_os = "linux")]
            sysfs,
            #[cfg(target_os = "linux")]
            rpi_pmic: crate::rpi::has_pmic_adc(std::path::Path::new("/")),
            #[cfg(target_os = "macos")]
            mac,
            docker: opts.docker,
            disks: sysinfo::Disks::new().ok(),
            disk_refreshed: None,
            network: Arc::new(Mutex::new(crate::network::NetworkSampler::new())),
            router: opts.router.then(crate::router::RouterSampler::new),
        }
    }

    pub async fn sample(&mut self) -> Sample {
        let mut sources = BTreeMap::new();

        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();

        let mut cpu = CpuMetrics {
            name: self.cpu_name.clone(),
            usage_pct: Some(self.sys.global_cpu_usage() as f64),
            temp_c: None,
            power_w: None,
        };
        sources.insert("cpu.usage_pct".into(), "sysinfo".into());

        let total = self.sys.total_memory();
        #[allow(unused_mut)]
        let mut memory = MemoryMetrics {
            used_bytes: (total > 0).then(|| self.sys.used_memory()),
            total_bytes: (total > 0).then_some(total),
            unified: self.unified_memory,
        };
        sources.insert("memory".into(), "sysinfo".into());

        #[allow(unused_mut)]
        let mut gpus: Vec<GpuMetrics> = Vec::new();
        #[cfg(any(windows, all(target_os = "linux", not(target_env = "musl"))))]
        if let Some(n) = &self.nvml {
            gpus = n.read();
            if !gpus.is_empty() {
                sources.insert("gpu".into(), "nvml".into());
            }
        }

        let lhm = self.read_lhm().await;
        if let Some(r) = lhm {
            let cpu_ok = r.cpu_temp_c.is_some();
            if self.cpu_sensors_ok != Some(cpu_ok) {
                if !cpu_ok {
                    tracing::warn!(
                        "la temperatura de CPU llega vacía: ¿está instalado el driver PawnIO y el agente corre como administrador/servicio?"
                    );
                }
                self.cpu_sensors_ok = Some(cpu_ok);
            }
            merge_lhm(&mut cpu, &mut gpus, &mut sources, r);
        }

        #[cfg(target_os = "linux")]
        if let Some(r) = blocking_read(&self.sysfs, |s| s.read()).await {
            merge_sysfs(&mut cpu, &mut gpus, &mut memory, &mut sources, r);
        }

        #[cfg(target_os = "linux")]
        if self.rpi_pmic && cpu.power_w.is_none() {
            merge_rpi_power(&mut cpu, &mut sources, crate::rpi::read_core_power().await);
        }

        #[cfg(target_os = "macos")]
        if let Some(r) = blocking_read(&self.mac, |m| m.read()).await {
            merge_mac(&mut cpu, &mut gpus, &mut sources, self.unified_memory, r);
        }

        let disk = self.system_disk();
        let router = match &mut self.router {
            Some(r) => Some(r.read().await),
            None => None,
        };
        let network = blocking_read(&self.network, |n| n.read()).await.flatten();
        if network.is_some() {
            sources.insert("network".into(), "sysinfo".into());
        }
        let (containers, frigate) = match &self.docker {
            Some(d) => {
                let v = d.latest();
                sources.extend(v.sources);
                (Some(v.containers), v.frigate)
            }
            None => (None, None),
        };

        let mut s = Sample {
            schema: SCHEMA_VERSION,
            host: self.host.clone(),
            captured_at_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
            cpu,
            gpus,
            memory,
            network,
            router,
            sources,
            disk,
            containers,
            frigate,
        };
        s.sanitize();
        s
    }

    /// Disco del sistema: `/` (en macOS, el volumen de datos) o `C:\`. La
    /// lista se refresca cada 30 s; el espacio usado cambia despacio.
    fn system_disk(&mut self) -> Option<MemUsage> {
        let disks = self.disks.as_mut()?;
        if self
            .disk_refreshed
            .is_none_or(|t| t.elapsed().as_secs() >= 30)
        {
            disks.refresh(true);
            self.disk_refreshed = Some(std::time::Instant::now());
        }
        let wanted = ["/System/Volumes/Data", "/", "C:\\"];
        let d = wanted.iter().find_map(|m| {
            disks
                .iter()
                .find(|d| d.mount_point() == std::path::Path::new(m))
        })?;
        statvfs_usage(d.mount_point()).or_else(|| {
            let total = d.total_space();
            (total > 0).then(|| MemUsage {
                used_bytes: Some(total.saturating_sub(d.available_space())),
                total_bytes: Some(total),
            })
        })
    }

    async fn read_lhm(&mut self) -> Option<LhmReading> {
        let source = self.lhm.as_mut()?;
        let result = source.read().await;
        let ok = result.is_ok();
        // Registrar sólo los cambios de estado para no inundar el log.
        if self.lhm_ok != Some(ok) {
            match &result {
                Ok(_) => tracing::info!("sensores de CPU conectados ({})", source.describe()),
                Err(e) => tracing::warn!(
                    "sensores de CPU no disponibles ({}): {e}; temperatura y potencia de CPU en null",
                    source.describe()
                ),
            }
            self.lhm_ok = Some(ok);
        }
        result.ok()
    }
}

/// "AMD Ryzen 5 9600X 6-Core Processor" -> "AMD Ryzen 5 9600X".
/// "AMD Ryzen 5 5560U with Radeon Graphics" -> "AMD Ryzen 5 5560U".
pub fn clean_cpu_name(raw: &str) -> String {
    let mut name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(idx) = name.to_ascii_lowercase().find(" with radeon") {
        name.truncate(idx);
    }
    let lower = name.to_ascii_lowercase();
    if let Some(idx) = lower.rfind("-core processor") {
        // Quitar también el número de núcleos que precede a "-Core".
        let head = name[..idx].trim_end_matches(|c: char| c.is_ascii_digit());
        return head.trim_end().to_string();
    }
    name
}

/// LHM aporta temperatura/potencia de CPU y, si NVML no está, la GPU
/// (AMD/Intel en Windows). Si NVML sí está, sólo rellena huecos.
pub fn merge_lhm(
    cpu: &mut CpuMetrics,
    gpus: &mut Vec<GpuMetrics>,
    sources: &mut BTreeMap<String, String>,
    r: LhmReading,
) {
    if r.cpu_temp_c.is_some() {
        cpu.temp_c = r.cpu_temp_c;
        sources.insert("cpu.temp_c".into(), "lhm".into());
    }
    if r.cpu_power_w.is_some() {
        cpu.power_w = r.cpu_power_w;
        sources.insert("cpu.power_w".into(), "lhm".into());
    }
    let Some(lg) = r.gpu else { return };
    let vram = match (lg.vram_used_bytes, lg.vram_total_bytes) {
        (None, None) => None,
        (u, t) => Some(MemUsage {
            used_bytes: u,
            total_bytes: t,
        }),
    };
    let was_empty = gpus.is_empty();
    match gpus.iter_mut().find(|g| g.vendor == lg.vendor) {
        Some(g) => {
            g.usage_pct = g.usage_pct.or(lg.usage_pct);
            g.temp_c = g.temp_c.or(lg.temp_c);
            g.power_w = g.power_w.or(lg.power_w);
            g.vram = g.vram.or(vram);
        }
        None if was_empty => {
            gpus.push(GpuMetrics {
                name: Some(lg.name).filter(|n| !n.is_empty()),
                vendor: lg.vendor,
                usage_pct: lg.usage_pct,
                temp_c: lg.temp_c,
                power_w: lg.power_w,
                vram,
            });
            sources.insert("gpu".into(), "lhm".into());
        }
        None => {}
    }
}

/// Uso del disco como `df`: usados = bloques − libres, sin contar como
/// usado el espacio reservado a root (5 % en ext4), igual que Frigate. Sólo
/// Linux: en macOS, statvfs cuenta todos los volúmenes del contenedor APFS.
#[cfg(target_os = "linux")]
fn statvfs_usage(path: &std::path::Path) -> Option<MemUsage> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    let frsize = st.f_frsize as u64;
    let blocks = st.f_blocks as u64;
    let free = st.f_bfree as u64;
    (blocks > 0).then(|| MemUsage {
        used_bytes: Some(blocks.saturating_sub(free) * frsize),
        total_bytes: Some(blocks * frsize),
    })
}

#[cfg(not(target_os = "linux"))]
fn statvfs_usage(_: &std::path::Path) -> Option<MemUsage> {
    None
}

/// Lee sensores síncronos (sysfs, IOKit) en un hilo bloqueante con timeout.
/// `try_lock`: si la lectura anterior sigue colgada, esta se omite y no se
/// acumulan hilos.
async fn blocking_read<T: Send + 'static, R: Send + 'static>(
    sensors: &Arc<Mutex<T>>,
    read: fn(&mut T) -> R,
) -> Option<R> {
    let s = sensors.clone();
    let task = tokio::task::spawn_blocking(move || s.try_lock().ok().map(|mut g| read(&mut g)));
    match tokio::time::timeout(std::time::Duration::from_millis(500), task).await {
        Ok(Ok(r)) => r,
        _ => None,
    }
}

/// macOS: temperatura (HID) y potencia (powermetrics) de CPU, y la GPU
/// integrada (Apple Silicon) o la que haya en un Mac Intel.
#[cfg(target_os = "macos")]
pub fn merge_mac(
    cpu: &mut CpuMetrics,
    gpus: &mut Vec<GpuMetrics>,
    sources: &mut BTreeMap<String, String>,
    apple_silicon: bool,
    r: crate::macos::MacReading,
) {
    if r.cpu_temp_c.is_some() {
        cpu.temp_c = r.cpu_temp_c;
        sources.insert("cpu.temp_c".into(), "hid".into());
    }
    if r.cpu_power_w.is_some() {
        cpu.power_w = r.cpu_power_w;
        sources.insert("cpu.power_w".into(), "powermetrics".into());
    }
    if gpus.is_empty() && (r.gpu_usage_pct.is_some() || r.gpu_power_w.is_some()) {
        let name = match (&cpu.name, apple_silicon) {
            (Some(c), true) => format!("{c} GPU"),
            _ => "GPU".into(),
        };
        gpus.push(GpuMetrics {
            name: Some(name),
            vendor: if apple_silicon {
                GpuVendor::Apple
            } else {
                GpuVendor::Unknown
            },
            usage_pct: r.gpu_usage_pct,
            temp_c: r.gpu_temp_c,
            power_w: r.gpu_power_w,
            // Apple Silicon: memoria unificada, sin VRAM aparte.
            vram: None,
        });
        sources.insert("gpu".into(), "ioaccelerator".into());
    }
}

/// sysfs (Linux) rellena lo que no dieron NVML/LHM. Las GPUs AMD van detrás
/// de las NVIDIA; si la principal es una APU, la memoria es unificada y no
/// se muestra su pequeña VRAM reservada.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn merge_sysfs(
    cpu: &mut CpuMetrics,
    gpus: &mut Vec<GpuMetrics>,
    memory: &mut MemoryMetrics,
    sources: &mut BTreeMap<String, String>,
    r: crate::sysfs::SysfsReading,
) {
    if cpu.temp_c.is_none() && r.cpu_temp_c.is_some() {
        cpu.temp_c = r.cpu_temp_c;
        sources.insert("cpu.temp_c".into(), "sysfs".into());
    }
    if cpu.power_w.is_none() && r.cpu_power_w.is_some() {
        cpu.power_w = r.cpu_power_w;
        sources.insert("cpu.power_w".into(), "rapl".into());
    }
    let had_primary = !gpus.is_empty();
    let mut primary_integrated = false;
    for (i, g) in r.gpus.into_iter().enumerate() {
        if !had_primary && i == 0 {
            sources.insert("gpu".into(), "amdgpu".into());
            primary_integrated = g.integrated;
        }
        gpus.push(g.metrics);
    }
    if primary_integrated {
        memory.unified = true;
        gpus[0].vram = None;
    }
}

/// Potencia del raíl VDD_CORE, sin atribuirle el consumo de toda la placa.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn merge_rpi_power(
    cpu: &mut CpuMetrics,
    sources: &mut BTreeMap<String, String>,
    watts: Option<f64>,
) {
    if cpu.power_w.is_none() && watts.is_some() {
        cpu.power_w = watts;
        sources.insert("cpu.power_w".into(), "rpi-pmic-vdd-core".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lhm::LhmGpu;

    #[test]
    fn rpi_power_records_its_source_without_replacing_other_sensors() {
        let mut cpu = CpuMetrics::default();
        let mut sources = BTreeMap::new();
        merge_rpi_power(&mut cpu, &mut sources, None);
        assert_eq!(cpu.power_w, None);
        assert!(!sources.contains_key("cpu.power_w"));
        merge_rpi_power(&mut cpu, &mut sources, Some(1.2));
        assert_eq!(cpu.power_w, Some(1.2));
        assert_eq!(sources["cpu.power_w"], "rpi-pmic-vdd-core");
        merge_rpi_power(&mut cpu, &mut sources, Some(9.0));
        assert_eq!(cpu.power_w, Some(1.2));
    }

    #[test]
    fn cleans_cpu_marketing_suffix() {
        assert_eq!(
            clean_cpu_name("AMD Ryzen 5 9600X 6-Core Processor   "),
            "AMD Ryzen 5 9600X"
        );
        assert_eq!(
            clean_cpu_name("Intel(R) Core(TM) i7-14700K"),
            "Intel(R) Core(TM) i7-14700K"
        );
        assert_eq!(clean_cpu_name("Apple M5 Pro"), "Apple M5 Pro");
        assert_eq!(
            clean_cpu_name("AMD Ryzen 5 5560U with Radeon Graphics"),
            "AMD Ryzen 5 5560U"
        );
    }

    fn amd(name: &str, integrated: bool) -> crate::sysfs::SysfsGpu {
        crate::sysfs::SysfsGpu {
            metrics: GpuMetrics {
                name: Some(name.into()),
                vendor: GpuVendor::Amd,
                usage_pct: Some(10.0),
                vram: Some(MemUsage {
                    used_bytes: Some(1),
                    total_bytes: Some(2),
                }),
                ..Default::default()
            },
            integrated,
        }
    }

    #[test]
    fn apu_alone_is_primary_and_unified() {
        let (mut cpu, mut gpus, mut mem, mut src) = (
            CpuMetrics::default(),
            vec![],
            MemoryMetrics::default(),
            BTreeMap::new(),
        );
        let r = crate::sysfs::SysfsReading {
            cpu_temp_c: Some(62.0),
            cpu_power_w: Some(9.5),
            gpus: vec![amd("AMD Radeon Vega Series", true)],
        };
        merge_sysfs(&mut cpu, &mut gpus, &mut mem, &mut src, r);
        assert_eq!((cpu.temp_c, cpu.power_w), (Some(62.0), Some(9.5)));
        assert!(mem.unified);
        assert_eq!(gpus.len(), 1);
        assert!(
            gpus[0].vram.is_none(),
            "la VRAM reservada de la APU no se muestra"
        );
        assert_eq!(src.get("gpu").map(String::as_str), Some("amdgpu"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn apple_silicon_gpu_from_mac_reading() {
        let mut cpu = CpuMetrics {
            name: Some("Apple M2 Pro".into()),
            ..Default::default()
        };
        let (mut gpus, mut src) = (vec![], BTreeMap::new());
        let r = crate::macos::MacReading {
            cpu_temp_c: Some(41.0),
            cpu_power_w: Some(2.5),
            gpu_usage_pct: Some(12.0),
            gpu_temp_c: None,
            gpu_power_w: Some(0.4),
        };
        merge_mac(&mut cpu, &mut gpus, &mut src, true, r);
        assert_eq!((cpu.temp_c, cpu.power_w), (Some(41.0), Some(2.5)));
        assert_eq!(gpus[0].name.as_deref(), Some("Apple M2 Pro GPU"));
        assert_eq!(gpus[0].vendor, GpuVendor::Apple);
        assert_eq!(gpus[0].temp_c, None);
        assert!(gpus[0].vram.is_none());
    }

    #[test]
    fn nvidia_stays_primary_over_apu() {
        let mut gpus = vec![GpuMetrics {
            vendor: GpuVendor::Nvidia,
            ..Default::default()
        }];
        let (mut cpu, mut mem, mut src) = (
            CpuMetrics::default(),
            MemoryMetrics::default(),
            BTreeMap::new(),
        );
        let r = crate::sysfs::SysfsReading {
            gpus: vec![amd("AMD Radeon Graphics", true)],
            ..Default::default()
        };
        merge_sysfs(&mut cpu, &mut gpus, &mut mem, &mut src, r);
        assert_eq!(gpus[0].vendor, GpuVendor::Nvidia);
        assert!(!mem.unified);
        assert!(gpus[1].vram.is_some());
    }

    #[test]
    fn nvml_values_win_and_lhm_fills_gaps() {
        let mut cpu = CpuMetrics::default();
        let mut gpus = vec![GpuMetrics {
            vendor: GpuVendor::Nvidia,
            usage_pct: Some(40.0),
            power_w: None,
            ..Default::default()
        }];
        let mut src = BTreeMap::new();
        merge_lhm(
            &mut cpu,
            &mut gpus,
            &mut src,
            LhmReading {
                cpu_temp_c: Some(60.0),
                cpu_power_w: Some(70.0),
                gpu: Some(LhmGpu {
                    vendor: GpuVendor::Nvidia,
                    usage_pct: Some(99.0),
                    power_w: Some(200.0),
                    ..Default::default()
                }),
            },
        );
        assert_eq!(cpu.temp_c, Some(60.0));
        assert_eq!(gpus[0].usage_pct, Some(40.0));
        assert_eq!(gpus[0].power_w, Some(200.0));
    }

    #[test]
    fn lhm_gpu_used_when_no_nvml() {
        let mut cpu = CpuMetrics::default();
        let mut gpus = vec![];
        let mut src = BTreeMap::new();
        merge_lhm(
            &mut cpu,
            &mut gpus,
            &mut src,
            LhmReading {
                gpu: Some(LhmGpu {
                    name: "Radeon RX 9070".into(),
                    vendor: GpuVendor::Amd,
                    temp_c: Some(50.0),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        assert_eq!(gpus.len(), 1);
        assert_eq!(gpus[0].vendor, GpuVendor::Amd);
        assert_eq!(src.get("gpu").map(String::as_str), Some("lhm"));
    }
}
