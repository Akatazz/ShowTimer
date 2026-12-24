pub mod client;
pub mod clock_sync;
pub mod discovery;
pub mod protocol;
pub mod server;

use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use network_interface::{Addr, NetworkInterface, NetworkInterfaceConfig};
use showtimer_core::ShowEngine;
use tokio::sync::RwLock;

pub use client::*;
pub use clock_sync::*;
pub use discovery::*;
pub use protocol::*;
pub use server::*;

/// Coordinates Leader HTTP/WS + Stage Display hosting, Follower WebSocket sync, and mDNS discovery.
pub struct SyncManager {
    engine: Arc<ShowEngine>,
    config: RwLock<SyncConfig>,
    server: RwLock<Option<RunningSyncServer>>,
    follower: RwLock<Option<FollowerSyncClient>>,
    mdns: RwLock<Option<MdnsDiscovery>>,
    stage_dist_dir: Option<PathBuf>,
    last_error: RwLock<Option<String>>,
}

impl SyncManager {
    pub fn new(
        engine: Arc<ShowEngine>,
        config: SyncConfig,
        stage_dist_dir: Option<PathBuf>,
    ) -> Self {
        Self {
            engine,
            config: RwLock::new(config),
            server: RwLock::new(None),
            follower: RwLock::new(None),
            mdns: RwLock::new(None),
            stage_dist_dir,
            last_error: RwLock::new(None),
        }
    }

    pub async fn reconfigure(
        &self,
        new_config: SyncConfig,
        extra_routes: Option<Router>,
    ) -> Result<SyncStatus, String> {
        self.stop_all().await;
        *self.config.write().await = new_config.clone();
        *self.last_error.write().await = None;

        // Start embedded HTTP/WS + Stage Display server whenever Leader, Standalone (for Stage Display),
        // or HotStandby.
        let bound_port = match start_sync_server(
            self.engine.clone(),
            new_config.clone(),
            self.stage_dist_dir.clone(),
            extra_routes,
        )
        .await
        {
            Ok(srv) => {
                let p = srv.bound_addr.port();
                *self.server.write().await = Some(srv);
                p
            }
            Err(e) => {
                let msg = format!(
                    "Failed to bind sync/stage server on {}:{}: {e}",
                    new_config.bind_interface, new_config.port
                );
                *self.last_error.write().await = Some(msg.clone());
                return Err(msg);
            }
        };

        if matches!(new_config.role, SyncRole::Follower | SyncRole::HotStandby)
            && let Some(ref url) = new_config.leader_url
        {
            let client = FollowerSyncClient::connect(
                url.clone(),
                new_config.device_name.clone(),
                ClientRole::Operator,
                new_config.auth_token.clone(),
                self.engine.clone(),
            );
            *self.follower.write().await = Some(client);
        }

        if new_config.enable_mdns {
            let show_title = self.engine.current_show().title;
            let advertise = matches!(new_config.role, SyncRole::Leader | SyncRole::HotStandby);
            let role_str = format!("{:?}", new_config.role).to_lowercase();
            let disc = MdnsDiscovery::start(
                &new_config.device_name,
                &role_str,
                &show_title,
                bound_port,
                advertise,
            );
            *self.mdns.write().await = Some(disc);
        }

        Ok(self.status().await)
    }

    /// Loopback Stage Display URL for the local operator machine.
    pub async fn local_stage_display_url(&self) -> Option<String> {
        self.server
            .read()
            .await
            .as_ref()
            .map(|srv| format!("http://127.0.0.1:{}/stage", srv.bound_addr.port()))
    }

    pub async fn stop_all(&self) {
        if let Some(srv) = self.server.write().await.take() {
            srv.shutdown();
        }
        if let Some(cli) = self.follower.write().await.take() {
            cli.disconnect();
        }
        if let Some(mut disc) = self.mdns.write().await.take() {
            disc.stop();
        }
    }

    pub async fn status(&self) -> SyncStatus {
        let cfg = self.config.read().await.clone();
        let srv_guard = self.server.read().await;
        let (listening, listening_url, stage_display_url, connected_clients) =
            if let Some(srv) = srv_guard.as_ref() {
                let host = advertised_sync_host(&cfg.bind_interface);
                let port = srv.bound_addr.port();
                (
                    true,
                    Some(format!("ws://{host}:{port}/ws/sync")),
                    Some(format!("http://{host}:{port}/stage")),
                    srv.connected_count(),
                )
            } else {
                (false, None, None, 0)
            };

        let (leader_connected, clock_offset_ms, rtt_ms, follower_err) =
            if let Some(cli) = self.follower.read().await.as_ref() {
                (
                    cli.is_connected(),
                    cli.clock_offset_ms(),
                    cli.rtt_ms(),
                    cli.last_error().await,
                )
            } else {
                (false, 0, 0, None)
            };

        let peers = self
            .mdns
            .read()
            .await
            .as_ref()
            .map(|d| d.peers())
            .unwrap_or_default();

        let last_error = self.last_error.read().await.clone().or(follower_err);

        SyncStatus {
            role: cfg.role,
            listening,
            listening_url,
            stage_display_url,
            connected_clients,
            leader_connected,
            clock_offset_ms,
            rtt_ms,
            discovered_peers: peers,
            last_error,
        }
    }
}

/// Host advertised in operator-facing sync and Stage Display URLs.
/// Wildcard binds (`0.0.0.0`) resolve to a real LAN IPv4 when one is present.
pub fn advertised_sync_host(bind_interface: &str) -> String {
    if bind_interface != "0.0.0.0" && bind_interface != "::" {
        return bind_interface.to_string();
    }
    preferred_lan_ipv4().unwrap_or_else(|| "127.0.0.1".to_string())
}

fn preferred_lan_ipv4() -> Option<String> {
    if let Ok(ifaces) = NetworkInterface::show() {
        let mut fallback: Option<String> = None;
        for iface in ifaces {
            for addr in iface.addr {
                if let Addr::V4(v4) = addr {
                    let ip = v4.ip;
                    if ip.is_loopback() || ip.is_unspecified() || ip.is_link_local() {
                        continue;
                    }
                    let candidate = ip.to_string();
                    if ip.is_private() {
                        return Some(candidate);
                    }
                    if fallback.is_none() {
                        fallback = Some(candidate);
                    }
                }
            }
        }
        if let Some(ip) = fallback {
            return Some(ip);
        }
    }

    lan_ipv4_via_route_probe()
}

/// UDP `connect` does not send packets; it only asks the OS which local address
/// would be used for that destination. Probe a public default route first, then
/// LAN multicast destinations so isolated show networks without internet still
/// resolve a usable host.
fn lan_ipv4_via_route_probe() -> Option<String> {
    const DESTINATIONS: &[&str] = &["1.1.1.1:80", "224.0.0.251:5353", "239.255.255.250:1900"];
    DESTINATIONS
        .iter()
        .find_map(|dest| local_ipv4_for_udp_destination(dest))
}

fn local_ipv4_for_udp_destination(dest: &str) -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect(dest).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip)
            if !ip.is_loopback() && !ip.is_unspecified() && ip != Ipv4Addr::BROADCAST =>
        {
            Some(ip.to_string())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use showtimer_core::{EngineCommand, MockClock, RunState, ShowPlan};
    use std::time::Duration;

    #[tokio::test]
    async fn leader_and_follower_sync_and_remote_cue_update() {
        let clock = Arc::new(MockClock::new(1_700_000_000_000));
        let show = ShowPlan::sample_live_event(1_700_000_000_000);
        let seg0_id = show.segments[0].id;
        let leader_engine = Arc::new(ShowEngine::with_clock(show.clone(), clock.clone()));

        let cfg = SyncConfig {
            role: SyncRole::Leader,
            bind_interface: "127.0.0.1".into(),
            port: 0, // ephemeral port
            auth_token: Some("secret123".into()),
            leader_url: None,
            device_name: "LeaderDesk".into(),
            enable_mdns: false,
            default_ws_role: ClientRole::Viewer,
        };
        let srv = start_sync_server(leader_engine.clone(), cfg, None, None)
            .await
            .expect("bind sync server");
        let ws_url = format!("ws://{}/ws/sync", srv.bound_addr);

        let follower_engine = Arc::new(ShowEngine::with_clock(
            ShowPlan::new("Empty", 1_700_000_000_000),
            clock.clone(),
        ));
        let client = FollowerSyncClient::connect(
            ws_url,
            "ProducerPad".into(),
            ClientRole::Producer,
            Some("secret123".into()),
            follower_engine.clone(),
        );

        // Wait briefly for WS handshake
        for _ in 0..30 {
            if client.is_connected() && client.latest_snapshot().await.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(client.is_connected(), "follower should connect");
        assert_eq!(follower_engine.current_show().title, show.title);

        // Producer sends a remote note edit -> Leader show updates immediately!
        client.send_remote_cue_update(RemoteCuePatch {
            segment_id: seg0_id,
            title: None,
            speaker: None,
            notes: Some("Updated from Producer tablet!".into()),
            planned_duration_ms: None,
        });

        // Producer attempting an Operator transport command should be rejected!
        client.send_remote_command(EngineCommand::Start);

        for _ in 0..30 {
            if leader_engine.current_show().segments[0].notes == "Updated from Producer tablet!"
                && client.last_error().await.is_some()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        assert_eq!(
            leader_engine.current_show().segments[0].notes,
            "Updated from Producer tablet!"
        );
        assert_eq!(leader_engine.snapshot().run_state, RunState::Idle);
        assert!(
            client
                .last_error()
                .await
                .unwrap_or_default()
                .contains("Operator role required")
        );

        client.disconnect();
        srv.shutdown();
    }

    #[test]
    fn advertised_sync_host_keeps_explicit_bind_and_resolves_wildcard() {
        assert_eq!(advertised_sync_host("127.0.0.1"), "127.0.0.1");
        assert_eq!(advertised_sync_host("192.168.10.20"), "192.168.10.20");
        let wildcard = advertised_sync_host("0.0.0.0");
        assert!(!wildcard.is_empty());
        assert_ne!(wildcard, "0.0.0.0");
    }

    #[test]
    fn lan_route_probe_can_use_multicast_without_internet_reachability() {
        // UDP connect to a multicast group consults the local routing table and
        // does not require a default internet route or a reachable remote host.
        let probed = local_ipv4_for_udp_destination("224.0.0.251:5353")
            .or_else(|| local_ipv4_for_udp_destination("239.255.255.250:1900"))
            .or_else(lan_ipv4_via_route_probe);
        if let Some(ip) = probed {
            let parsed: std::net::Ipv4Addr = ip.parse().expect("probe should return IPv4");
            assert!(!parsed.is_loopback());
            assert!(!parsed.is_unspecified());
        }
    }
}
