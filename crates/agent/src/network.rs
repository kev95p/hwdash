//! Tasas del host: diferencias de contadores por interfaz y tiempo monotónico.
use hwdash_protocol::NetworkMetrics;
use std::collections::BTreeMap;
use std::time::Instant;
use sysinfo::Networks;

#[derive(Default)]
struct Counters {
    previous: BTreeMap<String, (u64, u64)>,
    at: Option<Instant>,
}

impl Counters {
    fn update(
        &mut self,
        current: BTreeMap<String, (u64, u64)>,
        now: Instant,
    ) -> Option<NetworkMetrics> {
        let elapsed = self
            .at
            .replace(now)
            .map(|t| now.duration_since(t).as_secs_f64());
        let old = std::mem::replace(&mut self.previous, current);
        if self.previous.is_empty() {
            return None;
        }
        let mut rx = None;
        let mut tx = None;
        if let Some(dt) = elapsed.filter(|dt| *dt > 0.0) {
            for (name, (received, sent)) in &self.previous {
                if let Some((old_rx, old_tx)) = old.get(name) {
                    if let Some(delta) = received.checked_sub(*old_rx) {
                        *rx.get_or_insert(0.0) += delta as f64 / dt;
                    }
                    if let Some(delta) = sent.checked_sub(*old_tx) {
                        *tx.get_or_insert(0.0) += delta as f64 / dt;
                    }
                }
            }
        }
        Some(NetworkMetrics {
            rx_bytes_per_s: rx,
            tx_bytes_per_s: tx,
        })
    }
}

pub struct NetworkSampler {
    networks: Option<Networks>,
    counters: Counters,
}

/// Windows expone nombres de adaptadores: excluir los virtuales conocidos.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_adapter(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ![
        "loopback",
        "vethernet",
        "tailscale",
        "wireguard",
        "tap-",
        "vpn",
        "bluetooth",
        "teredo",
        "isatap",
        "virtual",
        "wsl",
    ]
    .iter()
    .any(|part| name.contains(part))
}

fn physical_interface(name: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        // Incluye virtio del VPS; excluye bridge, veth, Docker y Tailscale.
        std::path::Path::new("/sys/class/net")
            .join(name)
            .join("device")
            .exists()
    }
    #[cfg(target_os = "macos")]
    {
        name.strip_prefix("en")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    }
    #[cfg(windows)]
    {
        windows_adapter(name)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        let _ = name;
        false
    }
}

impl NetworkSampler {
    pub fn new() -> Self {
        Self {
            networks: None,
            counters: Counters::default(),
        }
    }

    /// El llamador ejecuta esta E/S en un hilo con timeout y sin solapes.
    pub fn read(&mut self) -> Option<NetworkMetrics> {
        if self.networks.is_none() {
            self.networks = Networks::new().ok();
        }
        let networks = self.networks.as_mut()?;
        networks.refresh(true);
        let current = networks
            .iter()
            .filter_map(|(name, data)| {
                let name = name.to_str()?;
                physical_interface(name).then(|| {
                    (
                        name.to_string(),
                        (data.total_received(), data.total_transmitted()),
                    )
                })
            })
            .collect();
        self.counters.update(current, Instant::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn interfaces(entries: &[(&str, u64, u64)]) -> BTreeMap<String, (u64, u64)> {
        entries
            .iter()
            .map(|(n, r, t)| (n.to_string(), (*r, *t)))
            .collect()
    }

    #[test]
    fn rates_use_elapsed_time_and_sum_only_comparable_interfaces() {
        let mut c = Counters::default();
        let now = Instant::now();
        let first = c.update(interfaces(&[("eth0", 1000, 500)]), now).unwrap();
        assert_eq!(first.rx_bytes_per_s, None);
        let next = c
            .update(
                interfaces(&[("eth0", 4000, 1500), ("wlan0", 999999, 888888)]),
                now + Duration::from_secs(2),
            )
            .unwrap();
        assert_eq!(next.rx_bytes_per_s, Some(1500.0));
        assert_eq!(next.tx_bytes_per_s, Some(500.0));
        let next = c
            .update(
                interfaces(&[("eth0", 5000, 2500), ("wlan0", 1000999, 889888)]),
                now + Duration::from_secs(3),
            )
            .unwrap();
        assert_eq!(next.rx_bytes_per_s, Some(2000.0));
        assert_eq!(next.tx_bytes_per_s, Some(2000.0));
    }

    #[test]
    fn resets_removal_and_reappearance_do_not_create_spikes() {
        let mut c = Counters::default();
        let now = Instant::now();
        c.update(interfaces(&[("eth0", 999999, 999999)]), now);
        let n = c
            .update(
                interfaces(&[("eth0", 10, 20)]),
                now + Duration::from_secs(1),
            )
            .unwrap();
        assert_eq!(n.rx_bytes_per_s, None);
        assert_eq!(n.tx_bytes_per_s, None);
        assert!(
            c.update(BTreeMap::new(), now + Duration::from_secs(2))
                .is_none()
        );
        let n = c
            .update(
                interfaces(&[("eth0", 999999, 999999)]),
                now + Duration::from_secs(3),
            )
            .unwrap();
        assert_eq!(n.rx_bytes_per_s, None);
        let idle = c
            .update(
                interfaces(&[("eth0", 999999, 999999)]),
                now + Duration::from_secs(4),
            )
            .unwrap();
        assert_eq!(idle.rx_bytes_per_s, Some(0.0));
        assert_eq!(idle.tx_bytes_per_s, Some(0.0));
    }

    #[test]
    fn windows_excludes_tunnels_and_container_adapters() {
        for name in ["Ethernet", "Wi-Fi", "Intel I225"] {
            assert!(windows_adapter(name));
        }
        for name in [
            "Loopback Pseudo-Interface 1",
            "vEthernet (WSL)",
            "Tailscale",
            "WireGuard Tunnel",
            "TAP-Windows Adapter",
            "Bluetooth Network",
        ] {
            assert!(!windows_adapter(name));
        }
    }
}
