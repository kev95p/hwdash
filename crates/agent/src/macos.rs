//! Sensores de macOS.
//!
//! - Temperatura: sensores HID vía `sysinfo` (sin root). En Apple Silicon
//!   sólo hay sensores del SoC («PMU tdie*»), compartido por CPU y GPU: se
//!   usa su máximo como temperatura de CPU y la de GPU queda en `null` salvo
//!   que exista un sensor «GPU» propio (Macs Intel, M1).
//! - Uso de GPU: IORegistry, `IOAccelerator` → `PerformanceStatistics` →
//!   «Device Utilization %» (lo mismo que el Monitor de Actividad, sin root).
//! - Potencia de CPU y GPU: `powermetrics` (herramienta de Apple) como proceso
//!   hijo con salida plist cada segundo. Necesita root: el LaunchDaemon lo es;
//!   ejecutado a mano como usuario, esas dos métricas quedan en `null`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::Components;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct MacReading {
    pub cpu_temp_c: Option<f64>,
    pub cpu_power_w: Option<f64>,
    pub gpu_usage_pct: Option<f64>,
    pub gpu_temp_c: Option<f64>,
    pub gpu_power_w: Option<f64>,
}

/// Máximo de los sensores cuyo nombre cumple `pick`, descartando lecturas
/// imposibles (los «PMU tdev*» de algunos chips dan −9201 °C).
fn max_temp<'a>(
    sensors: impl Iterator<Item = (&'a str, f32)>,
    pick: impl Fn(&str) -> bool,
) -> Option<f64> {
    sensors
        .filter(|(l, t)| pick(l) && *t > 0.0 && *t < 150.0)
        .map(|(_, t)| t as f64)
        .fold(None, |m: Option<f64>, t| Some(m.map_or(t, |m| m.max(t))))
}

fn cpu_temp<'a>(sensors: impl Iterator<Item = (&'a str, f32)> + Clone) -> Option<f64> {
    // Apple Silicon: temperatura del die del SoC. Intel: sensores «CPU …».
    max_temp(sensors.clone(), |l| l.starts_with("PMU tdie"))
        .or_else(|| max_temp(sensors, |l| l.to_ascii_uppercase().contains("CPU")))
}

fn gpu_temp<'a>(sensors: impl Iterator<Item = (&'a str, f32)>) -> Option<f64> {
    max_temp(sensors, |l| l.to_ascii_uppercase().contains("GPU"))
}

/// Valor numérico de `<key>{key}</key>` en un plist XML de powermetrics.
fn plist_number(doc: &str, key: &str) -> Option<f64> {
    let tag = format!("<key>{key}</key>");
    let rest = doc[doc.find(&tag)? + tag.len()..].trim_start();
    let rest = rest
        .strip_prefix("<real>")
        .or_else(|| rest.strip_prefix("<integer>"))?;
    rest[..rest.find('<')?].trim().parse().ok()
}

/// Potencias en W de una muestra de powermetrics (vienen en mW).
pub fn parse_powermetrics(doc: &str) -> (Option<f64>, Option<f64>) {
    let w = |k| {
        plist_number(doc, k)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map(|mw| mw / 1000.0)
    };
    (w("cpu_power"), w("gpu_power"))
}

/// Última muestra de powermetrics: (instante, CPU W, GPU W).
type PowerSlot = Arc<Mutex<Option<(Instant, Option<f64>, Option<f64>)>>>;

unsafe extern "C" {
    fn geteuid() -> u32;
}

/// Lanza `powermetrics` y mantiene `slot` con la última muestra. Si muere,
/// lo relanza con espera exponencial. Sólo funciona como root.
fn spawn_powermetrics(slot: PowerSlot) {
    use tokio::io::AsyncReadExt;
    tokio::spawn(async move {
        let mut backoff = Duration::from_secs(2);
        loop {
            let child = tokio::process::Command::new("/usr/bin/powermetrics")
                .args([
                    "--samplers",
                    "cpu_power,gpu_power",
                    "-i",
                    "1000",
                    "-f",
                    "plist",
                    "-b",
                    "0",
                ])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .kill_on_drop(true)
                .spawn();
            let mut child = match child {
                Ok(c) => c,
                Err(e) => {
                    tracing::warn!("no se pudo lanzar powermetrics: {e}; potencia en null");
                    tokio::time::sleep(backoff).await;
                    backoff = (backoff * 2).min(Duration::from_secs(60));
                    continue;
                }
            };
            tracing::info!("powermetrics en marcha (potencia de CPU y GPU)");
            let mut out = child.stdout.take().expect("stdout");
            let mut buf: Vec<u8> = Vec::new();
            let mut chunk = [0u8; 16 * 1024];
            loop {
                match out.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        // Cada muestra es un plist completo terminado en NUL.
                        while let Some(end) = buf.iter().position(|b| *b == 0) {
                            let doc = String::from_utf8_lossy(&buf[..end]).into_owned();
                            buf.drain(..=end);
                            let (cpu, gpu) = parse_powermetrics(&doc);
                            if cpu.is_some() || gpu.is_some() {
                                backoff = Duration::from_secs(2);
                                *slot.lock().unwrap() = Some((Instant::now(), cpu, gpu));
                            }
                        }
                        if buf.len() > 4 * 1024 * 1024 {
                            buf.clear(); // salida inesperada: no crecer sin límite
                        }
                    }
                }
            }
            let _ = child.kill().await;
            tracing::warn!("powermetrics terminó; se relanza en {backoff:?}");
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(Duration::from_secs(60));
        }
    });
}

pub struct MacSensors {
    components: Components,
    power: Option<PowerSlot>,
}

impl MacSensors {
    /// Debe llamarse dentro del runtime de tokio (lanza powermetrics).
    pub fn new() -> Self {
        let components = Components::new_with_refreshed_list().unwrap_or_else(|e| {
            tracing::warn!("sin sensores de temperatura: {e}");
            Components::new().expect("Components::new")
        });
        let power = if unsafe { geteuid() } == 0 {
            let slot: PowerSlot = Arc::new(Mutex::new(None));
            spawn_powermetrics(slot.clone());
            Some(slot)
        } else {
            tracing::warn!(
                "el agente no corre como root: sin powermetrics, potencia de CPU y GPU en null \
                 (el LaunchDaemon de deploy/macos sí es root)"
            );
            None
        };
        Self { components, power }
    }

    pub fn describe(&self) -> String {
        let n = self.components.iter().count();
        format!(
            "{n} sensores de temperatura, uso de GPU por IOAccelerator, potencia {}",
            if self.power.is_some() {
                "por powermetrics"
            } else {
                "no disponible (no root)"
            }
        )
    }

    /// Lectura síncrona (IOKit/HID): llamar desde un hilo bloqueante.
    pub fn read(&mut self) -> MacReading {
        self.components.refresh(false);
        let sensors = || {
            self.components
                .iter()
                .filter_map(|c| Some((c.label(), c.temperature()?)))
        };
        let (cpu_power_w, gpu_power_w) = self
            .power
            .as_ref()
            .and_then(|s| *s.lock().unwrap())
            // Una muestra de hace más de 5 s ya no es «ahora».
            .filter(|(at, _, _)| at.elapsed() < Duration::from_secs(5))
            .map(|(_, c, g)| (c, g))
            .unwrap_or((None, None));
        MacReading {
            cpu_temp_c: cpu_temp(sensors()),
            gpu_temp_c: gpu_temp(sensors()),
            gpu_usage_pct: iokit::gpu_utilization(),
            cpu_power_w,
            gpu_power_w,
        }
    }
}

/// Lectura mínima del IORegistry con FFI directa a IOKit y CoreFoundation.
mod iokit {
    use std::ffi::{CStr, c_char, c_void};

    type CFTypeRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFDictionaryRef = *const c_void;

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const K_CF_NUMBER_SINT64_TYPE: i32 = 4;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(alloc: CFTypeRef, s: *const c_char, enc: u32) -> CFStringRef;
        fn CFDictionaryGetValue(d: CFDictionaryRef, key: CFTypeRef) -> CFTypeRef;
        fn CFGetTypeID(cf: CFTypeRef) -> usize;
        fn CFDictionaryGetTypeID() -> usize;
        fn CFNumberGetTypeID() -> usize;
        fn CFNumberGetValue(n: CFTypeRef, ty: i32, out: *mut c_void) -> bool;
        fn CFRelease(cf: CFTypeRef);
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOServiceMatching(name: *const c_char) -> CFDictionaryRef;
        fn IOServiceGetMatchingServices(port: u32, matching: CFDictionaryRef, it: *mut u32) -> i32;
        fn IOIteratorNext(it: u32) -> u32;
        fn IOObjectRelease(obj: u32) -> i32;
        fn IORegistryEntryCreateCFProperty(
            entry: u32,
            key: CFStringRef,
            alloc: CFTypeRef,
            opts: u32,
        ) -> CFTypeRef;
    }

    /// CFString propio que se libera al salir de ámbito.
    struct CfStr(CFStringRef);
    impl CfStr {
        fn new(s: &CStr) -> Option<Self> {
            let r = unsafe {
                CFStringCreateWithCString(std::ptr::null(), s.as_ptr(), K_CF_STRING_ENCODING_UTF8)
            };
            (!r.is_null()).then_some(CfStr(r))
        }
    }
    impl Drop for CfStr {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) }
        }
    }

    fn dict_i64(d: CFDictionaryRef, key: &CStr) -> Option<i64> {
        let k = CfStr::new(key)?;
        unsafe {
            let v = CFDictionaryGetValue(d, k.0);
            if v.is_null() || CFGetTypeID(v) != CFNumberGetTypeID() {
                return None;
            }
            let mut out: i64 = 0;
            CFNumberGetValue(v, K_CF_NUMBER_SINT64_TYPE, (&mut out as *mut i64).cast())
                .then_some(out)
        }
    }

    /// «Device Utilization %» de la primera GPU (IOAccelerator) que lo exponga.
    pub fn gpu_utilization() -> Option<f64> {
        let key = CfStr::new(c"PerformanceStatistics")?;
        let mut it: u32 = 0;
        // IOServiceGetMatchingServices consume la referencia del diccionario.
        let kr = unsafe {
            IOServiceGetMatchingServices(0, IOServiceMatching(c"IOAccelerator".as_ptr()), &mut it)
        };
        if kr != 0 {
            return None;
        }
        let mut result = None;
        loop {
            let entry = unsafe { IOIteratorNext(it) };
            if entry == 0 {
                break;
            }
            if result.is_none() {
                let stats =
                    unsafe { IORegistryEntryCreateCFProperty(entry, key.0, std::ptr::null(), 0) };
                if !stats.is_null() {
                    if unsafe { CFGetTypeID(stats) == CFDictionaryGetTypeID() } {
                        result = dict_i64(stats, c"Device Utilization %").map(|v| v as f64);
                    }
                    unsafe { CFRelease(stats) };
                }
            }
            unsafe { IOObjectRelease(entry) };
        }
        unsafe { IOObjectRelease(it) };
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soc_die_temperature_ignores_bogus_sensors() {
        // Lo que devuelve sysinfo en un M5 Pro con macOS 27.2.
        let s = [
            ("PMU tdev1", -9201.143),
            ("PMU tdie1", 38.6),
            ("PMU tdie8", 39.57),
            ("PMU tcal", 51.8),
            ("NAND CH0 temp", 34.0),
        ];
        assert_eq!(cpu_temp(s.iter().copied()), Some(39.57f32 as f64));
        assert_eq!(
            gpu_temp(s.iter().copied()),
            None,
            "no hay sensor de GPU propio"
        );

        let intel = [("CPU Proximity", 55.0), ("GPU MTR Temp Sensor1", 48.0)];
        assert_eq!(cpu_temp(intel.iter().copied()), Some(55.0));
        assert_eq!(gpu_temp(intel.iter().copied()), Some(48.0));
    }

    #[test]
    fn parses_powermetrics_plist() {
        let doc = "<?xml version=\"1.0\"?><plist><dict>\n<key>processor</key>\n<dict>\n\
            <key>cpu_energy</key><integer>812</integer>\n\
            <key>cpu_power</key>\n\t<real>812.5</real>\n\
            <key>gpu_power</key><integer>37</integer>\n\
            </dict></dict></plist>";
        assert_eq!(parse_powermetrics(doc), (Some(0.8125), Some(0.037)));
        assert_eq!(parse_powermetrics("<plist/>"), (None, None));
    }

    #[test]
    fn reads_gpu_utilization_from_ioregistry() {
        // En un Mac real devuelve un valor; en las VMs de CI puede no haber
        // IOAccelerator. Lo que no puede pasar es un valor fuera de rango o
        // un cuelgue en la FFI.
        let u = iokit::gpu_utilization();
        if std::env::var_os("CI").is_none() {
            assert!(u.is_some(), "sin IOAccelerator en un Mac real");
        }
        assert!(u.is_none_or(|v| (0.0..=100.0).contains(&v)), "{u:?}");
    }
}
