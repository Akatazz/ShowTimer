use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use showtimer_control::{
    ControlManager, ShowControlConfig, list_midi_devices, list_network_interfaces,
    list_serial_ports,
};
use showtimer_core::export::{
    export_actuals_csv, export_rundown_csv, export_rundown_markdown, export_show_bundle_json,
    import_show_bundle_json,
};
use showtimer_core::{
    AppSettings, AudioCuePlayer, EngineCommand, ShowEngine, ShowEvent, ShowPlan, ShowStorage,
    StageMessage, TimerSnapshot,
};
use showtimer_sync::{SyncConfig, SyncManager};
use tokio::runtime::Runtime;
use uuid::Uuid;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    #[error("{message}")]
    Runtime { message: String },
}

impl From<String> for FfiError {
    fn from(message: String) -> Self {
        Self::Runtime { message }
    }
}

/// High-frequency flat timer tick struct sent across UniFFI to SwiftUI with zero JSON parsing overhead.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiTimerTick {
    pub revision: u64,
    pub timestamp_utc_ms: i64,
    pub show_title: String,
    pub run_state: String,
    pub visual_state: String,
    pub rehearsal_mode: bool,
    pub rehearsal_speed: f64,
    pub active_cue_id: String,
    pub active_title: String,
    pub active_speaker: String,
    pub active_notes: String,
    pub next_cue_id: String,
    pub next_title: String,
    pub segment_planned_ms: i64,
    pub segment_adjustment_ms: i64,
    pub segment_elapsed_ms: i64,
    pub segment_remaining_ms: i64,
    pub segment_overtime_ms: i64,
    pub progress_ratio: f64,
    pub show_elapsed_ms: i64,
    pub show_remaining_ms: i64,
    pub projected_end_utc_ms: i64,
    pub schedule_variance_ms: i64,
    pub stage_message_text: Option<String>,
    pub stage_message_urgent: bool,
    pub outputs_armed: bool,
    pub test_mode: bool,
}

impl FfiTimerTick {
    fn from_snapshot(snap: &TimerSnapshot, armed: bool, test_mode: bool) -> Self {
        Self {
            revision: snap.revision,
            timestamp_utc_ms: snap.timestamp_utc_ms,
            show_title: snap.show_title.clone(),
            run_state: format!("{:?}", snap.run_state).to_lowercase(),
            visual_state: format!("{:?}", snap.visual_state).to_lowercase(),
            rehearsal_mode: snap.rehearsal_mode,
            rehearsal_speed: snap.rehearsal_speed,
            active_cue_id: snap.active_cue_id.clone().unwrap_or_default(),
            active_title: snap.active_segment_title.clone().unwrap_or_default(),
            active_speaker: snap.active_segment_speaker.clone().unwrap_or_default(),
            active_notes: snap.active_segment_notes.clone().unwrap_or_default(),
            next_cue_id: snap.next_cue_id.clone().unwrap_or_default(),
            next_title: snap.next_segment_title.clone().unwrap_or_default(),
            segment_planned_ms: snap.segment_planned_ms,
            segment_adjustment_ms: snap.segment_adjustment_ms,
            segment_elapsed_ms: snap.segment_elapsed_ms,
            segment_remaining_ms: snap.segment_remaining_ms,
            segment_overtime_ms: snap.segment_overtime_ms,
            progress_ratio: snap.progress_ratio,
            show_elapsed_ms: snap.show_elapsed_ms,
            show_remaining_ms: snap.show_remaining_ms,
            projected_end_utc_ms: snap.projected_end_utc_ms,
            schedule_variance_ms: snap.schedule_variance_ms,
            stage_message_text: snap.active_stage_message.as_ref().map(|m| m.text.clone()),
            stage_message_urgent: snap
                .active_stage_message
                .as_ref()
                .map(|m| m.urgent)
                .unwrap_or(false),
            outputs_armed: armed,
            test_mode,
        }
    }
}

/// Foreign callback protocol implemented in Swift (`ShowTimerStore`) to receive real-time
/// timer ticks and cue alert notifications directly from the Rust engine.
#[uniffi::export(with_foreign)]
pub trait ShowTimerFfiObserver: Send + Sync {
    fn on_tick(&self, tick: FfiTimerTick);
    fn on_alert(
        &self,
        alert_id: String,
        label: String,
        visual_state: String,
        sound_name: String,
        vibrate: bool,
        notify: bool,
    );
}

#[derive(uniffi::Object)]
pub struct ShowTimerBridge {
    rt: Runtime,
    storage: Arc<ShowStorage>,
    engine: Arc<ShowEngine>,
    sync: Arc<SyncManager>,
    control: Arc<ControlManager>,
    observer: Arc<RwLock<Option<Arc<dyn ShowTimerFfiObserver>>>>,
}

#[uniffi::export]
impl ShowTimerBridge {
    #[uniffi::constructor]
    pub fn new(db_path: String, stage_dist_dir: Option<String>) -> Result<Arc<Self>, FfiError> {
        let rt = Runtime::new().map_err(|e| FfiError::Runtime {
            message: format!("Failed to create Tokio runtime: {e}"),
        })?;
        let storage = if db_path == ":memory:" {
            ShowStorage::open_in_memory()
        } else {
            ShowStorage::open(&db_path)
        }
        .map_err(|e| FfiError::Runtime {
            message: e.to_string(),
        })?;
        let storage = Arc::new(storage);

        let now_ms = chrono::Utc::now().timestamp_millis();
        let shows = storage.list_shows().unwrap_or_default();
        let initial_show = if let Some(first) = shows.into_iter().next() {
            first
        } else {
            let sample = ShowPlan::sample_live_event(now_ms);
            let _ = storage.save_show(&sample);
            sample
        };

        let engine = Arc::new(ShowEngine::new(initial_show));
        // Attempt crash recovery if an active live session exists for this show
        if let Ok(Some(persisted)) = storage.load_live_session() {
            let _ = engine.restore_live_state(persisted);
        }

        let sync_cfg: SyncConfig = storage
            .get_kv("sync_config")
            .ok()
            .flatten()
            .unwrap_or_default();
        let control_cfg: ShowControlConfig = storage
            .get_kv("control_config")
            .ok()
            .flatten()
            .unwrap_or_default();

        let sync = Arc::new(SyncManager::new(
            engine.clone(),
            sync_cfg.clone(),
            stage_dist_dir.map(PathBuf::from),
        ));
        let control =
            rt.block_on(async { ControlManager::new(engine.clone(), control_cfg.clone()) });

        let observer: Arc<RwLock<Option<Arc<dyn ShowTimerFfiObserver>>>> =
            Arc::new(RwLock::new(None));

        // Boot Sync + Control servers asynchronously on the owned runtime
        let sync_boot = sync.clone();
        let ctrl_boot = control.clone();
        rt.spawn(async move {
            let comp_routes = ctrl_boot.companion_router().await;
            let _ = sync_boot.reconfigure(sync_cfg, Some(comp_routes)).await;
            let _ = ctrl_boot.apply_config(control_cfg).await;
        });

        // 20Hz engine tick loop + alert audio/observer bridge
        let eng_tick = engine.clone();
        let ctrl_tick = control.clone();
        let obs_tick = observer.clone();
        let store_tick = storage.clone();
        rt.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(50));
            let mut last_saved_rev = 0u64;
            loop {
                interval.tick().await;
                let snap = eng_tick.tick();
                if snap.revision != last_saved_rev {
                    last_saved_rev = snap.revision;
                    let _ = store_tick.save_live_session(&eng_tick.persisted_live_state());
                    if let Some(run) = eng_tick.current_actuals_run() {
                        let _ = store_tick.save_actuals_run(&run);
                    }
                }
                if let Some(obs) = obs_tick.read().ok().and_then(|g| g.clone()) {
                    let tick = FfiTimerTick::from_snapshot(
                        &snap,
                        ctrl_tick.safety().is_outputs_armed(),
                        ctrl_tick.safety().is_test_mode(),
                    );
                    obs.on_tick(tick);
                }
            }
        });

        // Alert event forwarder -> Swift observer + Rodio audio cues
        let mut ev_rx = engine.subscribe();
        let obs_ev = observer.clone();
        let store_ev = storage.clone();
        rt.spawn(async move {
            while let Ok(ev) = ev_rx.recv().await {
                if let ShowEvent::AlertMarkReached { alert, .. } = ev {
                    let settings = store_ev.load_settings().unwrap_or_default();
                    if settings.sound_enabled {
                        AudioCuePlayer::play_async(
                            alert.sound.clone(),
                            settings.master_volume,
                            settings.audio_device_name.clone(),
                        );
                    }
                    if let Some(obs) = obs_ev.read().ok().and_then(|g| g.clone()) {
                        obs.on_alert(
                            alert.id,
                            alert.label,
                            format!("{:?}", alert.visual_state).to_lowercase(),
                            format!("{:?}", alert.sound).to_lowercase(),
                            alert.vibrate && settings.vibration_enabled,
                            alert.notify && settings.notifications_enabled,
                        );
                    }
                }
            }
        });

        Ok(Arc::new(Self {
            rt,
            storage,
            engine,
            sync,
            control,
            observer,
        }))
    }

    pub fn set_observer(&self, obs: Option<Arc<dyn ShowTimerFfiObserver>>) {
        if let Ok(mut guard) = self.observer.write() {
            *guard = obs;
        }
    }

    pub fn current_tick(&self) -> FfiTimerTick {
        let snap = self.engine.snapshot();
        FfiTimerTick::from_snapshot(
            &snap,
            self.control.safety().is_outputs_armed(),
            self.control.safety().is_test_mode(),
        )
    }

    pub fn current_snapshot_json(&self) -> Result<String, FfiError> {
        serde_json::to_string(&self.engine.snapshot()).map_err(|e| e.to_string().into())
    }

    // --- Transport Controls ---

    pub fn start(&self) -> Result<FfiTimerTick, FfiError> {
        self.exec_cmd(EngineCommand::Start)
    }

    pub fn pause(&self) -> Result<FfiTimerTick, FfiError> {
        self.exec_cmd(EngineCommand::Pause)
    }

    pub fn resume(&self) -> Result<FfiTimerTick, FfiError> {
        self.exec_cmd(EngineCommand::Resume)
    }

    pub fn toggle_start_pause(&self) -> Result<FfiTimerTick, FfiError> {
        self.exec_cmd(EngineCommand::ToggleStartPause)
    }

    pub fn reset_segment(&self) -> Result<FfiTimerTick, FfiError> {
        self.exec_cmd(EngineCommand::ResetSegment)
    }

    pub fn reset_show(&self) -> Result<FfiTimerTick, FfiError> {
        self.exec_cmd(EngineCommand::ResetShow)
    }

    pub fn next_segment(&self) -> Result<FfiTimerTick, FfiError> {
        self.exec_cmd(EngineCommand::NextSegment)
    }

    pub fn previous_segment(&self) -> Result<FfiTimerTick, FfiError> {
        self.exec_cmd(EngineCommand::PreviousSegment)
    }

    pub fn jump_to_cue_id(&self, cue_id: String) -> Result<FfiTimerTick, FfiError> {
        self.exec_cmd(EngineCommand::JumpToCueId { cue_id })
    }

    pub fn jump_to_index(&self, index: u32) -> Result<FfiTimerTick, FfiError> {
        self.exec_cmd(EngineCommand::JumpToIndex {
            index: index as usize,
        })
    }

    pub fn adjust_current_duration_ms(&self, delta_ms: i64) -> Result<FfiTimerTick, FfiError> {
        self.exec_cmd(EngineCommand::AdjustCurrentDuration { delta_ms })
    }

    pub fn set_rehearsal_mode(
        &self,
        enabled: bool,
        speed_multiplier: f64,
    ) -> Result<FfiTimerTick, FfiError> {
        self.exec_cmd(EngineCommand::SetRehearsalMode {
            enabled,
            speed_multiplier,
        })
    }

    pub fn set_stage_message(
        &self,
        text: String,
        urgent: bool,
        flash: bool,
        ttl_ms: Option<i64>,
    ) -> Result<FfiTimerTick, FfiError> {
        let now = self.engine.clock().wall_utc_ms();
        self.exec_cmd(EngineCommand::SetStageMessage {
            message: StageMessage {
                text,
                urgent,
                flash,
                issued_at_utc_ms: now,
                expires_at_utc_ms: ttl_ms.map(|d| now + d),
            },
        })
    }

    pub fn clear_stage_message(&self) -> Result<FfiTimerTick, FfiError> {
        self.exec_cmd(EngineCommand::ClearStageMessage)
    }

    // --- Show Library & Persistence ---

    pub fn get_current_show_json(&self) -> Result<String, FfiError> {
        serde_json::to_string(&self.engine.current_show()).map_err(|e| e.to_string().into())
    }

    pub fn update_show_live_json(&self, show_json: String) -> Result<String, FfiError> {
        let mut plan: ShowPlan = serde_json::from_str(&show_json).map_err(|e| e.to_string())?;
        plan.updated_at_utc_ms = self.engine.clock().wall_utc_ms();
        self.storage.save_show(&plan).map_err(|e| e.to_string())?;
        let snap = self.engine.update_show_live(plan);
        serde_json::to_string(&snap).map_err(|e| e.to_string().into())
    }

    pub fn list_shows_json(&self) -> Result<String, FfiError> {
        let list = self.storage.list_shows().map_err(|e| e.to_string())?;
        serde_json::to_string(&list).map_err(|e| e.to_string().into())
    }

    pub fn load_show_by_id(&self, show_id: String) -> Result<String, FfiError> {
        let id = Uuid::parse_str(&show_id).map_err(|e| e.to_string())?;
        let plan = self.storage.load_show(id).map_err(|e| e.to_string())?;
        let snap = self.engine.load_show(plan);
        serde_json::to_string(&snap).map_err(|e| e.to_string().into())
    }

    pub fn duplicate_show(
        &self,
        show_id: String,
        new_title: Option<String>,
    ) -> Result<String, FfiError> {
        let id = Uuid::parse_str(&show_id).map_err(|e| e.to_string())?;
        let now = self.engine.clock().wall_utc_ms();
        let copy = self
            .storage
            .duplicate_show(id, new_title, now)
            .map_err(|e| e.to_string())?;
        serde_json::to_string(&copy).map_err(|e| e.to_string().into())
    }

    pub fn export_bundle_json(&self) -> Result<String, FfiError> {
        let show = self.engine.current_show();
        let now = self.engine.clock().wall_utc_ms();
        export_show_bundle_json(&show, None, now).map_err(|e| e.to_string().into())
    }

    pub fn import_bundle_json(&self, raw_json: String) -> Result<String, FfiError> {
        let bundle = import_show_bundle_json(&raw_json).map_err(|e| e.to_string())?;
        self.storage
            .save_show(&bundle.show)
            .map_err(|e| e.to_string())?;
        self.engine.load_show(bundle.show.clone());
        serde_json::to_string(&bundle.show).map_err(|e| e.to_string().into())
    }

    pub fn export_rundown_csv(&self) -> String {
        export_rundown_csv(&self.engine.current_show())
    }

    pub fn export_rundown_markdown(&self) -> String {
        export_rundown_markdown(&self.engine.current_show())
    }

    pub fn list_actuals_json(&self, include_rehearsal: bool) -> Result<String, FfiError> {
        let sid = self.engine.current_show().id;
        let runs = self
            .storage
            .list_actuals_runs(Some(sid), include_rehearsal)
            .map_err(|e| e.to_string())?;
        serde_json::to_string(&runs).map_err(|e| e.to_string().into())
    }

    pub fn export_current_actuals_csv(&self) -> Result<String, FfiError> {
        let run = self
            .engine
            .current_actuals_run()
            .ok_or_else(|| "No active or completed run logged yet".to_string())?;
        Ok(export_actuals_csv(&run))
    }

    // --- Settings, Sync & Professional Show Control ---

    pub fn get_settings_json(&self) -> Result<String, FfiError> {
        let s = self.storage.load_settings().map_err(|e| e.to_string())?;
        serde_json::to_string(&s).map_err(|e| e.to_string().into())
    }

    pub fn save_settings_json(&self, json: String) -> Result<(), FfiError> {
        let s: AppSettings = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        let now = self.engine.clock().wall_utc_ms();
        self.storage
            .save_settings(&s, now)
            .map_err(|e| e.to_string().into())
    }

    pub fn get_sync_status_json(&self) -> Result<String, FfiError> {
        let st = self.rt.block_on(self.sync.status());
        serde_json::to_string(&st).map_err(|e| e.to_string().into())
    }

    pub fn configure_sync_json(&self, sync_config_json: String) -> Result<String, FfiError> {
        let cfg: SyncConfig = serde_json::from_str(&sync_config_json).map_err(|e| e.to_string())?;
        let now = self.engine.clock().wall_utc_ms();
        let _ = self.storage.put_kv("sync_config", &cfg, now);
        let st = self
            .rt
            .block_on(async {
                let comp = self.control.companion_router().await;
                self.sync.reconfigure(cfg, Some(comp)).await
            })
            .map_err(FfiError::from)?;
        serde_json::to_string(&st).map_err(|e| e.to_string().into())
    }

    pub fn get_control_config_json(&self) -> Result<String, FfiError> {
        let cfg = self.rt.block_on(self.control.config());
        serde_json::to_string(&cfg).map_err(|e| e.to_string().into())
    }

    pub fn apply_control_config_json(&self, config_json: String) -> Result<String, FfiError> {
        let cfg: ShowControlConfig =
            serde_json::from_str(&config_json).map_err(|e| e.to_string())?;
        let now = self.engine.clock().wall_utc_ms();
        let _ = self.storage.put_kv("control_config", &cfg, now);
        let st = self.rt.block_on(self.control.apply_config(cfg));
        serde_json::to_string(&st).map_err(|e| e.to_string().into())
    }

    pub fn get_control_status_json(&self) -> Result<String, FfiError> {
        let st = self.rt.block_on(self.control.status_snapshot());
        serde_json::to_string(&st).map_err(|e| e.to_string().into())
    }

    pub fn set_outputs_armed(&self, armed: bool) {
        self.rt.block_on(self.control.set_outputs_armed(armed));
    }

    pub fn set_test_mode(&self, enabled: bool) {
        self.rt.block_on(self.control.set_test_mode(enabled));
    }

    pub fn emergency_release_all(&self) {
        self.rt.block_on(self.control.emergency_release_all());
    }

    pub fn test_fire_mapping(&self, mapping_id: String) -> Result<String, FfiError> {
        let id = Uuid::parse_str(&mapping_id).map_err(|e| e.to_string())?;
        self.rt
            .block_on(self.control.test_fire_mapping(id))
            .map_err(FfiError::from)
    }

    pub fn recent_audit_json(&self, limit: u32) -> Result<String, FfiError> {
        let list = self.control.recent_audit(limit as usize);
        serde_json::to_string(&list).map_err(|e| e.to_string().into())
    }

    pub fn run_diagnostics_json(&self, scan_dmx: bool) -> Result<String, FfiError> {
        let sync_port = self
            .storage
            .get_kv::<SyncConfig>("sync_config")
            .ok()
            .flatten()
            .map(|c| c.port)
            .unwrap_or(8088);
        let report = self
            .rt
            .block_on(self.control.run_diagnostics(sync_port, scan_dmx));
        serde_json::to_string(&report).map_err(|e| e.to_string().into())
    }

    pub fn list_hardware_inventory_json(&self) -> Result<String, FfiError> {
        let payload = serde_json::json!({
            "network_interfaces": list_network_interfaces(),
            "midi_devices": list_midi_devices(),
            "serial_ports": list_serial_ports(),
            "audio_outputs": AudioCuePlayer::list_output_devices(),
        });
        serde_json::to_string(&payload).map_err(|e| e.to_string().into())
    }
}

impl ShowTimerBridge {
    fn exec_cmd(&self, cmd: EngineCommand) -> Result<FfiTimerTick, FfiError> {
        let snap = self.engine.execute(cmd).map_err(|e| e.to_string())?;
        let _ = self
            .storage
            .save_live_session(&self.engine.persisted_live_state());
        Ok(FfiTimerTick::from_snapshot(
            &snap,
            self.control.safety().is_outputs_armed(),
            self.control.safety().is_test_mode(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_bridge_lifecycle_and_safety_roundtrip() {
        let bridge = ShowTimerBridge::new(":memory:".into(), None).expect("init FFI bridge");
        let t0 = bridge.current_tick();
        assert_eq!(t0.run_state, "idle");
        assert!(!t0.outputs_armed);

        let t1 = bridge.start().expect("start");
        assert_eq!(t1.run_state, "running");

        let t2 = bridge.adjust_current_duration_ms(60_000).expect("adjust");
        assert_eq!(t2.segment_adjustment_ms, 60_000);

        bridge.set_outputs_armed(true);
        assert!(bridge.current_tick().outputs_armed);
        bridge.emergency_release_all();
        assert!(!bridge.current_tick().outputs_armed);

        let csv = bridge.export_rundown_csv();
        assert!(csv.contains("Cue,Group,Title"));
        let diag = bridge.run_diagnostics_json(false).expect("diagnostics");
        assert!(diag.contains("interfaces"));
    }
}
