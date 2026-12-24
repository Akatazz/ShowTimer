use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use tracing::{debug, warn};

use crate::protocol::DiscoveredPeer;

pub const MDNS_SERVICE_TYPE: &str = "_showtimer._tcp.local.";

/// Advertises this ShowTimer instance over LAN via mDNS and discovers sibling consoles.
pub struct MdnsDiscovery {
    daemon: Option<ServiceDaemon>,
    peers: Arc<RwLock<HashMap<String, DiscoveredPeer>>>,
    registered_fullname: Option<String>,
}

impl MdnsDiscovery {
    pub fn start(
        device_name: &str,
        role: &str,
        show_title: &str,
        port: u16,
        advertise: bool,
    ) -> Self {
        let peers = Arc::new(RwLock::new(HashMap::new()));
        let daemon = match ServiceDaemon::new() {
            Ok(d) => d,
            Err(e) => {
                warn!("mDNS daemon could not start (continuing without discovery): {e}");
                return Self {
                    daemon: None,
                    peers,
                    registered_fullname: None,
                };
            }
        };

        let mut registered_fullname = None;
        if advertise {
            let host_label = sanitize_label(device_name);
            let host_name = format!("{host_label}.local.");
            let mut props = HashMap::new();
            props.insert("role".to_string(), role.to_string());
            props.insert("show".to_string(), show_title.to_string());
            props.insert("version".to_string(), "1".to_string());

            match ServiceInfo::new(
                MDNS_SERVICE_TYPE,
                device_name,
                &host_name,
                "",
                port,
                Some(props),
            ) {
                Ok(info) => {
                    let info = info.enable_addr_auto();
                    let fullname = info.get_fullname().to_string();
                    if let Err(e) = daemon.register(info) {
                        warn!("mDNS register error: {e}");
                    } else {
                        registered_fullname = Some(fullname);
                    }
                }
                Err(e) => warn!("mDNS ServiceInfo error: {e}"),
            }
        }

        if let Ok(receiver) = daemon.browse(MDNS_SERVICE_TYPE) {
            let peers_bg = peers.clone();
            std::thread::spawn(move || {
                while let Ok(event) = receiver.recv() {
                    match event {
                        ServiceEvent::ServiceResolved(info) => {
                            let ip = info
                                .get_addresses_v4()
                                .into_iter()
                                .next()
                                .map(|a| a.to_string())
                                .unwrap_or_default();
                            if ip.is_empty() {
                                continue;
                            }
                            let now_ms = SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .map(|d| d.as_millis() as i64)
                                .unwrap_or(0);
                            let role = info
                                .get_property_val_str("role")
                                .unwrap_or("leader")
                                .to_string();
                            let show_title =
                                info.get_property_val_str("show").unwrap_or("").to_string();
                            let peer = DiscoveredPeer {
                                instance_name: info.get_fullname().to_string(),
                                host: info.get_hostname().to_string(),
                                ip,
                                port: info.get_port(),
                                role,
                                show_title,
                                last_seen_utc_ms: now_ms,
                            };
                            if let Ok(mut guard) = peers_bg.write() {
                                guard.insert(peer.instance_name.clone(), peer);
                            }
                        }
                        ServiceEvent::ServiceRemoved(_, fullname) => {
                            if let Ok(mut guard) = peers_bg.write() {
                                guard.remove(&fullname);
                            }
                        }
                        other => debug!("mDNS event: {other:?}"),
                    }
                }
            });
        }

        Self {
            daemon: Some(daemon),
            peers,
            registered_fullname,
        }
    }

    pub fn peers(&self) -> Vec<DiscoveredPeer> {
        self.peers
            .read()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn stop(&mut self) {
        if let Some(daemon) = self.daemon.take() {
            if let Some(fullname) = self.registered_fullname.take() {
                let _ = daemon.unregister(&fullname);
            }
            let _ = daemon.shutdown();
        }
    }
}

impl Drop for MdnsDiscovery {
    fn drop(&mut self) {
        self.stop();
    }
}

fn sanitize_label(input: &str) -> String {
    let cleaned: String = input
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-');
    if trimmed.is_empty() {
        "showtimer".to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}
