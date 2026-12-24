use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, UdpSocket};

use network_interface::{Addr, NetworkInterface, NetworkInterfaceConfig};
use serde::{Deserialize, Serialize};

use crate::config::{DmxProtocol, OutputAction, ShowControlConfig};
use crate::dmx::{DiscoveredArtNetNode, ObservedSacnSource};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalNetworkInterface {
    pub name: String,
    pub ipv4: String,
    pub netmask: Option<String>,
    pub broadcast: Option<String>,
    pub is_loopback: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticLevel {
    Ok,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticIssue {
    pub level: DiagnosticLevel,
    pub code: String,
    pub title: String,
    pub detail: String,
    pub remediation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkDiagnosticReport {
    pub interfaces: Vec<LocalNetworkInterface>,
    pub issues: Vec<DiagnosticIssue>,
    pub artnet_nodes: Vec<DiscoveredArtNetNode>,
    pub sacn_sources: Vec<ObservedSacnSource>,
}

/// Enumerates all IPv4 local network interfaces so operators can pin Show Control / Lighting traffic
/// to the dedicated production NIC instead of accidentally broadcasting over Wi-Fi.
pub fn list_network_interfaces() -> Vec<LocalNetworkInterface> {
    let mut out = Vec::new();
    let Ok(ifaces) = NetworkInterface::show() else {
        return out;
    };
    for iface in ifaces {
        for addr in iface.addr {
            if let Addr::V4(v4) = addr {
                out.push(LocalNetworkInterface {
                    name: iface.name.clone(),
                    ipv4: v4.ip.to_string(),
                    netmask: v4.netmask.map(|m| m.to_string()),
                    broadcast: v4.broadcast.map(|b| b.to_string()),
                    is_loopback: v4.ip.is_loopback(),
                });
            }
        }
    }
    out
}

/// Probes whether a local UDP or TCP port can currently be bound on the chosen interface.
pub fn probe_port_available(bind_interface: &str, port: u16, is_tcp: bool) -> Result<(), String> {
    let ip: Ipv4Addr = bind_interface.parse().unwrap_or(Ipv4Addr::UNSPECIFIED);
    let addr = SocketAddr::new(IpAddr::V4(ip), port);
    if is_tcp {
        TcpListener::bind(addr)
            .map(|_| ())
            .map_err(|e| format!("TCP {addr} unavailable: {e}"))
    } else {
        UdpSocket::bind(addr)
            .map(|_| ())
            .map_err(|e| format!("UDP {addr} unavailable: {e}"))
    }
}

/// Analyzes ShowControlConfig + Sync port for port collisions, loopback loops,
/// multi-NIC wildcard multicast/broadcast hazards, and duplicate DMX universe/channel mappings.
pub fn analyze_configuration_conflicts(
    cfg: &ShowControlConfig,
    sync_port: u16,
    interfaces: &[LocalNetworkInterface],
) -> Vec<DiagnosticIssue> {
    let mut issues = Vec::new();

    // 1. Check TCP port collisions (Sync vs Companion)
    if cfg.inputs.companion.enabled && cfg.inputs.companion.port == sync_port {
        issues.push(DiagnosticIssue {
            level: DiagnosticLevel::Warning,
            code: "PORT_SHARED_SYNC_COMPANION".into(),
            title: "Companion port matches Sync/Stage Display port".into(),
            detail: format!(
                "Both Sync/Stage Display and standalone Companion listener are configured for TCP port {sync_port}."
            ),
            remediation: "Set Companion to a distinct port (e.g., 8089) or connect Companion directly to the shared Sync server URL.".into(),
        });
    }

    // 2. Check UDP port collisions (OSC In vs Raw UDP In vs Art-Net 6454 vs sACN 5568)
    let mut udp_ports: HashMap<u16, Vec<&str>> = HashMap::new();
    if cfg.inputs.osc_in.enabled {
        udp_ports
            .entry(cfg.inputs.osc_in.port)
            .or_default()
            .push("OSC Input");
    }
    if cfg.inputs.net_in.enabled && cfg.inputs.net_in.transport == crate::config::NetTransport::Udp
    {
        udp_ports
            .entry(cfg.inputs.net_in.port)
            .or_default()
            .push("Raw UDP Input");
    }
    if cfg.outputs.artnet.enabled {
        udp_ports
            .entry(cfg.outputs.artnet.port)
            .or_default()
            .push("Art-Net Output");
    }
    for (port, owners) in udp_ports {
        if owners.len() > 1 {
            issues.push(DiagnosticIssue {
                level: DiagnosticLevel::Error,
                code: "UDP_PORT_COLLISION".into(),
                title: format!("UDP port {port} collision"),
                detail: format!("Multiple services share UDP port {port}: {}", owners.join(", ")),
                remediation: "Assign distinct UDP ports to each service (keep Art-Net on 6454 and OSC on 8000+).".into(),
            });
        }
    }

    // 3. Detect OSC localhost loopback hazard
    if cfg.inputs.osc_in.enabled {
        for tgt in &cfg.outputs.osc_targets {
            if tgt.enabled
                && (tgt.host == "127.0.0.1" || tgt.host.eq_ignore_ascii_case("localhost"))
                && tgt.port == cfg.inputs.osc_in.port
            {
                issues.push(DiagnosticIssue {
                    level: DiagnosticLevel::Error,
                    code: "OSC_LOOPBACK_RISK".into(),
                    title: format!("OSC loopback detected on target '{}'", tgt.name),
                    detail: format!(
                        "OSC Output '{}' sends to {}:{} which is the same port as ShowTimer's OSC Input.",
                        tgt.name, tgt.host, tgt.port
                    ),
                    remediation: "Change the outbound OSC target port or host so outbound cues cannot loop back into ShowTimer.".into(),
                });
            }
        }
    }

    // 4. Multi-NIC wildcard warning for Art-Net / sACN lighting networks
    let non_loopback_count = interfaces.iter().filter(|i| !i.is_loopback).count();
    if non_loopback_count > 1 {
        if cfg.outputs.artnet.enabled && cfg.outputs.artnet.bind_interface == "0.0.0.0" {
            issues.push(DiagnosticIssue {
                level: DiagnosticLevel::Warning,
                code: "ARTNET_WILDCARD_MULTI_NIC".into(),
                title: "Art-Net bound to All Interfaces (0.0.0.0) on multi-NIC host".into(),
                detail: format!(
                    "Detected {non_loopback_count} active network interfaces. Wildcard binding may route Art-Net traffic onto Wi-Fi instead of your Lighting VLAN."
                ),
                remediation: "Select your dedicated Lighting / Show Control NIC IP under Cue & Data Outputs -> Art-Net.".into(),
            });
        }
        if cfg.outputs.sacn.enabled
            && cfg.outputs.sacn.use_multicast
            && cfg.outputs.sacn.bind_interface == "0.0.0.0"
        {
            issues.push(DiagnosticIssue {
                level: DiagnosticLevel::Warning,
                code: "SACN_MULTICAST_MULTI_NIC".into(),
                title: "sACN Multicast bound to 0.0.0.0 on multi-NIC host".into(),
                detail: "Multicast sACN packets may exit the OS default gateway interface instead of the Lighting NIC.".into(),
                remediation: "Pin sACN Bind Interface to the exact IPv4 address of your Lighting network adapter.".into(),
            });
        }
    }

    // 5. Duplicate DMX (protocol, universe, channel) mapping detector
    let mut dmx_owners: HashMap<(u8, u16, u16), Vec<String>> = HashMap::new();
    let all_mappings = cfg
        .global_mappings
        .iter()
        .chain(cfg.per_show_mappings.values().flat_map(|v| v.iter()));
    for m in all_mappings {
        if !m.enabled {
            continue;
        }
        if let OutputAction::Dmx {
            protocol,
            universe,
            channel,
            ..
        } = &m.action
        {
            let protos: &[u8] = match protocol {
                DmxProtocol::ArtNet => &[1],
                DmxProtocol::Sacn => &[2],
                DmxProtocol::Both => &[1, 2],
            };
            for &p in protos {
                dmx_owners
                    .entry((p, *universe, *channel))
                    .or_default()
                    .push(m.name.clone());
            }
        }
    }
    for ((p, univ, ch), names) in dmx_owners {
        if names.len() > 1 {
            let p_label = if p == 1 { "Art-Net" } else { "sACN" };
            issues.push(DiagnosticIssue {
                level: DiagnosticLevel::Warning,
                code: "DUPLICATE_DMX_CHANNEL".into(),
                title: format!("Multiple cues target {p_label} Universe {univ} Ch {ch}"),
                detail: format!("Mapped by: {}", names.join(", ")),
                remediation: "Verify whether HTP/LTP merging on this channel is intentional, or assign separate DMX addresses to avoid conflicting cues.".into(),
            });
        }
    }

    if issues.is_empty() {
        issues.push(DiagnosticIssue {
            level: DiagnosticLevel::Ok,
            code: "ALL_CLEAR".into(),
            title: "No port, loopback, or DMX address conflicts detected".into(),
            detail: "All configured remote inputs and cue outputs pass pre-flight validation."
                .into(),
            remediation: "You are clear to arm outputs when ready for live show.".into(),
        });
    }

    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{CueMapping, DmxBehavior, TriggerEventKey};
    use uuid::Uuid;

    #[test]
    fn detects_loopback_multi_nic_and_duplicate_dmx_conflicts() {
        let mut cfg = ShowControlConfig::default();
        cfg.inputs.osc_in.enabled = true;
        cfg.inputs.osc_in.port = 8000;
        cfg.outputs.osc_targets[0].enabled = true;
        cfg.outputs.osc_targets[0].host = "127.0.0.1".into();
        cfg.outputs.osc_targets[0].port = 8000;
        cfg.outputs.sacn.enabled = true;
        cfg.outputs.sacn.bind_interface = "0.0.0.0".into();

        cfg.global_mappings.push(CueMapping {
            id: Uuid::new_v4(),
            name: "Cue A".into(),
            enabled: true,
            trigger: TriggerEventKey::ShowStarted,
            action: OutputAction::Dmx {
                protocol: DmxProtocol::Sacn,
                universe: 1,
                channel: 10,
                behavior: DmxBehavior::Static { value: 255 },
            },
            cooldown_ms: None,
            notes: String::new(),
        });
        cfg.global_mappings.push(CueMapping {
            id: Uuid::new_v4(),
            name: "Cue B".into(),
            enabled: true,
            trigger: TriggerEventKey::OvertimeEntered,
            action: OutputAction::Dmx {
                protocol: DmxProtocol::Sacn,
                universe: 1,
                channel: 10,
                behavior: DmxBehavior::Static { value: 128 },
            },
            cooldown_ms: None,
            notes: String::new(),
        });

        let fake_ifaces = vec![
            LocalNetworkInterface {
                name: "Ethernet (Lighting)".into(),
                ipv4: "10.0.1.50".into(),
                netmask: Some("255.255.255.0".into()),
                broadcast: Some("10.0.1.255".into()),
                is_loopback: false,
            },
            LocalNetworkInterface {
                name: "Wi-Fi".into(),
                ipv4: "192.168.1.40".into(),
                netmask: Some("255.255.255.0".into()),
                broadcast: Some("192.168.1.255".into()),
                is_loopback: false,
            },
        ];

        let issues = analyze_configuration_conflicts(&cfg, 8088, &fake_ifaces);
        assert!(issues.iter().any(|i| i.code == "OSC_LOOPBACK_RISK"));
        assert!(issues.iter().any(|i| i.code == "SACN_MULTICAST_MULTI_NIC"));
        assert!(issues.iter().any(|i| i.code == "DUPLICATE_DMX_CHANNEL"));
    }
}
