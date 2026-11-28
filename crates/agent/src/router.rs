//! Consultas de sólo lectura a GL.iNet/OpenWrt. No cambia UCI, clientes ni red.
use hwdash_protocol::{RouterClient, RouterMetrics};
use serde_json::Value;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

pub struct RouterSampler;

fn rate(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|n| n.is_finite() && *n >= 0.0)
}

async fn query(object: &str, method: &str) -> Option<Value> {
    let mut command = Command::new("/bin/ubus");
    command
        .args(["call", object, method])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_millis(300), command.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() || output.stdout.len() > 4 * 1024 * 1024 {
        return None;
    }
    serde_json::from_slice(&output.stdout).ok()
}

impl RouterSampler {
    pub fn new() -> Self {
        Self
    }

    fn clients(doc: &Value) -> Option<Vec<RouterClient>> {
        let clients = doc.get("clients")?.as_object()?;
        let mut rows = Vec::new();
        for (id, c) in clients
            .iter()
            .filter(|(_, c)| c["online"].as_bool() == Some(true))
            .take(256)
        {
            let ip = c["ip"]
                .as_str()
                .and_then(|s| s.parse::<std::net::IpAddr>().ok())
                .map(|ip| ip.to_string());
            let name = c["name"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| ip.as_deref().unwrap_or(id));
            rows.push(RouterClient {
                id: id.chars().take(64).collect(),
                name: name.chars().take(80).collect(),
                ip,
                rx_bytes_per_s: rate(&c["rx"]),
                tx_bytes_per_s: rate(&c["tx"]),
            });
        }
        Some(rows)
    }

    pub async fn read(&mut self) -> RouterMetrics {
        let (clients, wan) = tokio::join!(
            query("gl-clients", "list"),
            query("network.interface.wan", "status")
        );
        let clients = clients.and_then(|c| Self::clients(&c));
        RouterMetrics {
            wan_up: wan.and_then(|w| w["up"].as_bool()),
            clients,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn firmware_rates_are_bytes_per_second_and_offline_clients_are_excluded() {
        let data = json!({"clients":{
            "aa:bb": {"online":true,"name":"Equipo","ip":"192.0.2.4","rx":282421,"tx":"10154","total_rx":"264317873601"},
            "cc:dd": {"online":false,"rx":999999,"tx":999999}
        }});
        let rows = RouterSampler::clients(&data).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].rx_bytes_per_s, Some(282421.0));
        assert_eq!(rows[0].tx_bytes_per_s, Some(10154.0));
    }

    #[test]
    fn empty_failed_invalid_and_zero_readings_are_distinct() {
        assert_eq!(RouterSampler::clients(&json!({})), None);
        assert_eq!(RouterSampler::clients(&json!({"clients":{}})), Some(vec![]));
        let rows = RouterSampler::clients(
            &json!({"clients":{"x":{"online":true,"name":"","ip":"bad","rx":"NaN","tx":-1}}}),
        )
        .unwrap();
        assert_eq!(rows[0].name, "x");
        assert_eq!(rows[0].ip, None);
        assert_eq!(rows[0].rx_bytes_per_s, None);
        assert_eq!(rows[0].tx_bytes_per_s, None);
        assert_eq!(rate(&json!(0)), Some(0.0));
    }
}
