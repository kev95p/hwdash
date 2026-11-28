//! Lectura del servidor web de LibreHardwareMonitor (`/data.json`).
//!
//! LHM (MPL-2.0) es la única fuente sin coste que da temperatura y potencia de
//! CPU en Windows: necesita un driver de kernel (PawnIO desde la v0.9.5) y
//! permisos de administrador. El agente consume su JSON en localhost en lugar
//! de enlazar la biblioteca .NET.
//!
//! Estructura del JSON (árbol): cada nodo tiene `id`, `Text`, `Min`, `Value`,
//! `Max`, `Children`; los nodos de hardware añaden `HardwareId` y los de
//! sensor `SensorId`, `Type` y `RawValue` (sin formato). Las versiones antiguas
//! sólo traen `Value` formateado con unidades y separador decimal del
//! sistema («45,5 °C»), así que se aceptan ambos.

use hwdash_protocol::GpuVendor;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct Sensor {
    pub hardware_id: String,
    pub hardware_name: String,
    pub sensor_id: String,
    pub text: String,
    pub kind: String,
    pub value: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LhmGpu {
    pub name: String,
    pub vendor: GpuVendor,
    pub usage_pct: Option<f64>,
    pub temp_c: Option<f64>,
    pub power_w: Option<f64>,
    pub vram_used_bytes: Option<u64>,
    pub vram_total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LhmReading {
    pub cpu_temp_c: Option<f64>,
    pub cpu_power_w: Option<f64>,
    /// GPU principal según LHM (prioriza NVIDIA y luego la de más VRAM, para
    /// no elegir la iGPU de un Ryzen frente a la tarjeta dedicada).
    pub gpu: Option<LhmGpu>,
}

/// Convierte `RawValue`/`Value` a número. Acepta números JSON y cadenas como
/// «45.5 °C», «45,5 °C» o «12 %».
pub fn parse_number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let token: String = s
                .trim()
                .chars()
                .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-'))
                .collect();
            token.replace(',', ".").parse().ok()
        }
        _ => None,
    }
    .filter(|x: &f64| x.is_finite())
}

pub fn collect_sensors(root: &Value) -> Vec<Sensor> {
    let mut out = Vec::new();
    walk(root, "", "", &mut out);
    out
}

fn walk(node: &Value, hw_id: &str, hw_name: &str, out: &mut Vec<Sensor>) {
    let text = node.get("Text").and_then(Value::as_str).unwrap_or("");
    let (hw_id, hw_name) = match node.get("HardwareId").and_then(Value::as_str) {
        Some(id) => (id, text),
        None => (hw_id, hw_name),
    };
    if let (Some(sensor_id), Some(kind)) = (
        node.get("SensorId").and_then(Value::as_str),
        node.get("Type").and_then(Value::as_str),
    ) {
        let value = node
            .get("RawValue")
            .and_then(parse_number)
            .or_else(|| node.get("Value").and_then(parse_number));
        if let Some(value) = value {
            // Si el nodo de hardware no trae HardwareId (versiones antiguas),
            // se deduce del SensorId: "/amdcpu/0/temperature/2" -> "/amdcpu/0".
            let derived;
            let hw = if hw_id.is_empty() {
                derived = sensor_id.split('/').take(3).collect::<Vec<_>>().join("/");
                derived.as_str()
            } else {
                hw_id
            };
            out.push(Sensor {
                hardware_id: hw.to_string(),
                hardware_name: hw_name.to_string(),
                sensor_id: sensor_id.to_string(),
                text: text.to_string(),
                kind: kind.to_string(),
                value,
            });
        }
    }
    if let Some(children) = node.get("Children").and_then(Value::as_array) {
        for c in children {
            walk(c, hw_id, hw_name, out);
        }
    }
}

/// Primer sensor del tipo dado cuyo texto contiene alguno de los patrones,
/// probando los patrones en orden de preferencia. Si ninguno coincide y
/// `fallback` es true, devuelve el primero de ese tipo.
fn pick<'a>(
    sensors: &[&'a Sensor],
    kind: &str,
    prefs: &[&str],
    fallback: bool,
) -> Option<&'a Sensor> {
    let of_kind: Vec<&&Sensor> = sensors
        .iter()
        .filter(|s| s.kind.eq_ignore_ascii_case(kind))
        .collect();
    for p in prefs {
        let p = p.to_ascii_lowercase();
        if let Some(s) = of_kind
            .iter()
            .find(|s| s.text.to_ascii_lowercase().contains(&p))
        {
            return Some(s);
        }
    }
    if fallback {
        of_kind.first().map(|s| **s)
    } else {
        None
    }
}

fn vendor_of(hw_id: &str) -> Option<GpuVendor> {
    let id = hw_id.to_ascii_lowercase();
    if !id.contains("gpu") {
        return None;
    }
    Some(if id.contains("nvidia") {
        GpuVendor::Nvidia
    } else if id.contains("amd") || id.contains("ati") {
        GpuVendor::Amd
    } else if id.contains("intel") {
        GpuVendor::Intel
    } else {
        GpuVendor::Unknown
    })
}

pub fn interpret(sensors: &[Sensor]) -> LhmReading {
    let cpu: Vec<&Sensor> = sensors
        .iter()
        .filter(|s| {
            let id = s.hardware_id.to_ascii_lowercase();
            id.starts_with("/amdcpu") || id.starts_with("/intelcpu") || id.starts_with("/cpu")
        })
        .collect();

    // AMD Zen: "Core (Tctl/Tdie)"; Intel: "CPU Package".
    let cpu_temp = pick(
        &cpu,
        "Temperature",
        &[
            "Tctl/Tdie",
            "Package",
            "Tdie",
            "Tctl",
            "Core Max",
            "Core Average",
        ],
        true,
    );
    let cpu_power = pick(&cpu, "Power", &["Package"], true);

    // Agrupar sensores por GPU.
    let mut gpu_ids: Vec<&str> = sensors
        .iter()
        .filter(|s| vendor_of(&s.hardware_id).is_some())
        .map(|s| s.hardware_id.as_str())
        .collect();
    gpu_ids.sort_unstable();
    gpu_ids.dedup();

    let gpus: Vec<LhmGpu> = gpu_ids
        .iter()
        .map(|id| {
            let ss: Vec<&Sensor> = sensors.iter().filter(|s| s.hardware_id == *id).collect();
            let mib = |v: f64| (v * 1024.0 * 1024.0) as u64;
            LhmGpu {
                name: ss
                    .first()
                    .map(|s| s.hardware_name.clone())
                    .unwrap_or_default(),
                vendor: vendor_of(id).unwrap_or_default(),
                usage_pct: pick(&ss, "Load", &["GPU Core", "D3D 3D"], false).map(|s| s.value),
                temp_c: pick(&ss, "Temperature", &["GPU Core", "GPU Hot Spot"], true)
                    .map(|s| s.value),
                power_w: pick(
                    &ss,
                    "Power",
                    &["GPU Package", "GPU Power", "GPU Core"],
                    true,
                )
                .map(|s| s.value),
                vram_used_bytes: pick(
                    &ss,
                    "SmallData",
                    &["GPU Memory Used", "D3D Dedicated Memory Used"],
                    false,
                )
                .map(|s| mib(s.value)),
                vram_total_bytes: pick(
                    &ss,
                    "SmallData",
                    &["GPU Memory Total", "D3D Dedicated Memory Total"],
                    false,
                )
                .map(|s| mib(s.value)),
            }
        })
        .collect();

    let gpu = gpus.into_iter().max_by_key(|g| {
        (
            g.vendor == GpuVendor::Nvidia,
            g.vram_total_bytes.unwrap_or(0),
        )
    });

    // Sin driver (PawnIO), LHM expone los sensores de CPU pero con valor 0.
    // Una CPU encendida nunca está a 0 °C ni consume 0 W: es «sin lectura».
    LhmReading {
        cpu_temp_c: cpu_temp.map(|s| s.value).filter(|v| *v > 0.0),
        cpu_power_w: cpu_power.map(|s| s.value).filter(|v| *v > 0.0),
        gpu,
    }
}

/// Origen de las lecturas estilo LHM: el helper embebido (por defecto en
/// Windows) o el servidor web de la app LibreHardwareMonitor.
pub enum LhmSource {
    Helper(Box<crate::helper::SensorHelper>),
    Http(LhmClient),
}

impl LhmSource {
    pub fn describe(&self) -> String {
        match self {
            LhmSource::Helper(h) => format!("helper {}", h.describe()),
            LhmSource::Http(c) => format!("LibreHardwareMonitor {}", c.url()),
        }
    }

    pub async fn read(&mut self) -> Result<LhmReading, String> {
        match self {
            LhmSource::Helper(h) => h.read().await,
            LhmSource::Http(c) => c.read().await,
        }
    }
}

pub struct LhmClient {
    url: String,
    auth: Option<(String, String)>,
    http: reqwest::Client,
}

impl LhmClient {
    pub fn new(url: String, auth: Option<(String, String)>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_millis(500))
            .build()
            .expect("cliente HTTP");
        Self { url, auth, http }
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub async fn read(&self) -> Result<LhmReading, String> {
        let mut req = self.http.get(&self.url);
        if let Some((u, p)) = &self.auth {
            req = req.basic_auth(u, Some(p));
        }
        let resp = req.send().await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status()));
        }
        let json: Value = resp.json().await.map_err(|e| e.to_string())?;
        Ok(interpret(&collect_sensors(&json)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sensor(id: &str, text: &str, kind: &str, raw: Value) -> Value {
        json!({"id": 0, "Text": text, "Min": "", "Value": "", "Max": "", "SensorId": id, "Type": kind, "RawValue": raw, "Children": []})
    }

    /// Árbol con la forma de LHM 0.9.x para un Ryzen + iGPU Radeon + RTX.
    fn sample_tree() -> Value {
        json!({"id": 0, "Text": "Sensor", "Children": [{
            "id": 1, "Text": "DESKTOP", "Children": [
                {"id": 2, "Text": "AMD Ryzen 5 9600X", "HardwareId": "/amdcpu/0", "Children": [
                    {"id": 3, "Text": "Temperatures", "Children": [
                        sensor("/amdcpu/0/temperature/3", "CCD1 (Tdie)", "Temperature", json!("58,3 °C")),
                        sensor("/amdcpu/0/temperature/2", "Core (Tctl/Tdie)", "Temperature", json!(61.25)),
                    ]},
                    {"id": 4, "Text": "Powers", "Children": [
                        sensor("/amdcpu/0/power/1", "Core #1 (SMU)", "Power", json!(5.1)),
                        sensor("/amdcpu/0/power/0", "Package", "Power", json!("71.9 W")),
                    ]},
                ]},
                {"id": 5, "Text": "AMD Radeon(TM) Graphics", "HardwareId": "/gpu-amd/0", "Children": [
                    sensor("/gpu-amd/0/temperature/0", "GPU Core", "Temperature", json!(45.0)),
                    sensor("/gpu-amd/0/smalldata/1", "GPU Memory Total", "SmallData", json!(512.0)),
                ]},
                {"id": 6, "Text": "NVIDIA GeForce RTX 5070 Ti", "HardwareId": "/gpu-nvidia/0", "Children": [
                    sensor("/gpu-nvidia/0/temperature/0", "GPU Core", "Temperature", json!(52.0)),
                    sensor("/gpu-nvidia/0/temperature/2", "GPU Hot Spot", "Temperature", json!(63.0)),
                    sensor("/gpu-nvidia/0/load/0", "GPU Core", "Load", json!(87.0)),
                    sensor("/gpu-nvidia/0/power/0", "GPU Package", "Power", json!(250.5)),
                    sensor("/gpu-nvidia/0/smalldata/1", "GPU Memory Used", "SmallData", json!(2048.0)),
                    sensor("/gpu-nvidia/0/smalldata/2", "GPU Memory Total", "SmallData", json!(16303.0)),
                ]},
            ]
        }]})
    }

    #[test]
    fn zero_cpu_readings_without_driver_are_missing() {
        // Lo que devuelve LibreHardwareMonitorLib en un 9600X sin PawnIO.
        let tree = json!({"Text": "root", "Children": [
            {"Text": "AMD Ryzen 5 9600X", "HardwareId": "/amdcpu/0", "Children": [
                sensor("/amdcpu/0/power/0", "Package", "Power", json!(0.0)),
                sensor("/amdcpu/0/temperature/2", "Core (Tctl/Tdie)", "Temperature", json!(0.0)),
            ]}
        ]});
        let r = interpret(&collect_sensors(&tree));
        assert_eq!(r.cpu_temp_c, None);
        assert_eq!(r.cpu_power_w, None);
    }

    #[test]
    fn parses_numbers_in_any_locale() {
        assert_eq!(parse_number(&json!("45,5 °C")), Some(45.5));
        assert_eq!(parse_number(&json!("45.5 °C")), Some(45.5));
        assert_eq!(parse_number(&json!(12)), Some(12.0));
        assert_eq!(parse_number(&json!("-")), None);
        assert_eq!(parse_number(&json!("")), None);
    }

    #[test]
    fn picks_ryzen_tctl_and_package_power() {
        let r = interpret(&collect_sensors(&sample_tree()));
        assert_eq!(r.cpu_temp_c, Some(61.25));
        assert_eq!(r.cpu_power_w, Some(71.9));
    }

    #[test]
    fn prefers_discrete_nvidia_over_igpu() {
        let g = interpret(&collect_sensors(&sample_tree())).gpu.unwrap();
        assert_eq!(g.vendor, GpuVendor::Nvidia);
        assert_eq!(g.name, "NVIDIA GeForce RTX 5070 Ti");
        assert_eq!(g.temp_c, Some(52.0));
        assert_eq!(g.usage_pct, Some(87.0));
        assert_eq!(g.power_w, Some(250.5));
        assert_eq!(g.vram_total_bytes, Some(16303 * 1024 * 1024));
        assert_eq!(g.vram_used_bytes, Some(2048 * 1024 * 1024));
    }

    #[test]
    fn falls_back_to_formatted_value_without_raw() {
        let tree = json!({"Text": "root", "Children": [
            {"Text": "Intel Core i5", "Children": [
                {"Text": "CPU Package", "SensorId": "/intelcpu/0/temperature/0", "Type": "Temperature", "Value": "48,0 °C"}
            ]}
        ]});
        let r = interpret(&collect_sensors(&tree));
        assert_eq!(r.cpu_temp_c, Some(48.0));
        assert_eq!(r.cpu_power_w, None);
        assert!(r.gpu.is_none());
    }
}
