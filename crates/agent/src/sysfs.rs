//! Sensores de Linux leídos de sysfs, sin dependencias externas:
//!
//! - Temperatura de CPU: hwmon `k10temp`/`zenpower` (AMD, Tctl/Tdie) o
//!   `coretemp` (Intel, «Package id 0») o `cpu_thermal` (Raspberry Pi).
//! - Potencia de CPU: contador de energía RAPL del paquete
//!   (`/sys/class/powercap/intel-rapl:N/energy_uj`, también en AMD). Desde
//!   2020 el kernel lo deja legible sólo por root (CVE-2020-8694); el
//!   instalador da lectura al grupo del agente.
//! - GPU AMD (`amdgpu`): uso (`gpu_busy_percent`), VRAM (`mem_info_vram_*`) y
//!   temperatura/potencia por su hwmon. Una APU (VRAM reservada de ≤ 2 GiB)
//!   se marca como integrada: el agente la presenta como memoria unificada.
//!
//! Todas las rutas cuelgan de `root` para poder probarlo con un árbol falso.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use hwdash_protocol::{GpuMetrics, GpuVendor, MemUsage};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Instant;

const GIB: u64 = 1024 * 1024 * 1024;
/// VRAM máxima que se considera «reservada» de una APU y no dedicada.
const IGPU_MAX_VRAM: u64 = 2 * GIB;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct SysfsReading {
    pub cpu_temp_c: Option<f64>,
    pub cpu_power_w: Option<f64>,
    /// GPUs AMD, la dedicada de más VRAM primero.
    pub gpus: Vec<SysfsGpu>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SysfsGpu {
    pub metrics: GpuMetrics,
    /// APU: comparte la RAM del sistema.
    pub integrated: bool,
}

struct Rapl {
    zones: Vec<(PathBuf, u64)>,
    prev: Option<(u64, Instant)>,
}

struct AmdGpu {
    name: String,
    device: PathBuf,
    hwmon: Option<PathBuf>,
}

pub struct SysfsSensors {
    cpu_temp: Option<PathBuf>,
    rapl: Option<Rapl>,
    gpus: Vec<AmdGpu>,
    rapl_denied_logged: bool,
}

fn read_trim(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

fn read_u64(p: &Path) -> Option<u64> {
    read_trim(p)?.parse().ok()
}

fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// `temp*_input` cuyo `temp*_label` es el primero de `labels` que exista.
fn temp_by_label(hwmon: &Path, labels: &[&str]) -> Option<PathBuf> {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for p in sorted_entries(hwmon) {
        let name = p.file_name()?.to_string_lossy().to_string();
        if let Some(prefix) = name
            .strip_suffix("_label")
            .filter(|n| n.starts_with("temp"))
            && let Some(label) = read_trim(&p)
        {
            found.push((label, hwmon.join(format!("{prefix}_input"))));
        }
    }
    labels
        .iter()
        .find_map(|want| {
            found
                .iter()
                .find(|(l, _)| l == want)
                .map(|(_, p)| p.clone())
        })
        .filter(|p| p.exists())
}

fn find_cpu_temp(root: &Path) -> Option<PathBuf> {
    let mut best: Option<(usize, PathBuf)> = None;
    for h in sorted_entries(&root.join("sys/class/hwmon")) {
        let Some(name) = read_trim(&h.join("name")) else {
            continue;
        };
        let (rank, path) = match name.as_str() {
            "zenpower" => (0, temp_by_label(&h, &["Tdie", "Tctl"])),
            "k10temp" => (
                1,
                temp_by_label(&h, &["Tdie", "Tctl"]).or_else(|| {
                    let p = h.join("temp1_input");
                    p.exists().then_some(p)
                }),
            ),
            "coretemp" => (2, temp_by_label(&h, &["Package id 0"])),
            "cpu_thermal" => {
                let p = h.join("temp1_input");
                (3, p.exists().then_some(p))
            }
            "soc_thermal" => {
                let p = h.join("temp1_input");
                (4, p.exists().then_some(p))
            }
            _ => continue,
        };
        if let Some(p) = path
            && best.as_ref().is_none_or(|(r, _)| rank < *r)
        {
            best = Some((rank, p));
        }
    }
    best.map(|(_, p)| p).or_else(|| {
        // Algunos kernels sólo publican el sensor en thermal, sin hwmon.
        sorted_entries(&root.join("sys/class/thermal"))
            .into_iter()
            .find(|p| {
                read_trim(&p.join("type")).as_deref() == Some("cpu-thermal")
                    && p.join("temp").exists()
            })
            .map(|p| p.join("temp"))
    })
}

fn find_rapl(root: &Path) -> Option<Rapl> {
    let zones: Vec<(PathBuf, u64)> = sorted_entries(&root.join("sys/class/powercap"))
        .into_iter()
        .filter(|z| {
            // Sólo zonas de paquete: «intel-rapl:0», no subzonas «intel-rapl:0:0».
            let n = z.file_name().map(|n| n.to_string_lossy().to_string());
            n.is_some_and(|n| n.starts_with("intel-rapl:") && n.matches(':').count() == 1)
                && read_trim(&z.join("name")).is_some_and(|n| n.starts_with("package"))
        })
        .filter_map(|z| {
            let max = read_u64(&z.join("max_energy_range_uj"))?;
            Some((z.join("energy_uj"), max))
        })
        .collect();
    (!zones.is_empty()).then_some(Rapl { zones, prev: None })
}

/// Nombre comercial a partir de pci.ids: «Cezanne [Radeon Vega Series /
/// Radeon Vega Mobile Series]» -> «AMD Radeon Vega Series».
fn pci_name(root: &Path, vendor: &str, device: &str) -> Option<String> {
    let text = ["usr/share/misc/pci.ids", "usr/share/hwdata/pci.ids"]
        .iter()
        .find_map(|p| fs::read_to_string(root.join(p)).ok())?;
    let mut in_vendor = false;
    for line in text.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if !line.starts_with('\t') {
            in_vendor = line.starts_with(vendor);
            continue;
        }
        if in_vendor && !line.starts_with("\t\t") {
            let l = line.trim_start();
            if let Some(rest) = l.strip_prefix(device) {
                let full = rest.trim();
                let short = match (full.find('['), full.rfind(']')) {
                    (Some(a), Some(b)) if b > a => &full[a + 1..b],
                    _ => full,
                };
                let first = short.split(" / ").next().unwrap_or(short).trim();
                return Some(format!("AMD {first}"));
            }
        }
    }
    None
}

fn find_amd_gpus(root: &Path) -> Vec<AmdGpu> {
    let mut out = Vec::new();
    for card in sorted_entries(&root.join("sys/class/drm")) {
        let Some(n) = card.file_name().map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        // «card0», no los conectores «card0-HDMI-A-1».
        if !n
            .strip_prefix("card")
            .is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
        {
            continue;
        }
        let device = card.join("device");
        if read_trim(&device.join("vendor")).as_deref() != Some("0x1002")
            || !device.join("gpu_busy_percent").exists()
        {
            continue;
        }
        let dev_id = read_trim(&device.join("device")).unwrap_or_default();
        let name = pci_name(root, "1002", dev_id.trim_start_matches("0x"))
            .unwrap_or_else(|| "AMD Radeon".into());
        let hwmon = sorted_entries(&device.join("hwmon")).into_iter().next();
        out.push(AmdGpu {
            name,
            device,
            hwmon,
        });
    }
    out
}

impl AmdGpu {
    fn read(&self) -> SysfsGpu {
        let d = &self.device;
        let vram_total = read_u64(&d.join("mem_info_vram_total"));
        let vram_used = read_u64(&d.join("mem_info_vram_used"));
        let integrated = vram_total.is_some_and(|t| t <= IGPU_MAX_VRAM);
        let (temp_c, power_w) = match &self.hwmon {
            Some(h) => (
                temp_by_label(h, &["edge"])
                    .or_else(|| Some(h.join("temp1_input")))
                    .and_then(|p| read_u64(&p))
                    .map(|m| m as f64 / 1000.0),
                ["power1_average", "power1_input"]
                    .iter()
                    .find_map(|f| read_u64(&h.join(f)))
                    .map(|uw| uw as f64 / 1_000_000.0),
            ),
            None => (None, None),
        };
        SysfsGpu {
            metrics: GpuMetrics {
                name: Some(self.name.clone()),
                vendor: GpuVendor::Amd,
                usage_pct: read_u64(&d.join("gpu_busy_percent")).map(|v| v as f64),
                temp_c,
                power_w,
                vram: match (vram_used, vram_total) {
                    (None, None) => None,
                    (u, t) => Some(MemUsage {
                        used_bytes: u,
                        total_bytes: t,
                    }),
                },
            },
            integrated,
        }
    }
}

impl SysfsSensors {
    pub fn discover(root: &Path) -> Self {
        Self {
            cpu_temp: find_cpu_temp(root),
            rapl: find_rapl(root),
            gpus: find_amd_gpus(root),
            rapl_denied_logged: false,
        }
    }

    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if let Some(p) = &self.cpu_temp {
            parts.push(format!("temp. CPU {}", p.display()));
        }
        if let Some(r) = &self.rapl {
            parts.push(format!("RAPL ({} paquete/s)", r.zones.len()));
        }
        for g in &self.gpus {
            parts.push(format!("GPU {}", g.name));
        }
        if parts.is_empty() {
            "ninguno".into()
        } else {
            parts.join(", ")
        }
    }

    fn read_rapl(&mut self, now: Instant) -> Option<f64> {
        let rapl = self.rapl.as_mut()?;
        let mut total: u64 = 0;
        for (path, _) in &rapl.zones {
            match fs::read_to_string(path) {
                Ok(s) => total = total.wrapping_add(s.trim().parse::<u64>().ok()?),
                Err(e) => {
                    if e.kind() == ErrorKind::PermissionDenied && !self.rapl_denied_logged {
                        tracing::warn!(
                            "sin permiso para leer {} (sólo root): potencia de CPU en null. \
                             El instalador da lectura al grupo del agente.",
                            path.display()
                        );
                        self.rapl_denied_logged = true;
                    }
                    return None;
                }
            }
        }
        let range: u64 = rapl.zones.iter().map(|(_, m)| *m).sum();
        let prev = rapl.prev.replace((total, now));
        let (e0, t0) = prev?;
        let dt = now.duration_since(t0).as_secs_f64();
        if dt < 0.05 {
            return None;
        }
        // El contador da la vuelta al llegar a max_energy_range_uj.
        let delta = if total >= e0 {
            total - e0
        } else {
            range.saturating_sub(e0) + total
        };
        Some(delta as f64 / 1_000_000.0 / dt)
    }

    pub fn read(&mut self) -> SysfsReading {
        let cpu_temp_c = self
            .cpu_temp
            .as_ref()
            .and_then(|p| read_u64(p))
            .map(|m| m as f64 / 1000.0);
        let cpu_power_w = self.read_rapl(Instant::now());
        let mut gpus: Vec<SysfsGpu> = self.gpus.iter().map(AmdGpu::read).collect();
        // Primero las dedicadas y, entre ellas, la de más VRAM.
        gpus.sort_by_key(|g| {
            (
                g.integrated,
                std::cmp::Reverse(g.metrics.vram.and_then(|v| v.total_bytes).unwrap_or(0)),
            )
        });
        SysfsReading {
            cpu_temp_c,
            cpu_power_w,
            gpus,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::time::Duration;

    /// Árbol sysfs falso con la forma del Beelink (Ryzen 5 5560U + Vega).
    struct Fake(PathBuf);

    impl Fake {
        fn new(tag: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("hwdash-sysfs-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            Fake(root)
        }
        fn put(&self, rel: &str, content: &str) {
            let p = self.0.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, content).unwrap();
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    // Los nombres RAPL contienen «:», que Windows no admite en directorios.
    #[cfg(unix)]
    fn beelink(tag: &str) -> Fake {
        let f = Fake::new(tag);
        f.put("sys/class/hwmon/hwmon0/name", "nvme\n");
        f.put("sys/class/hwmon/hwmon0/temp1_input", "40000\n");
        f.put("sys/class/hwmon/hwmon1/name", "k10temp\n");
        f.put("sys/class/hwmon/hwmon1/temp1_label", "Tctl\n");
        f.put("sys/class/hwmon/hwmon1/temp1_input", "62125\n");
        let rapl = "sys/class/powercap/intel-rapl:0";
        f.put(&format!("{rapl}/name"), "package-0\n");
        f.put(&format!("{rapl}/max_energy_range_uj"), "65532610987\n");
        f.put(&format!("{rapl}/energy_uj"), "1000000\n");
        f.put("sys/class/powercap/intel-rapl:0:0/name", "core\n");
        f.put(
            "sys/class/powercap/intel-rapl:0:0/max_energy_range_uj",
            "65532610987\n",
        );
        f.put("sys/class/powercap/intel-rapl:0:0/energy_uj", "5\n");
        let dev = "sys/class/drm/card0/device";
        f.put(&format!("{dev}/vendor"), "0x1002\n");
        f.put(&format!("{dev}/device"), "0x1638\n");
        f.put(&format!("{dev}/gpu_busy_percent"), "17\n");
        f.put(&format!("{dev}/mem_info_vram_used"), "90963968\n");
        f.put(&format!("{dev}/mem_info_vram_total"), "134217728\n");
        f.put(&format!("{dev}/hwmon/hwmon3/temp1_label"), "edge\n");
        f.put(&format!("{dev}/hwmon/hwmon3/temp1_input"), "57000\n");
        f.put(&format!("{dev}/hwmon/hwmon3/power1_label"), "PPT\n");
        f.put(&format!("{dev}/hwmon/hwmon3/power1_input"), "7000000\n");
        f.put("sys/class/drm/card0-HDMI-A-1/status", "connected\n");
        f.put(
            "usr/share/misc/pci.ids",
            "# comentario\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t1636  Renoir\n\t1638  Cezanne [Radeon Vega Series / Radeon Vega Mobile Series]\n\t\t1002 0123  Subsistema\n10de  NVIDIA Corporation\n\t1638  No es AMD\n",
        );
        f
    }

    #[test]
    fn raspberry_temperature_ignores_nvme_and_rp1_adc() {
        let f = Fake::new("rpi");
        f.put("proc/device-tree/model", "Raspberry Pi 5 Model B Rev 1.0\0");
        assert!(crate::rpi::has_pmic_adc(&f.0));
        f.put("proc/device-tree/model", "Raspberry Pi 4 Model B Rev 1.5\0");
        assert!(!crate::rpi::has_pmic_adc(&f.0));
        f.put("sys/class/hwmon/hwmon0/name", "cpu_thermal\n");
        f.put("sys/class/hwmon/hwmon0/temp1_input", "47950\n");
        f.put("sys/class/hwmon/hwmon1/name", "nvme\n");
        f.put("sys/class/hwmon/hwmon1/temp1_input", "34850\n");
        f.put("sys/class/hwmon/hwmon2/name", "rp1_adc\n");
        f.put("sys/class/hwmon/hwmon2/temp1_input", "53729\n");
        let r = SysfsSensors::discover(&f.0).read();
        assert_eq!(r.cpu_temp_c, Some(47.95));
        assert_eq!(r.cpu_power_w, None);
        fs::remove_dir_all(f.0.join("sys/class/hwmon/hwmon0")).unwrap();
        assert_eq!(SysfsSensors::discover(&f.0).read().cpu_temp_c, None);
        f.put("sys/class/thermal/thermal_zone0/type", "cpu-thermal\n");
        f.put("sys/class/thermal/thermal_zone0/temp", "50150\n");
        assert_eq!(SysfsSensors::discover(&f.0).read().cpu_temp_c, Some(50.15));
        f.put("sys/class/thermal/thermal_zone0/temp", "sin lectura");
        assert_eq!(SysfsSensors::discover(&f.0).read().cpu_temp_c, None);
    }

    #[test]
    fn mediatek_router_uses_soc_temperature_not_ethernet_or_mcu() {
        let f = Fake::new("mt7987");
        for (i, name, temp) in [
            (0, "eth2p5g_thermal", "70000"),
            (1, "soc_thermal", "60402"),
            (2, "mcusys_thermal", "60302"),
        ] {
            f.put(&format!("sys/class/hwmon/hwmon{i}/name"), name);
            f.put(&format!("sys/class/hwmon/hwmon{i}/temp1_input"), temp);
        }
        assert_eq!(SysfsSensors::discover(&f.0).read().cpu_temp_c, Some(60.402));
    }

    #[cfg(unix)]
    #[test]
    fn reads_ryzen_apu_like_the_beelink() {
        let f = beelink("apu");
        let mut s = SysfsSensors::discover(&f.0);
        let r = s.read();
        assert_eq!(r.cpu_temp_c, Some(62.125));
        assert_eq!(
            r.cpu_power_w, None,
            "la primera lectura de RAPL no tiene delta"
        );
        assert_eq!(r.gpus.len(), 1, "los conectores card0-* no son GPUs");
        let g = &r.gpus[0];
        assert!(g.integrated, "128 MiB de VRAM reservada: APU");
        assert_eq!(g.metrics.name.as_deref(), Some("AMD Radeon Vega Series"));
        assert_eq!(g.metrics.usage_pct, Some(17.0));
        assert_eq!(g.metrics.temp_c, Some(57.0));
        assert_eq!(g.metrics.power_w, Some(7.0));
        assert_eq!(g.metrics.vram.unwrap().total_bytes, Some(134217728));
    }

    #[cfg(unix)]
    #[test]
    fn rapl_power_from_energy_delta_and_wraparound() {
        let f = beelink("rapl");
        let mut s = SysfsSensors::discover(&f.0);
        let t0 = Instant::now();
        assert_eq!(s.read_rapl(t0), None);
        // 15 J en 1 s -> 15 W (la subzona «core» no se suma).
        f.put("sys/class/powercap/intel-rapl:0/energy_uj", "16000000\n");
        let w = s.read_rapl(t0 + Duration::from_secs(1)).unwrap();
        assert!((w - 15.0).abs() < 1e-9, "{w}");
        // Vuelta del contador: de max-1 J a 4 J en 1 s -> 5 W.
        s.rapl.as_mut().unwrap().prev = Some((65532610987 - 1_000_000, t0));
        f.put("sys/class/powercap/intel-rapl:0/energy_uj", "4000000\n");
        let w = s.read_rapl(t0 + Duration::from_secs(1)).unwrap();
        assert!((w - 5.0).abs() < 1e-6, "{w}");
    }

    #[cfg(unix)]
    #[test]
    fn dedicated_gpu_first_and_intel_coretemp() {
        let f = beelink("dgpu");
        let dev = "sys/class/drm/card1/device";
        f.put(&format!("{dev}/vendor"), "0x1002\n");
        f.put(&format!("{dev}/device"), "0x73bf\n");
        f.put(&format!("{dev}/gpu_busy_percent"), "99\n");
        f.put(&format!("{dev}/mem_info_vram_total"), "17163091968\n");
        // Sin hwmon ni pci.ids para este id: nombre genérico, sin temp/potencia.
        let mut s = SysfsSensors::discover(&f.0);
        let r = s.read();
        assert_eq!(r.gpus.len(), 2);
        assert!(!r.gpus[0].integrated);
        assert_eq!(r.gpus[0].metrics.name.as_deref(), Some("AMD Radeon"));
        assert_eq!(r.gpus[0].metrics.temp_c, None);

        let g = Fake::new("intel");
        g.put("sys/class/hwmon/hwmon2/name", "coretemp\n");
        g.put("sys/class/hwmon/hwmon2/temp1_label", "Package id 0\n");
        g.put("sys/class/hwmon/hwmon2/temp1_input", "48000\n");
        g.put("sys/class/hwmon/hwmon2/temp2_label", "Core 0\n");
        g.put("sys/class/hwmon/hwmon2/temp2_input", "45000\n");
        let mut s = SysfsSensors::discover(&g.0);
        assert_eq!(s.read().cpu_temp_c, Some(48.0));
        assert!(s.read().gpus.is_empty());
    }
}
