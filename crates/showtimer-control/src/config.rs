use serde::{Deserialize, Serialize};
use showtimer_core::VisualState;
use uuid::Uuid;

/// Top-level Show Control configuration with strictly separated Remote Control Inputs
/// and Cue & Data Outputs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShowControlConfig {
    pub inputs: RemoteInputConfig,
    pub outputs: CueOutputConfig,
    pub global_mappings: Vec<CueMapping>,
    pub per_show_mappings: std::collections::HashMap<Uuid, Vec<CueMapping>>,
    pub presets: Vec<CuePreset>,
}

impl Default for ShowControlConfig {
    fn default() -> Self {
        Self {
            inputs: RemoteInputConfig::default(),
            outputs: CueOutputConfig::default(),
            global_mappings: Vec::new(),
            per_show_mappings: std::collections::HashMap::new(),
            presets: CuePreset::bundled_presets(),
        }
    }
}

// ============================================================================
// 1. REMOTE CONTROL INPUTS (Controls the ShowTimer engine)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct RemoteInputConfig {
    pub osc_in: OscInputConfig,
    pub companion: CompanionInputConfig,
    pub midi_in: MidiInputConfig,
    pub net_in: RawNetInputConfig,
    pub gpi_in: GpiInputConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OscInputConfig {
    pub enabled: bool,
    pub bind_interface: String,
    pub port: u16,
    pub feedback_enabled: bool,
    pub feedback_target_host: String,
    pub feedback_target_port: u16,
}

impl Default for OscInputConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            bind_interface: "0.0.0.0".to_string(),
            port: 8000,
            feedback_enabled: false,
            feedback_target_host: "127.0.0.1".to_string(),
            feedback_target_port: 9000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionInputConfig {
    pub enabled: bool,
    pub bind_interface: String,
    /// Dedicated port or shared with Sync server (mounted at /ws/companion & /api/v1/companion/*).
    pub port: u16,
    pub auth_token: Option<String>,
}

impl Default for CompanionInputConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            bind_interface: "0.0.0.0".to_string(),
            port: 8089,
            auth_token: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiInputBinding {
    pub channel: u8,
    pub note_or_cc: u8,
    pub is_cc: bool,
    pub command_name: String,
    pub argument: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiInputConfig {
    pub enabled: bool,
    pub port_name: Option<String>,
    pub accept_msc: bool,
    pub msc_device_id: u8,
    pub bindings: Vec<MidiInputBinding>,
}

impl Default for MidiInputConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            port_name: None,
            accept_msc: true,
            msc_device_id: 0x7F, // All-call
            bindings: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetTransport {
    Tcp,
    Udp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetCommandRule {
    pub match_prefix: String,
    pub command_name: String,
    pub argument: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawNetInputConfig {
    pub enabled: bool,
    pub transport: NetTransport,
    pub bind_interface: String,
    pub port: u16,
    pub rules: Vec<NetCommandRule>,
}

impl Default for RawNetInputConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            transport: NetTransport::Udp,
            bind_interface: "0.0.0.0".to_string(),
            port: 9100,
            rules: vec![
                NetCommandRule {
                    match_prefix: "START".into(),
                    command_name: "start".into(),
                    argument: None,
                },
                NetCommandRule {
                    match_prefix: "PAUSE".into(),
                    command_name: "pause".into(),
                    argument: None,
                },
                NetCommandRule {
                    match_prefix: "NEXT".into(),
                    command_name: "next".into(),
                    argument: None,
                },
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpiPinBinding {
    pub token: String,
    pub command_name: String,
    pub argument: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpiInputConfig {
    pub enabled: bool,
    pub serial_port: Option<String>,
    pub baud_rate: u32,
    pub debounce_ms: u64,
    pub bindings: Vec<GpiPinBinding>,
}

impl Default for GpiInputConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            serial_port: None,
            baud_rate: 9600,
            debounce_ms: 150,
            bindings: vec![
                GpiPinBinding {
                    token: "GPI1".into(),
                    command_name: "toggle".into(),
                    argument: None,
                },
                GpiPinBinding {
                    token: "GPI2".into(),
                    command_name: "next".into(),
                    argument: None,
                },
            ],
        }
    }
}

// ============================================================================
// 2. CUE & DATA OUTPUTS (Reacts to ShowTimer events; Master Armed gated)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CueOutputConfig {
    pub start_disarmed: bool,
    pub suppress_in_rehearsal: bool,
    pub default_cooldown_ms: u64,
    pub artnet: ArtNetOutputConfig,
    pub sacn: SacnOutputConfig,
    pub osc_targets: Vec<OscOutputTarget>,
    pub midi_out: MidiOutputConfig,
    pub net_targets: Vec<RawNetOutputTarget>,
    pub webhook_targets: Vec<HttpWebhookTarget>,
    pub relay_targets: Vec<RelayOutputTarget>,
}

impl Default for CueOutputConfig {
    fn default() -> Self {
        Self {
            start_disarmed: true,
            suppress_in_rehearsal: true,
            default_cooldown_ms: 250,
            artnet: ArtNetOutputConfig::default(),
            sacn: SacnOutputConfig::default(),
            osc_targets: vec![OscOutputTarget {
                id: "osc_default".into(),
                name: "Primary OSC Target".into(),
                host: "127.0.0.1".into(),
                port: 9001,
                bind_interface: "0.0.0.0".into(),
                enabled: false,
            }],
            midi_out: MidiOutputConfig::default(),
            net_targets: Vec::new(),
            webhook_targets: Vec::new(),
            relay_targets: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DmxMergeMode {
    Htp,
    Ltp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtNetOutputConfig {
    pub enabled: bool,
    pub bind_interface: String,
    pub port: u16,
    /// Unicast destination IP (recommended) or directed subnet broadcast (e.g. "2.255.255.255").
    pub target_ip: String,
    pub broadcast: bool,
    pub net: u8,
    pub subnet: u8,
    pub universes: Vec<u16>,
    pub refresh_hz: u8,
    pub merge_mode: DmxMergeMode,
}

impl Default for ArtNetOutputConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bind_interface: "0.0.0.0".to_string(),
            port: 6454,
            target_ip: "127.0.0.1".to_string(),
            broadcast: false,
            net: 0,
            subnet: 0,
            universes: vec![0],
            refresh_hz: 40,
            merge_mode: DmxMergeMode::Ltp,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SacnOutputConfig {
    pub enabled: bool,
    pub bind_interface: String,
    pub source_name: String,
    /// ANSI E1.31 priority: 0..=200 (default 100).
    pub priority: u8,
    pub use_multicast: bool,
    pub unicast_targets: Vec<String>,
    pub universes: Vec<u16>,
    /// When true, sets ANSI E1.31 Preview_Data option bit in Test Mode.
    pub preview_flag_in_test_mode: bool,
    pub refresh_hz: u8,
    pub merge_mode: DmxMergeMode,
}

impl Default for SacnOutputConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bind_interface: "0.0.0.0".to_string(),
            source_name: "ShowTimer".to_string(),
            priority: 100,
            use_multicast: true,
            unicast_targets: Vec::new(),
            universes: vec![1],
            preview_flag_in_test_mode: true,
            refresh_hz: 40,
            merge_mode: DmxMergeMode::Ltp,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OscOutputTarget {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub bind_interface: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiOutputConfig {
    pub enabled: bool,
    pub port_name: Option<String>,
    pub default_msc_device_id: u8,
    pub default_msc_format: u8,
}

impl Default for MidiOutputConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            port_name: None,
            default_msc_device_id: 0x7F,
            default_msc_format: 0x01, // Lighting (General)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawNetOutputTarget {
    pub id: String,
    pub name: String,
    pub transport: NetTransport,
    pub host: String,
    pub port: u16,
    pub append_newline: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpWebhookTarget {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub auth_header: Option<String>,
    pub timeout_ms: u64,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "driver", rename_all = "snake_case")]
pub enum RelayDriverKind {
    SerialKmTronic {
        port: String,
        baud_rate: u32,
    },
    SerialNumato {
        port: String,
        baud_rate: u32,
    },
    SerialCustomAscii {
        port: String,
        baud_rate: u32,
        on_template: String,
        off_template: String,
    },
    HttpShellyGen2 {
        base_url: String,
    },
    HttpGeneric {
        on_url_template: String,
        off_url_template: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayOutputTarget {
    pub id: String,
    pub name: String,
    pub driver: RelayDriverKind,
    pub enabled: bool,
}

// ============================================================================
// 3. CUE MAPPINGS & REUSABLE PRESETS
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum TriggerEventKey {
    ShowStarted,
    ShowPaused,
    ShowResumed,
    ShowReset,
    ShowEnded,
    SegmentStarted { cue_id_filter: Option<String> },
    SegmentEnded { cue_id_filter: Option<String> },
    AlertMarkReached { alert_id_filter: Option<String> },
    OvertimeEntered,
    VisualStateChanged { state: VisualState },
    StageMessageShown,
    ContinuousProgress,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DmxProtocol {
    ArtNet,
    Sacn,
    Both,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum DmxBehavior {
    Static {
        value: u8,
    },
    Pulse {
        value: u8,
        baseline: u8,
        duration_ms: u64,
    },
    Fade {
        target: u8,
        duration_ms: u64,
    },
    ContinuousProgress {
        min_value: u8,
        max_value: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum OscArgSpec {
    Int(i32),
    Float(f32),
    String(String),
    Bool(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MscCommand {
    Go,
    Stop,
    Resume,
    Reset,
    Fire,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum RelayActionMode {
    On,
    Off,
    Pulse { duration_ms: u64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OutputAction {
    Dmx {
        protocol: DmxProtocol,
        universe: u16,
        /// 1-indexed DMX address (1..=512).
        channel: u16,
        behavior: DmxBehavior,
    },
    Osc {
        target_id: String,
        address: String,
        args: Vec<OscArgSpec>,
    },
    MidiNote {
        channel: u8,
        note: u8,
        velocity: u8,
        duration_ms: u64,
    },
    MidiCc {
        channel: u8,
        controller: u8,
        value: u8,
    },
    MidiProgramChange {
        channel: u8,
        program: u8,
    },
    MidiShowControl {
        device_id: u8,
        command_format: u8,
        command: MscCommand,
        cue_number_template: Option<String>,
    },
    RawNet {
        target_id: String,
        payload_template: String,
        hex_mode: bool,
    },
    HttpWebhook {
        target_id: String,
        method: String,
        path_template: Option<String>,
        body_template: Option<String>,
    },
    Relay {
        target_id: String,
        channel: u8,
        action: RelayActionMode,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CueMapping {
    pub id: Uuid,
    pub name: String,
    pub enabled: bool,
    pub trigger: TriggerEventKey,
    pub action: OutputAction,
    pub cooldown_ms: Option<u64>,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CuePreset {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub mappings: Vec<CueMapping>,
}

impl CuePreset {
    pub fn bundled_presets() -> Vec<Self> {
        vec![
            Self {
                id: "preset_dmx_triggers".into(),
                name: "Lighting Console DMX-In Triggers (sACN + Art-Net)".into(),
                category: "Lighting".into(),
                description: "Pulses DMX Ch 1 on Segment Start, Ch 2 on 2m Warning, Ch 3 on Wrap, and holds Ch 4 at 255 during Overtime.".into(),
                mappings: vec![
                    CueMapping {
                        id: Uuid::new_v4(),
                        name: "DMX Pulse on Segment Start".into(),
                        enabled: true,
                        trigger: TriggerEventKey::SegmentStarted { cue_id_filter: None },
                        action: OutputAction::Dmx {
                            protocol: DmxProtocol::Both,
                            universe: 1,
                            channel: 1,
                            behavior: DmxBehavior::Pulse { value: 255, baseline: 0, duration_ms: 300 },
                        },
                        cooldown_ms: Some(300),
                        notes: "Triggers lighting console DMX-In macro 1".into(),
                    },
                    CueMapping {
                        id: Uuid::new_v4(),
                        name: "DMX Pulse on 2m Warning".into(),
                        enabled: true,
                        trigger: TriggerEventKey::AlertMarkReached { alert_id_filter: Some("warn_2m".into()) },
                        action: OutputAction::Dmx {
                            protocol: DmxProtocol::Both,
                            universe: 1,
                            channel: 2,
                            behavior: DmxBehavior::Pulse { value: 255, baseline: 0, duration_ms: 300 },
                        },
                        cooldown_ms: Some(500),
                        notes: "Amber warning tally trigger".into(),
                    },
                    CueMapping {
                        id: Uuid::new_v4(),
                        name: "DMX Fade Up on Overtime".into(),
                        enabled: true,
                        trigger: TriggerEventKey::OvertimeEntered,
                        action: OutputAction::Dmx {
                            protocol: DmxProtocol::Both,
                            universe: 1,
                            channel: 4,
                            behavior: DmxBehavior::Fade { target: 255, duration_ms: 500 },
                        },
                        cooldown_ms: Some(500),
                        notes: "Holds overtime strobe/tally channel at full".into(),
                    },
                ],
            },
            Self {
                id: "preset_eos_osc".into(),
                name: "ETC Eos OSC Cue Trigger".into(),
                category: "Lighting / OSC".into(),
                description: "Fires matching Eos cue number via OSC whenever a ShowTimer segment starts.".into(),
                mappings: vec![CueMapping {
                    id: Uuid::new_v4(),
                    name: "Fire Eos Cue on Segment Start".into(),
                    enabled: true,
                    trigger: TriggerEventKey::SegmentStarted { cue_id_filter: None },
                    action: OutputAction::Osc {
                        target_id: "osc_default".into(),
                        address: "/eos/cue/{{segment.cue_id}}/fire".into(),
                        args: vec![],
                    },
                    cooldown_ms: Some(250),
                    notes: "Maps ShowTimer Cue ID directly to ETC Eos Cue".into(),
                }],
            },
            Self {
                id: "preset_qlab_osc".into(),
                name: "QLab OSC Go & Panic".into(),
                category: "Audio / Video".into(),
                description: "Triggers QLab cues matching the active segment Cue ID.".into(),
                mappings: vec![CueMapping {
                    id: Uuid::new_v4(),
                    name: "QLab Start Cue".into(),
                    enabled: true,
                    trigger: TriggerEventKey::SegmentStarted { cue_id_filter: None },
                    action: OutputAction::Osc {
                        target_id: "osc_default".into(),
                        address: "/cue/{{segment.cue_id}}/start".into(),
                        args: vec![],
                    },
                    cooldown_ms: Some(250),
                    notes: "Ensure QLab workspace OSC passcode is configured if enabled".into(),
                }],
            },
        ]
    }
}
