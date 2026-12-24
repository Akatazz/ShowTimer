use serde::{Deserialize, Serialize};
use showtimer_core::{EngineCommand, ShowPlan, StageMessage, TimerSnapshot};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncRole {
    Standalone,
    Leader,
    Follower,
    HotStandby,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientRole {
    Viewer,
    Producer,
    Operator,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncConfig {
    pub role: SyncRole,
    pub bind_interface: String,
    pub port: u16,
    pub auth_token: Option<String>,
    pub leader_url: Option<String>,
    pub device_name: String,
    pub enable_mdns: bool,
    pub default_ws_role: ClientRole,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            role: SyncRole::Leader,
            bind_interface: "0.0.0.0".to_string(),
            port: 8088,
            auth_token: None,
            leader_url: None,
            device_name: "ShowTimer Console".to_string(),
            enable_mdns: true,
            default_ws_role: ClientRole::Operator,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredPeer {
    pub instance_name: String,
    pub host: String,
    pub ip: String,
    pub port: u16,
    pub role: String,
    pub show_title: String,
    pub last_seen_utc_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncStatus {
    pub role: SyncRole,
    pub listening: bool,
    pub listening_url: Option<String>,
    pub stage_display_url: Option<String>,
    pub connected_clients: usize,
    pub leader_connected: bool,
    pub clock_offset_ms: i64,
    pub rtt_ms: i64,
    pub discovered_peers: Vec<DiscoveredPeer>,
    pub last_error: Option<String>,
}

impl Default for SyncStatus {
    fn default() -> Self {
        Self {
            role: SyncRole::Standalone,
            listening: false,
            listening_url: None,
            stage_display_url: None,
            connected_clients: 0,
            leader_connected: false,
            clock_offset_ms: 0,
            rtt_ms: 0,
            discovered_peers: Vec::new(),
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteCuePatch {
    pub segment_id: Uuid,
    pub title: Option<String>,
    pub speaker: Option<String>,
    pub notes: Option<String>,
    pub planned_duration_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum SyncWireMessage {
    Hello {
        client_id: String,
        device_name: String,
        requested_role: ClientRole,
        auth_token: Option<String>,
    },
    Welcome {
        server_id: String,
        assigned_role: ClientRole,
        server_utc_ms: i64,
        show: ShowPlan,
        snapshot: TimerSnapshot,
    },
    ClockPing {
        seq: u64,
        client_send_ms: i64,
    },
    ClockPong {
        seq: u64,
        client_send_ms: i64,
        server_recv_ms: i64,
        server_send_ms: i64,
    },
    SnapshotBroadcast {
        snapshot: TimerSnapshot,
        server_utc_ms: i64,
    },
    ShowPlanUpdated {
        show: ShowPlan,
    },
    RemoteCommand {
        command: EngineCommand,
    },
    RemoteCueUpdate {
        patch: RemoteCuePatch,
    },
    StageMessageCommand {
        message: Option<StageMessage>,
    },
    Error {
        code: String,
        message: String,
    },
}
