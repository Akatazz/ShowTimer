use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use showtimer_core::{ShowEngine, ShowEvent};
use tokio::sync::{Mutex, RwLock, mpsc, watch};
use tracing::{info, warn};
use uuid::Uuid;

use crate::adapters::InboundControlAction;
use crate::adapters::companion::{companion_router, spawn_companion_server};
use crate::adapters::gpio_relay::{spawn_serial_gpi_input, trigger_relay_output};
use crate::adapters::http_webhook::send_http_webhook;
use crate::adapters::midi::{ActiveMidiInput, ActiveMidiOutput, encode_msc_sysex};
use crate::adapters::osc::{send_osc_feedback, send_osc_message, spawn_osc_input_server};
use crate::adapters::tcp_udp::{send_raw_net_output, spawn_raw_net_input};
use crate::config::{
    CueMapping, DmxBehavior, DmxProtocol, OutputAction, ShowControlConfig, TriggerEventKey,
};
use crate::diagnostics::{
    NetworkDiagnosticReport, analyze_configuration_conflicts, list_network_interfaces,
};
use crate::dmx::{
    ArtNetTransmitter, DmxCompositor, SacnTransmitter, monitor_sacn_universe, scan_artnet_nodes,
};
use crate::safety::{
    AdapterHealth, AdapterStatus, AuditDirection, AuditEntry, AuditSeverity, ControlStatusSnapshot,
    OutboundGateDecision, SafetyController,
};
use crate::template::TemplateContext;

/// Orchestrates all Remote Control Inputs, Cue & Data Outputs, DMX 40Hz compositor,
/// safety interlocks, two-way telemetry, and network diagnostics.
pub struct ControlManager {
    engine: Arc<ShowEngine>,
    config: Arc<RwLock<ShowControlConfig>>,
    safety: Arc<SafetyController>,
    compositor: Arc<DmxCompositor>,
    http_client: reqwest::Client,
    adapters_status: Arc<RwLock<HashMap<String, AdapterStatus>>>,
    midi_in_holder: Mutex<Option<ActiveMidiInput>>,
    midi_out_holder: Arc<Mutex<Option<ActiveMidiOutput>>>,
    shutdown_tx: RwLock<Option<watch::Sender<bool>>>,
    action_tx: mpsc::UnboundedSender<(String, InboundControlAction)>,
}

impl ControlManager {
    pub fn new(engine: Arc<ShowEngine>, initial_config: ShowControlConfig) -> Arc<Self> {
        let safety = Arc::new(SafetyController::new(
            initial_config.outputs.start_disarmed,
            initial_config.outputs.suppress_in_rehearsal,
        ));
        let compositor = Arc::new(DmxCompositor::new());
        let (action_tx, action_rx) = mpsc::unbounded_channel();

        let mgr = Arc::new(Self {
            engine: engine.clone(),
            config: Arc::new(RwLock::new(initial_config)),
            safety,
            compositor,
            http_client: reqwest::Client::new(),
            adapters_status: Arc::new(RwLock::new(HashMap::new())),
            midi_in_holder: Mutex::new(None),
            midi_out_holder: Arc::new(Mutex::new(None)),
            shutdown_tx: RwLock::new(None),
            action_tx,
        });

        // Spawn Inbound Control Router
        let mgr_in = mgr.clone();
        tokio::spawn(async move {
            mgr_in.run_inbound_router(action_rx).await;
        });

        // Spawn ShowEvent -> Cue Mapping Dispatcher
        let mgr_ev = mgr.clone();
        let mut ev_rx = engine.subscribe();
        tokio::spawn(async move {
            loop {
                match ev_rx.recv().await {
                    Ok(ev) => mgr_ev.handle_show_event(ev).await,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });

        mgr
    }

    pub fn safety(&self) -> &Arc<SafetyController> {
        &self.safety
    }

    pub fn compositor(&self) -> &Arc<DmxCompositor> {
        &self.compositor
    }

    pub async fn config(&self) -> ShowControlConfig {
        self.config.read().await.clone()
    }

    /// Returns a mountable Axum router for Bitfocus Companion (`/ws/companion`, `/api/v1/companion/*`)
    /// so it can share the primary HTTP/Sync port or run standalone.
    pub async fn companion_router(&self) -> axum::Router {
        let token = self.config.read().await.inputs.companion.auth_token.clone();
        companion_router(
            self.engine.clone(),
            self.safety.clone(),
            token,
            self.action_tx.clone(),
        )
    }

    /// Starts or restarts all configured input listeners, DMX transmitters, and MIDI ports.
    pub async fn apply_config(
        self: &Arc<Self>,
        new_config: ShowControlConfig,
    ) -> ControlStatusSnapshot {
        self.stop_runtime_tasks().await;
        self.safety
            .set_suppress_in_rehearsal(new_config.outputs.suppress_in_rehearsal);
        *self.config.write().await = new_config.clone();

        let (sd_tx, sd_rx) = watch::channel(false);
        *self.shutdown_tx.write().await = Some(sd_tx);
        self.adapters_status.write().await.clear();

        // --- 1. REMOTE CONTROL INPUTS ---
        // OSC Input
        if new_config.inputs.osc_in.enabled {
            match spawn_osc_input_server(
                new_config.inputs.osc_in.clone(),
                self.action_tx.clone(),
                self.safety.clone(),
                sd_rx.clone(),
            )
            .await
            {
                Ok(addr) => {
                    self.set_adapter_status(AdapterStatus {
                        id: "in_osc".into(),
                        name: "OSC Input".into(),
                        direction: AuditDirection::Inbound,
                        protocol: "osc".into(),
                        health: AdapterHealth::Listening,
                        endpoint: Some(format!("udp://{addr}")),
                        packets_in: 0,
                        packets_out: 0,
                        last_activity_utc_ms: None,
                        last_message: None,
                        last_error: None,
                    })
                    .await;
                }
                Err(e) => {
                    self.set_adapter_error(
                        "in_osc",
                        "OSC Input",
                        AuditDirection::Inbound,
                        "osc",
                        e,
                    )
                    .await;
                }
            }
        }

        // Bitfocus Companion Standalone Listener
        if new_config.inputs.companion.enabled {
            let router = companion_router(
                self.engine.clone(),
                self.safety.clone(),
                new_config.inputs.companion.auth_token.clone(),
                self.action_tx.clone(),
            );
            match spawn_companion_server(
                &new_config.inputs.companion.bind_interface,
                new_config.inputs.companion.port,
                router,
                sd_rx.clone(),
            )
            .await
            {
                Ok(addr) => {
                    self.set_adapter_status(AdapterStatus {
                        id: "in_companion".into(),
                        name: "Bitfocus Companion".into(),
                        direction: AuditDirection::Inbound,
                        protocol: "companion".into(),
                        health: AdapterHealth::Listening,
                        endpoint: Some(format!("ws://{addr}/ws/companion")),
                        packets_in: 0,
                        packets_out: 0,
                        last_activity_utc_ms: None,
                        last_message: None,
                        last_error: None,
                    })
                    .await;
                }
                Err(e) => {
                    self.set_adapter_error(
                        "in_companion",
                        "Bitfocus Companion",
                        AuditDirection::Inbound,
                        "companion",
                        e,
                    )
                    .await;
                }
            }
        }

        // MIDI Input
        if new_config.inputs.midi_in.enabled {
            match ActiveMidiInput::open(&new_config.inputs.midi_in, self.action_tx.clone()) {
                Ok(active) => {
                    let pname = active.port_name.clone();
                    *self.midi_in_holder.lock().await = Some(active);
                    self.set_adapter_status(AdapterStatus {
                        id: "in_midi".into(),
                        name: "MIDI / MSC Input".into(),
                        direction: AuditDirection::Inbound,
                        protocol: "midi".into(),
                        health: AdapterHealth::Connected,
                        endpoint: Some(pname),
                        packets_in: 0,
                        packets_out: 0,
                        last_activity_utc_ms: None,
                        last_message: None,
                        last_error: None,
                    })
                    .await;
                }
                Err(e) => {
                    self.set_adapter_error(
                        "in_midi",
                        "MIDI / MSC Input",
                        AuditDirection::Inbound,
                        "midi",
                        e,
                    )
                    .await;
                }
            }
        }

        // Raw TCP/UDP Input
        if new_config.inputs.net_in.enabled {
            match spawn_raw_net_input(
                new_config.inputs.net_in.clone(),
                self.action_tx.clone(),
                sd_rx.clone(),
            )
            .await
            {
                Ok(addr) => {
                    self.set_adapter_status(AdapterStatus {
                        id: "in_net".into(),
                        name: "TCP/UDP Input".into(),
                        direction: AuditDirection::Inbound,
                        protocol: format!("{:?}", new_config.inputs.net_in.transport)
                            .to_lowercase(),
                        health: AdapterHealth::Listening,
                        endpoint: Some(addr.to_string()),
                        packets_in: 0,
                        packets_out: 0,
                        last_activity_utc_ms: None,
                        last_message: None,
                        last_error: None,
                    })
                    .await;
                }
                Err(e) => {
                    self.set_adapter_error(
                        "in_net",
                        "TCP/UDP Input",
                        AuditDirection::Inbound,
                        "net",
                        e,
                    )
                    .await;
                }
            }
        }

        // Serial GPI Input
        if new_config.inputs.gpi_in.enabled {
            match spawn_serial_gpi_input(
                new_config.inputs.gpi_in.clone(),
                self.action_tx.clone(),
                sd_rx.clone(),
            ) {
                Ok(port_name) => {
                    self.set_adapter_status(AdapterStatus {
                        id: "in_gpi".into(),
                        name: "GPI Serial Input".into(),
                        direction: AuditDirection::Inbound,
                        protocol: "gpi".into(),
                        health: AdapterHealth::Connected,
                        endpoint: Some(port_name),
                        packets_in: 0,
                        packets_out: 0,
                        last_activity_utc_ms: None,
                        last_message: None,
                        last_error: None,
                    })
                    .await;
                }
                Err(e) => {
                    self.set_adapter_error(
                        "in_gpi",
                        "GPI Serial Input",
                        AuditDirection::Inbound,
                        "gpi",
                        e,
                    )
                    .await;
                }
            }
        }

        // --- 2. CUE & DATA OUTPUTS ---
        // MIDI Output
        if new_config.outputs.midi_out.enabled {
            match ActiveMidiOutput::open(new_config.outputs.midi_out.port_name.as_deref()) {
                Ok(active) => {
                    let pname = active.port_name.clone();
                    *self.midi_out_holder.lock().await = Some(active);
                    self.set_adapter_status(AdapterStatus {
                        id: "out_midi".into(),
                        name: "MIDI / MSC Output".into(),
                        direction: AuditDirection::Outbound,
                        protocol: "midi".into(),
                        health: AdapterHealth::Connected,
                        endpoint: Some(pname),
                        packets_in: 0,
                        packets_out: 0,
                        last_activity_utc_ms: None,
                        last_message: None,
                        last_error: None,
                    })
                    .await;
                }
                Err(e) => {
                    self.set_adapter_error(
                        "out_midi",
                        "MIDI / MSC Output",
                        AuditDirection::Outbound,
                        "midi",
                        e,
                    )
                    .await;
                }
            }
        }

        // Art-Net 4 & sACN (E1.31) Lighting Output 40Hz Loop
        if new_config.outputs.artnet.enabled || new_config.outputs.sacn.enabled {
            self.spawn_dmx_loop(new_config.clone(), sd_rx.clone()).await;
        }

        self.status_snapshot().await
    }

    async fn spawn_dmx_loop(
        self: &Arc<Self>,
        cfg: ShowControlConfig,
        mut shutdown_rx: watch::Receiver<bool>,
    ) {
        let mut artnet_tx = if cfg.outputs.artnet.enabled {
            match ArtNetTransmitter::bind(&cfg.outputs.artnet) {
                Ok(tx) => {
                    self.set_adapter_status(AdapterStatus {
                        id: "out_artnet".into(),
                        name: "Art-Net 4 Lighting Output".into(),
                        direction: AuditDirection::Outbound,
                        protocol: "artnet".into(),
                        health: AdapterHealth::Connected,
                        endpoint: Some(format!(
                            "{}:{} (NIC {})",
                            cfg.outputs.artnet.target_ip,
                            cfg.outputs.artnet.port,
                            cfg.outputs.artnet.bind_interface
                        )),
                        packets_in: 0,
                        packets_out: 0,
                        last_activity_utc_ms: None,
                        last_message: None,
                        last_error: None,
                    })
                    .await;
                    Some(tx)
                }
                Err(e) => {
                    self.set_adapter_error(
                        "out_artnet",
                        "Art-Net 4 Lighting Output",
                        AuditDirection::Outbound,
                        "artnet",
                        e,
                    )
                    .await;
                    None
                }
            }
        } else {
            None
        };

        let mut sacn_tx = if cfg.outputs.sacn.enabled {
            match SacnTransmitter::bind(&cfg.outputs.sacn) {
                Ok(tx) => {
                    self.set_adapter_status(AdapterStatus {
                        id: "out_sacn".into(),
                        name: "sACN (E1.31) Lighting Output".into(),
                        direction: AuditDirection::Outbound,
                        protocol: "sacn".into(),
                        health: AdapterHealth::Connected,
                        endpoint: Some(format!(
                            "Priority {} · {} (NIC {})",
                            cfg.outputs.sacn.priority,
                            if cfg.outputs.sacn.use_multicast {
                                "Multicast"
                            } else {
                                "Unicast"
                            },
                            cfg.outputs.sacn.bind_interface
                        )),
                        packets_in: 0,
                        packets_out: 0,
                        last_activity_utc_ms: None,
                        last_message: None,
                        last_error: None,
                    })
                    .await;
                    Some(tx)
                }
                Err(e) => {
                    self.set_adapter_error(
                        "out_sacn",
                        "sACN (E1.31) Lighting Output",
                        AuditDirection::Outbound,
                        "sacn",
                        e,
                    )
                    .await;
                    None
                }
            }
        } else {
            None
        };

        let hz = cfg
            .outputs
            .artnet
            .refresh_hz
            .max(cfg.outputs.sacn.refresh_hz)
            .clamp(1, 44);
        let period = Duration::from_millis((1000 / hz as u64).max(22));
        let mgr = self.clone();

        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(period);
            let mut was_transmitting_sacn = false;

            loop {
                tokio::select! {
                    _ = ticker.tick() => {
                        let armed = mgr.safety.is_outputs_armed();
                        let test_mode = mgr.safety.is_test_mode();
                        let snap = mgr.engine.snapshot();
                        let suppressed = snap.rehearsal_mode && mgr.safety.suppress_in_rehearsal() && !test_mode;
                        let should_send_artnet = (armed && !suppressed) || test_mode;
                        let should_send_sacn = (armed && !suppressed) || (test_mode && cfg.outputs.sacn.preview_flag_in_test_mode);

                        let now_ms = mgr.engine.clock().wall_utc_ms();

                        if let Some(ref mut tx) = artnet_tx
                            && should_send_artnet {
                                let mut univs: BTreeSet<u16> = cfg.outputs.artnet.universes.iter().copied().collect();
                                univs.extend(mgr.compositor.active_universes(DmxProtocol::ArtNet));
                                for u in univs {
                                    let frame = mgr.compositor.render_universe(
                                        DmxProtocol::ArtNet,
                                        u,
                                        cfg.outputs.artnet.merge_mode,
                                        now_ms,
                                    );
                                    if tx.send_dmx(cfg.outputs.artnet.net, cfg.outputs.artnet.subnet, u, &frame).is_ok() {
                                        mgr.bump_adapter_out("out_artnet", now_ms, None).await;
                                    }
                                }
                            }

                        if let Some(ref mut tx) = sacn_tx {
                            let mut univs: BTreeSet<u16> = cfg.outputs.sacn.universes.iter().copied().collect();
                            univs.extend(mgr.compositor.active_universes(DmxProtocol::Sacn));
                            if should_send_sacn {
                                let preview_bit = test_mode && cfg.outputs.sacn.preview_flag_in_test_mode;
                                for &u in &univs {
                                    let frame = mgr.compositor.render_universe(
                                        DmxProtocol::Sacn,
                                        u,
                                        cfg.outputs.sacn.merge_mode,
                                        now_ms,
                                    );
                                    if tx.send_dmx(u, &frame, preview_bit).is_ok() {
                                        mgr.bump_adapter_out("out_sacn", now_ms, None).await;
                                    }
                                }
                                was_transmitting_sacn = true;
                            } else if was_transmitting_sacn {
                                // Clean ANSI E1.31 stream termination burst when disarmed!
                                for &u in &univs {
                                    let _ = tx.terminate_universe(u);
                                }
                                was_transmitting_sacn = false;
                            }
                        }
                    }
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            if let Some(ref mut tx) = sacn_tx
                                && was_transmitting_sacn {
                                    for &u in &cfg.outputs.sacn.universes {
                                        let _ = tx.terminate_universe(u);
                                    }
                                }
                            break;
                        }
                    }
                }
            }
        });
    }

    pub async fn stop_runtime_tasks(&self) {
        if let Some(tx) = self.shutdown_tx.write().await.take() {
            let _ = tx.send(true);
        }
        *self.midi_in_holder.lock().await = None;
        *self.midi_out_holder.lock().await = None;
    }

    pub async fn set_outputs_armed(&self, armed: bool) {
        self.safety.set_outputs_armed(armed);
        let now = self.engine.clock().wall_utc_ms();
        self.safety.log(
            now,
            AuditDirection::System,
            "safety",
            if armed {
                AuditSeverity::Warn
            } else {
                AuditSeverity::Info
            },
            if armed {
                "Master Outputs ARMED — external cues active"
            } else {
                "Master Outputs DISARMED — external cues muted"
            },
            None,
        );
    }

    pub async fn set_test_mode(&self, enabled: bool) {
        self.safety.set_test_mode(enabled);
        let now = self.engine.clock().wall_utc_ms();
        self.safety.log(
            now,
            AuditDirection::System,
            "safety",
            AuditSeverity::Info,
            if enabled {
                "Test Mode ENABLED (sACN Preview_Data active; non-preview cues logged)"
            } else {
                "Test Mode DISABLED"
            },
            None,
        );
    }

    /// Manual Override / Panic: disarms outputs, releases all DMX compositor cues,
    /// and zeroes priority cleanly.
    pub async fn emergency_release_all(&self) {
        self.safety.set_outputs_armed(false);
        self.compositor.release_all();
        let now = self.engine.clock().wall_utc_ms();
        self.safety.log(
            now,
            AuditDirection::System,
            "safety",
            AuditSeverity::Warn,
            "EMERGENCY RELEASE / PANIC triggered: Outputs Disarmed & DMX Released",
            None,
        );
    }

    /// Explicitly single-shot tests a specific Cue Mapping (Manual Override / Test Trigger).
    pub async fn test_fire_mapping(&self, mapping_id: Uuid) -> Result<String, String> {
        let cfg = self.config.read().await.clone();
        let show_id = self.engine.current_show().id;
        let mapping = cfg
            .global_mappings
            .iter()
            .chain(
                cfg.per_show_mappings
                    .get(&show_id)
                    .into_iter()
                    .flat_map(|v| v.iter()),
            )
            .find(|m| m.id == mapping_id)
            .cloned()
            .ok_or_else(|| format!("Cue mapping {mapping_id} not found"))?;

        let snap = self.engine.snapshot();
        let ctx = TemplateContext::from_snapshot(&snap, Some("Manual Test"));
        self.execute_output_action(&mapping, &ctx, true).await
    }

    pub async fn status_snapshot(&self) -> ControlStatusSnapshot {
        let adapters: Vec<AdapterStatus> = self
            .adapters_status
            .read()
            .await
            .values()
            .cloned()
            .collect();
        let mut univs = BTreeSet::new();
        univs.extend(self.compositor.active_universes(DmxProtocol::ArtNet));
        univs.extend(self.compositor.active_universes(DmxProtocol::Sacn));
        ControlStatusSnapshot {
            outputs_armed: self.safety.is_outputs_armed(),
            test_mode: self.safety.is_test_mode(),
            suppress_in_rehearsal: self.safety.suppress_in_rehearsal(),
            adapters,
            active_dmx_universes: univs.into_iter().collect(),
        }
    }

    pub fn recent_audit(&self, limit: usize) -> Vec<AuditEntry> {
        self.safety.recent_audit(limit)
    }

    pub async fn run_diagnostics(
        &self,
        sync_port: u16,
        scan_lighting_network: bool,
    ) -> NetworkDiagnosticReport {
        let cfg = self.config.read().await.clone();
        let interfaces = list_network_interfaces();
        let issues = analyze_configuration_conflicts(&cfg, sync_port, &interfaces);

        let (artnet_nodes, sacn_sources) = if scan_lighting_network {
            let art_iface = cfg.outputs.artnet.bind_interface.clone();
            let art_port = cfg.outputs.artnet.port;
            let sacn_iface = cfg.outputs.sacn.bind_interface.clone();
            let sacn_univ = cfg.outputs.sacn.universes.first().copied().unwrap_or(1);

            let art = tokio::task::spawn_blocking(move || {
                scan_artnet_nodes(&art_iface, "255.255.255.255", art_port, 600).unwrap_or_default()
            })
            .await
            .unwrap_or_default();

            let sacn = tokio::task::spawn_blocking(move || {
                monitor_sacn_universe(&sacn_iface, sacn_univ, 600).unwrap_or_default()
            })
            .await
            .unwrap_or_default();

            (art, sacn)
        } else {
            (Vec::new(), Vec::new())
        };

        NetworkDiagnosticReport {
            interfaces,
            issues,
            artnet_nodes,
            sacn_sources,
        }
    }

    async fn run_inbound_router(
        self: Arc<Self>,
        mut rx: mpsc::UnboundedReceiver<(String, InboundControlAction)>,
    ) {
        while let Some((source, action)) = rx.recv().await {
            let now = self.engine.clock().wall_utc_ms();
            let proto = source.split(':').next().unwrap_or("remote").to_string();
            let adapter_id = format!("in_{proto}");
            self.bump_adapter_in(&adapter_id, now, source.clone()).await;

            match action {
                InboundControlAction::Engine(cmd) => {
                    let summary = format!("Inbound [{source}] -> {cmd:?}");
                    match self.engine.execute(cmd) {
                        Ok(_) => {
                            self.safety.log(
                                now,
                                AuditDirection::Inbound,
                                proto,
                                AuditSeverity::Info,
                                summary,
                                None,
                            );
                        }
                        Err(e) => {
                            self.safety.log(
                                now,
                                AuditDirection::Inbound,
                                proto,
                                AuditSeverity::Error,
                                format!("Command failed from {source}: {e}"),
                                None,
                            );
                        }
                    }
                }
                InboundControlAction::SetOutputsArmed(a) => self.set_outputs_armed(a).await,
                InboundControlAction::SetTestMode(t) => self.set_test_mode(t).await,
                InboundControlAction::EmergencyReleaseAll => self.emergency_release_all().await,
            }
        }
    }

    async fn handle_show_event(&self, ev: ShowEvent) {
        if let ShowEvent::ContinuousTick { ref snapshot } = ev {
            self.compositor
                .update_continuous_progress(snapshot.progress_ratio);
            let cfg = self.config.read().await.clone();
            if cfg.inputs.osc_in.feedback_enabled {
                let _ =
                    send_osc_feedback(&cfg.inputs.osc_in, snapshot, self.safety.is_outputs_armed())
                        .await;
            }
            return;
        }

        let snap = self.engine.snapshot();
        let cfg = self.config.read().await.clone();
        let alert_label = match &ev {
            ShowEvent::AlertMarkReached { alert, .. } => Some(alert.label.as_str()),
            _ => None,
        };
        let ctx = TemplateContext::from_snapshot(&snap, alert_label);
        let now = self.engine.clock().wall_utc_ms();

        let mappings: Vec<CueMapping> = cfg
            .global_mappings
            .iter()
            .chain(
                cfg.per_show_mappings
                    .get(&snap.show_id)
                    .into_iter()
                    .flat_map(|v| v.iter()),
            )
            .filter(|m| m.enabled && event_matches_trigger(&ev, &m.trigger))
            .cloned()
            .collect();

        for m in mappings {
            let cooldown = m.cooldown_ms.unwrap_or(cfg.outputs.default_cooldown_ms);
            match self
                .safety
                .check_outbound_gate(m.id, snap.rehearsal_mode, false, cooldown, now)
            {
                OutboundGateDecision::AllowLive => {
                    let _ = self.execute_output_action(&m, &ctx, false).await;
                }
                OutboundGateDecision::AllowTestMode => {
                    // DMX actions run live in compositor (sACN gets Preview_Data bit);
                    // other protocols log safe dry-run in Test Mode unless single-shot tested.
                    if matches!(m.action, OutputAction::Dmx { .. }) {
                        let _ = self.execute_output_action(&m, &ctx, false).await;
                    } else {
                        self.safety.log(
                            now,
                            AuditDirection::Outbound,
                            "test_mode",
                            AuditSeverity::Info,
                            format!("[TEST DRY-RUN] Would fire '{}'", m.name),
                            Some(format!("{:?}", m.action)),
                        );
                    }
                }
                OutboundGateDecision::Blocked(reason) => {
                    self.safety.log(
                        now,
                        AuditDirection::Outbound,
                        "safety",
                        AuditSeverity::Blocked,
                        format!("Blocked '{}' ({reason:?})", m.name),
                        None,
                    );
                }
            }
        }
    }

    async fn execute_output_action(
        &self,
        mapping: &CueMapping,
        ctx: &TemplateContext,
        manual_override: bool,
    ) -> Result<String, String> {
        let cfg = self.config.read().await.clone();
        let now = self.engine.clock().wall_utc_ms();
        let tag = if manual_override { "[MANUAL] " } else { "" };

        let result: Result<(String, String), (String, String)> = match &mapping.action {
            OutputAction::Dmx {
                protocol,
                universe,
                channel,
                behavior,
            } => {
                self.compositor.apply_action(
                    &mapping.id.to_string(),
                    *protocol,
                    *universe,
                    *channel,
                    behavior.clone(),
                    now,
                );
                Ok((
                    "dmx".into(),
                    format!("{tag}DMX {protocol:?} U{universe} Ch{channel} <- {behavior:?}"),
                ))
            }
            OutputAction::Osc {
                target_id,
                address,
                args,
            } => {
                if let Some(target) = cfg.outputs.osc_targets.iter().find(|t| t.id == *target_id) {
                    send_osc_message(target, address, args, ctx, &self.safety, now)
                        .await
                        .map(|s| ("osc".into(), format!("{tag}{s}")))
                        .map_err(|e| ("osc".into(), e))
                } else {
                    Err(("osc".into(), format!("OSC target '{target_id}' not found")))
                }
            }
            OutputAction::MidiNote {
                channel,
                note,
                velocity,
                duration_ms,
            } => {
                let mut guard = self.midi_out_holder.lock().await;
                if let Some(ref mut midi) = *guard {
                    let r = midi.send_note_on(*channel, *note, *velocity);
                    drop(guard);
                    if let Err(e) = r {
                        Err(("midi".into(), e))
                    } else {
                        let holder = self.midi_out_holder.clone();
                        let ch = *channel;
                        let n = *note;
                        let dur = (*duration_ms).clamp(20, 10_000);
                        tokio::spawn(async move {
                            tokio::time::sleep(Duration::from_millis(dur)).await;
                            if let Some(ref mut m) = *holder.lock().await {
                                let _ = m.send_note_off(ch, n);
                            }
                        });
                        Ok((
                            "midi".into(),
                            format!("{tag}MIDI Note ch{channel} #{note} vel{velocity}"),
                        ))
                    }
                } else {
                    Err(("midi".into(), "MIDI Output port not connected".into()))
                }
            }
            OutputAction::MidiCc {
                channel,
                controller,
                value,
            } => {
                let mut guard = self.midi_out_holder.lock().await;
                if let Some(ref mut midi) = *guard {
                    midi.send_cc(*channel, *controller, *value)
                        .map(|_| {
                            (
                                "midi".into(),
                                format!("{tag}MIDI CC ch{channel} cc{controller}={value}"),
                            )
                        })
                        .map_err(|e| ("midi".into(), e))
                } else {
                    Err(("midi".into(), "MIDI Output port not connected".into()))
                }
            }
            OutputAction::MidiProgramChange { channel, program } => {
                let mut guard = self.midi_out_holder.lock().await;
                if let Some(ref mut midi) = *guard {
                    midi.send_program_change(*channel, *program)
                        .map(|_| {
                            (
                                "midi".into(),
                                format!("{tag}MIDI PC ch{channel} prog{program}"),
                            )
                        })
                        .map_err(|e| ("midi".into(), e))
                } else {
                    Err(("midi".into(), "MIDI Output port not connected".into()))
                }
            }
            OutputAction::MidiShowControl {
                device_id,
                command_format,
                command,
                cue_number_template,
            } => {
                let cue_num = cue_number_template.as_ref().map(|t| ctx.render(t));
                let sysex =
                    encode_msc_sysex(*device_id, *command_format, *command, cue_num.as_deref());
                let mut guard = self.midi_out_holder.lock().await;
                if let Some(ref mut midi) = *guard {
                    midi.send_raw(&sysex)
                        .map(|_| {
                            (
                                "midi".into(),
                                format!("{tag}MSC {command:?} cue={cue_num:?}"),
                            )
                        })
                        .map_err(|e| ("midi".into(), e))
                } else {
                    Err(("midi".into(), "MIDI Output port not connected".into()))
                }
            }
            OutputAction::RawNet {
                target_id,
                payload_template,
                hex_mode,
            } => {
                if let Some(target) = cfg.outputs.net_targets.iter().find(|t| t.id == *target_id) {
                    send_raw_net_output(target, payload_template, *hex_mode, ctx)
                        .await
                        .map(|s| ("net".into(), format!("{tag}{s}")))
                        .map_err(|e| ("net".into(), e))
                } else {
                    Err(("net".into(), format!("Net target '{target_id}' not found")))
                }
            }
            OutputAction::HttpWebhook {
                target_id,
                method,
                path_template,
                body_template,
            } => {
                if let Some(target) = cfg
                    .outputs
                    .webhook_targets
                    .iter()
                    .find(|t| t.id == *target_id)
                {
                    send_http_webhook(
                        &self.http_client,
                        target,
                        method,
                        path_template.as_deref(),
                        body_template.as_deref(),
                        ctx,
                    )
                    .await
                    .map(|s| ("http".into(), format!("{tag}{s}")))
                    .map_err(|e| ("http".into(), e))
                } else {
                    Err((
                        "http".into(),
                        format!("Webhook target '{target_id}' not found"),
                    ))
                }
            }
            OutputAction::Relay {
                target_id,
                channel,
                action,
            } => {
                if let Some(target) = cfg
                    .outputs
                    .relay_targets
                    .iter()
                    .find(|t| t.id == *target_id)
                {
                    trigger_relay_output(&self.http_client, target, *channel, action)
                        .await
                        .map(|s| ("relay".into(), format!("{tag}{s}")))
                        .map_err(|e| ("relay".into(), e))
                } else {
                    Err((
                        "relay".into(),
                        format!("Relay target '{target_id}' not found"),
                    ))
                }
            }
        };

        match result {
            Ok((proto, summary)) => {
                info!("Dispatched cue '{}': {summary}", mapping.name);
                self.safety.log(
                    now,
                    AuditDirection::Outbound,
                    proto,
                    AuditSeverity::Info,
                    summary.clone(),
                    Some(mapping.name.clone()),
                );
                Ok(summary)
            }
            Err((proto, err)) => {
                warn!("Cue '{}' failed: {err}", mapping.name);
                self.safety.log(
                    now,
                    AuditDirection::Outbound,
                    proto,
                    AuditSeverity::Error,
                    format!("{} failed: {err}", mapping.name),
                    None,
                );
                Err(err)
            }
        }
    }

    async fn set_adapter_status(&self, status: AdapterStatus) {
        self.adapters_status
            .write()
            .await
            .insert(status.id.clone(), status);
    }

    async fn set_adapter_error(
        &self,
        id: &str,
        name: &str,
        direction: AuditDirection,
        protocol: &str,
        err: String,
    ) {
        let now = self.engine.clock().wall_utc_ms();
        self.safety.log(
            now,
            direction,
            protocol,
            AuditSeverity::Error,
            format!("{name} error: {err}"),
            None,
        );
        self.set_adapter_status(AdapterStatus {
            id: id.into(),
            name: name.into(),
            direction,
            protocol: protocol.into(),
            health: AdapterHealth::Error,
            endpoint: None,
            packets_in: 0,
            packets_out: 0,
            last_activity_utc_ms: Some(now),
            last_message: None,
            last_error: Some(err),
        })
        .await;
    }

    async fn bump_adapter_in(&self, id: &str, now_ms: i64, msg: String) {
        if let Some(st) = self.adapters_status.write().await.get_mut(id) {
            st.packets_in += 1;
            st.last_activity_utc_ms = Some(now_ms);
            st.last_message = Some(msg);
        }
    }

    async fn bump_adapter_out(&self, id: &str, now_ms: i64, msg: Option<String>) {
        if let Some(st) = self.adapters_status.write().await.get_mut(id) {
            st.packets_out += 1;
            st.last_activity_utc_ms = Some(now_ms);
            if msg.is_some() {
                st.last_message = msg;
            }
        }
    }
}

pub fn event_matches_trigger(ev: &ShowEvent, trigger: &TriggerEventKey) -> bool {
    match (ev, trigger) {
        (ShowEvent::ShowStarted { .. }, TriggerEventKey::ShowStarted) => true,
        (ShowEvent::ShowPaused { .. }, TriggerEventKey::ShowPaused) => true,
        (ShowEvent::ShowResumed { .. }, TriggerEventKey::ShowResumed) => true,
        (ShowEvent::ShowReset { .. }, TriggerEventKey::ShowReset) => true,
        (ShowEvent::ShowEnded { .. }, TriggerEventKey::ShowEnded) => true,
        (ShowEvent::OvertimeEntered { .. }, TriggerEventKey::OvertimeEntered) => true,
        (
            ShowEvent::StageMessageChanged {
                message: Some(_), ..
            },
            TriggerEventKey::StageMessageShown,
        ) => true,
        (
            ShowEvent::SegmentStarted { cue_id, .. },
            TriggerEventKey::SegmentStarted { cue_id_filter },
        ) => cue_id_filter
            .as_deref()
            .map(|f| f.eq_ignore_ascii_case(cue_id))
            .unwrap_or(true),
        (
            ShowEvent::SegmentEnded { cue_id, .. },
            TriggerEventKey::SegmentEnded { cue_id_filter },
        ) => cue_id_filter
            .as_deref()
            .map(|f| f.eq_ignore_ascii_case(cue_id))
            .unwrap_or(true),
        (
            ShowEvent::AlertMarkReached { alert, .. },
            TriggerEventKey::AlertMarkReached { alert_id_filter },
        ) => alert_id_filter
            .as_deref()
            .map(|f| f.eq_ignore_ascii_case(&alert.id) || f.eq_ignore_ascii_case(&alert.label))
            .unwrap_or(true),
        (
            ShowEvent::VisualStateChanged { current, .. },
            TriggerEventKey::VisualStateChanged { state },
        ) => current == state,
        _ => false,
    }
}

/// Ensures ContinuousProgress DMX mappings are registered immediately when config loads.
pub fn seed_continuous_dmx_mappings(
    compositor: &DmxCompositor,
    mappings: &[CueMapping],
    now_ms: i64,
) {
    for m in mappings {
        if !m.enabled {
            continue;
        }
        if let OutputAction::Dmx {
            protocol,
            universe,
            channel,
            behavior: b @ DmxBehavior::ContinuousProgress { .. },
        } = &m.action
        {
            compositor.apply_action(
                &m.id.to_string(),
                *protocol,
                *universe,
                *channel,
                b.clone(),
                now_ms,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use showtimer_core::{ClockProvider, EngineCommand, MockClock, ShowPlan};

    #[tokio::test]
    async fn disarmed_blocks_cue_and_armed_fires_dmx_compositor() {
        let clock = Arc::new(MockClock::new(1_700_000_000_000));
        let engine = Arc::new(ShowEngine::with_clock(
            ShowPlan::sample_live_event(1_700_000_000_000),
            clock.clone(),
        ));
        let mut cfg = ShowControlConfig::default();
        cfg.inputs.osc_in.enabled = false;
        cfg.inputs.companion.enabled = false;
        cfg.outputs.start_disarmed = true;
        cfg.global_mappings.push(CueMapping {
            id: Uuid::new_v4(),
            name: "Start DMX".into(),
            enabled: true,
            trigger: TriggerEventKey::SegmentStarted {
                cue_id_filter: None,
            },
            action: OutputAction::Dmx {
                protocol: DmxProtocol::Sacn,
                universe: 1,
                channel: 5,
                behavior: DmxBehavior::Static { value: 255 },
            },
            cooldown_ms: Some(0),
            notes: String::new(),
        });

        let mgr = ControlManager::new(engine.clone(), cfg);
        // Starts disarmed: SegmentStarted MUST NOT set DMX ch 5!
        engine.execute(EngineCommand::Start).unwrap();
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(
            mgr.compositor().render_universe(
                DmxProtocol::Sacn,
                1,
                crate::config::DmxMergeMode::Ltp,
                clock.wall_utc_ms()
            )[4],
            0
        );

        // Now ARM outputs and advance to NextSegment -> DMX ch 5 must fire to 255!
        mgr.set_outputs_armed(true).await;
        engine.execute(EngineCommand::NextSegment).unwrap();
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(
            mgr.compositor().render_universe(
                DmxProtocol::Sacn,
                1,
                crate::config::DmxMergeMode::Ltp,
                clock.wall_utc_ms()
            )[4],
            255
        );

        // Emergency release clears DMX and disarms
        mgr.emergency_release_all().await;
        assert!(!mgr.safety().is_outputs_armed());
        assert_eq!(
            mgr.compositor().render_universe(
                DmxProtocol::Sacn,
                1,
                crate::config::DmxMergeMode::Ltp,
                clock.wall_utc_ms()
            )[4],
            0
        );
    }
}
