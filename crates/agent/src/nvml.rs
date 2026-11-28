//! GPU NVIDIA vía NVML (biblioteca incluida en el driver: `nvml.dll` en
//! Windows, `libnvidia-ml.so.1` en Linux). Se carga dinámicamente en tiempo
//! de ejecución, así que el agente arranca igual en equipos sin NVIDIA.
//! Funciona sin sesión gráfica (servicio / SYSTEM).

use hwdash_protocol::{GpuMetrics, GpuVendor, MemUsage};
use nvml_wrapper::Nvml;
use nvml_wrapper::enum_wrappers::device::TemperatureSensor;

pub struct NvmlSource {
    nvml: Nvml,
}

impl NvmlSource {
    pub fn init() -> Result<Self, String> {
        match Nvml::init() {
            Ok(nvml) => Ok(Self { nvml }),
            Err(first) => {
                // Instalaciones de driver no-DCH dejan nvml.dll fuera del PATH.
                #[cfg(windows)]
                {
                    let base = std::env::var("ProgramW6432")
                        .unwrap_or_else(|_| r"C:\Program Files".into());
                    let path = format!(r"{base}\NVIDIA Corporation\NVSMI\nvml.dll");
                    if let Ok(nvml) = Nvml::builder().lib_path(std::ffi::OsStr::new(&path)).init() {
                        return Ok(Self { nvml });
                    }
                }
                Err(first.to_string())
            }
        }
    }

    /// Lee todas las GPUs. Cada métrica que el driver no soporte queda en
    /// `None` en lugar de invalidar la muestra completa.
    pub fn read(&self) -> Vec<GpuMetrics> {
        let count = self.nvml.device_count().unwrap_or(0);
        (0..count)
            .filter_map(|i| self.nvml.device_by_index(i).ok())
            .map(|d| {
                let mem = d.memory_info().ok();
                GpuMetrics {
                    name: d.name().ok(),
                    vendor: GpuVendor::Nvidia,
                    usage_pct: d.utilization_rates().ok().map(|u| u.gpu as f64),
                    temp_c: d.temperature(TemperatureSensor::Gpu).ok().map(|t| t as f64),
                    // NVML reporta milivatios.
                    power_w: d.power_usage().ok().map(|mw| mw as f64 / 1000.0),
                    vram: mem.map(|m| MemUsage {
                        used_bytes: Some(m.used),
                        total_bytes: Some(m.total),
                    }),
                }
            })
            .collect()
    }
}
