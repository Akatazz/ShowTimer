pub mod power;
pub mod windows;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use showtimer_control::{
    AuditEntry, ControlManager, ControlStatusSnapshot, NetworkDiagnosticReport, ShowControlConfig,
    list_midi_devices, list_network_interfaces, list_serial_ports,
};
use showtimer_core::export::{
    export_actuals_csv, export_rundown_csv, export_rundown_markdown, export_show_bundle_json,
    import_show_bundle_json,
};
use showtimer_core::{
    ActualsRunSummary, AppSettings, AudioCuePlayer, EngineCommand, RunState, ShowEngine, ShowEvent,
    ShowPlan, ShowStorage, TimerSnapshot,
};
use showtimer_sync::{SyncConfig, SyncManager, SyncStatus};
use tauri::{AppHandle, Emitter, Manager, State};
use uuid::Uuid;

use crate::power::SleepGuard;
use crate::windows::{
    MonitorInfo, close_stage_display, list_monitors as enumerate_monitors, open_stage_display,
};

pub struct AppState {
    pub storage: Arc<ShowStorage>,
    pub engine: Arc<ShowEngine>,
    pub sync: Arc<SyncManager>,
    pub control: Arc<ControlManager>,
    pub sleep_guard: Arc<SleepGuard>,
}

#[derive(Clone, Serialize)]
struct AlertEventPayload {
    alert_id: String,
    label: String,
    visual_state: showtimer_core::VisualState,
    vibrate: bool,
    notify: bool,
}

#[tauri::command]
fn get_snapshot(state: State<'_, AppState>) -> TimerSnapshot {
    state.engine.snapshot()
}

#[tauri::command]
fn get_current_show(state: State<'_, AppState>) -> ShowPlan {
    state.engine.current_show()
}

#[tauri::command]
fn list_shows(state: State<'_, AppState>) -> Result<Vec<ShowPlan>, String> {
    state.storage.list_shows().map_err(|e| e.to_string())
}

#[tauri::command]
fn load_show(state: State<'_, AppState>, show_id: String) -> Result<TimerSnapshot, String> {
    let id = Uuid::parse_str(&show_id).map_err(|e| e.to_string())?;
    let show = state.storage.load_show(id).map_err(|e| e.to_string())?;
    Ok(state.engine.load_show(show))
}

#[tauri::command]
fn update_show_live(
    state: State<'_, AppState>,
    mut show: ShowPlan,
) -> Result<TimerSnapshot, String> {
    show.updated_at_utc_ms = state.engine.clock().wall_utc_ms();
    state.storage.save_show(&show).map_err(|e| e.to_string())?;
    Ok(state.engine.update_show_live(show))
}

#[tauri::command]
fn duplicate_show(
    state: State<'_, AppState>,
    show_id: String,
    new_title: Option<String>,
) -> Result<ShowPlan, String> {
    let id = Uuid::parse_str(&show_id).map_err(|e| e.to_string())?;
    let now = state.engine.clock().wall_utc_ms();
    state
        .storage
        .duplicate_show(id, new_title, now)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_show(state: State<'_, AppState>, show_id: String) -> Result<(), String> {
    let id = Uuid::parse_str(&show_id).map_err(|e| e.to_string())?;
    state.storage.delete_show(id).map_err(|e| e.to_string())
}

#[tauri::command]
fn execute_command(
    state: State<'_, AppState>,
    command: EngineCommand,
) -> Result<TimerSnapshot, String> {
    let snap = state.engine.execute(command).map_err(|e| e.to_string())?;
    let _ = state
        .storage
        .save_live_session(&state.engine.persisted_live_state());
    state
        .sleep_guard
        .set_keep_awake(snap.run_state == RunState::Running);
    Ok(snap)
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    state.storage.load_settings().map_err(|e| e.to_string())
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, settings: AppSettings) -> Result<(), String> {
    let now = state.engine.clock().wall_utc_ms();
    state
        .storage
        .save_settings(&settings, now)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_actuals_runs(
    state: State<'_, AppState>,
    include_rehearsal: bool,
) -> Result<Vec<ActualsRunSummary>, String> {
    let sid = state.engine.current_show().id;
    state
        .storage
        .list_actuals_runs(Some(sid), include_rehearsal)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn export_show_bundle(state: State<'_, AppState>) -> Result<String, String> {
    let show = state.engine.current_show();
    let now = state.engine.clock().wall_utc_ms();
    export_show_bundle_json(&show, None, now).map_err(|e| e.to_string())
}

#[tauri::command]
fn import_show_bundle(state: State<'_, AppState>, raw_json: String) -> Result<ShowPlan, String> {
    let bundle = import_show_bundle_json(&raw_json).map_err(|e| e.to_string())?;
    state
        .storage
        .save_show(&bundle.show)
        .map_err(|e| e.to_string())?;
    state.engine.load_show(bundle.show.clone());
    Ok(bundle.show)
}

#[tauri::command]
fn export_rundown_csv_cmd(state: State<'_, AppState>) -> String {
    export_rundown_csv(&state.engine.current_show())
}

#[tauri::command]
fn export_rundown_markdown_cmd(state: State<'_, AppState>) -> String {
    export_rundown_markdown(&state.engine.current_show())
}

#[tauri::command]
fn export_actuals_csv_cmd(state: State<'_, AppState>) -> Result<String, String> {
    let run = state
        .engine
        .current_actuals_run()
        .ok_or_else(|| "No active or completed show run recorded yet".to_string())?;
    Ok(export_actuals_csv(&run))
}

#[tauri::command]
fn get_sync_config(state: State<'_, AppState>) -> SyncConfig {
    state
        .storage
        .get_kv("sync_config")
        .ok()
        .flatten()
        .unwrap_or_default()
}

#[tauri::command]
async fn get_sync_status(state: State<'_, AppState>) -> Result<SyncStatus, String> {
    Ok(state.sync.status().await)
}

#[tauri::command]
async fn configure_sync(
    state: State<'_, AppState>,
    config: SyncConfig,
) -> Result<SyncStatus, String> {
    let now = state.engine.clock().wall_utc_ms();
    let _ = state.storage.put_kv("sync_config", &config, now);
    let comp = state.control.companion_router().await;
    state.sync.reconfigure(config, Some(comp)).await
}

#[tauri::command]
async fn get_control_config(state: State<'_, AppState>) -> Result<ShowControlConfig, String> {
    Ok(state.control.config().await)
}

#[tauri::command]
async fn apply_control_config(
    state: State<'_, AppState>,
    config: ShowControlConfig,
) -> Result<ControlStatusSnapshot, String> {
    let now = state.engine.clock().wall_utc_ms();
    let _ = state.storage.put_kv("control_config", &config, now);
    Ok(state.control.apply_config(config).await)
}

#[tauri::command]
async fn get_control_status(state: State<'_, AppState>) -> Result<ControlStatusSnapshot, String> {
    Ok(state.control.status_snapshot().await)
}

#[tauri::command]
async fn set_outputs_armed(
    app: AppHandle,
    state: State<'_, AppState>,
    armed: bool,
) -> Result<ControlStatusSnapshot, String> {
    state.control.set_outputs_armed(armed).await;
    let st = state.control.status_snapshot().await;
    let _ = app.emit("control:status", &st);
    Ok(st)
}

#[tauri::command]
async fn set_test_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<ControlStatusSnapshot, String> {
    state.control.set_test_mode(enabled).await;
    let st = state.control.status_snapshot().await;
    let _ = app.emit("control:status", &st);
    Ok(st)
}

#[tauri::command]
async fn emergency_release_all(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ControlStatusSnapshot, String> {
    state.control.emergency_release_all().await;
    let st = state.control.status_snapshot().await;
    let _ = app.emit("control:status", &st);
    Ok(st)
}

#[tauri::command]
async fn test_fire_mapping(
    state: State<'_, AppState>,
    mapping_id: String,
) -> Result<String, String> {
    let id = Uuid::parse_str(&mapping_id).map_err(|e| e.to_string())?;
    state.control.test_fire_mapping(id).await
}

#[tauri::command]
fn get_recent_audit(state: State<'_, AppState>, limit: usize) -> Vec<AuditEntry> {
    state.control.recent_audit(limit)
}

#[tauri::command]
async fn run_network_diagnostics(
    state: State<'_, AppState>,
    scan_dmx: bool,
) -> Result<NetworkDiagnosticReport, String> {
    let sync_port = state
        .storage
        .get_kv::<SyncConfig>("sync_config")
        .ok()
        .flatten()
        .map(|c| c.port)
        .unwrap_or(8088);
    Ok(state.control.run_diagnostics(sync_port, scan_dmx).await)
}

#[tauri::command]
fn list_hardware_inventory() -> serde_json::Value {
    serde_json::json!({
        "network_interfaces": list_network_interfaces(),
        "midi_devices": list_midi_devices(),
        "serial_ports": list_serial_ports(),
        "audio_outputs": AudioCuePlayer::list_output_devices(),
    })
}

#[tauri::command]
fn list_monitors(app: AppHandle) -> Result<Vec<MonitorInfo>, String> {
    enumerate_monitors(&app)
}

#[tauri::command]
async fn open_stage_display_window(
    app: AppHandle,
    state: State<'_, AppState>,
    monitor_index: Option<usize>,
    fullscreen: bool,
) -> Result<(), String> {
    let stage_url = state.sync.local_stage_display_url().await;
    open_stage_display(&app, monitor_index, fullscreen, stage_url)
}

#[tauri::command]
fn close_stage_display_window(app: AppHandle) -> Result<(), String> {
    close_stage_display(&app)
}

fn resolve_stage_dist_dir() -> Option<PathBuf> {
    stage_dist_candidates()
        .into_iter()
        .find(|path| path.join("index.html").is_file())
}

/// Candidate Stage Display asset roots, independent of the process working directory.
/// Production installs look next to the executable; development builds also walk
/// ancestors of the binary and the compile-time crate manifest path.
fn stage_dist_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        candidates.push(parent.join("stage-dist"));
        candidates.push(parent.join("resources").join("stage-dist"));
        for ancestor in parent.ancestors() {
            candidates.push(ancestor.join("web").join("ui").join("dist"));
        }
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../web/ui/dist"));
    candidates
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from("."));
            let db_path = data_dir.join("showtimer.db");
            let storage = Arc::new(
                ShowStorage::open(&db_path)
                    .or_else(|_| ShowStorage::open_in_memory())
                    .expect("open showtimer storage"),
            );

            let now_ms = chrono::Utc::now().timestamp_millis();
            let initial_show = match storage.list_shows().unwrap_or_default().into_iter().next() {
                Some(s) => s,
                None => {
                    let sample = ShowPlan::sample_live_event(now_ms);
                    let _ = storage.save_show(&sample);
                    sample
                }
            };

            let engine = Arc::new(ShowEngine::new(initial_show));
            if let Ok(Some(persisted)) = storage.load_live_session() {
                let _ = engine.restore_live_state(persisted);
            }

            let sync_cfg: SyncConfig = storage
                .get_kv("sync_config")
                .ok()
                .flatten()
                .unwrap_or_default();
            let ctrl_cfg: ShowControlConfig = storage
                .get_kv("control_config")
                .ok()
                .flatten()
                .unwrap_or_default();

            let stage_dist = resolve_stage_dist_dir();

            let sync = Arc::new(SyncManager::new(
                engine.clone(),
                sync_cfg.clone(),
                stage_dist,
            ));
            let control = tauri::async_runtime::block_on(async {
                ControlManager::new(engine.clone(), ctrl_cfg.clone())
            });
            let sleep_guard = Arc::new(SleepGuard::new());

            // Boot Sync & Control servers asynchronously
            let sync_boot = sync.clone();
            let ctrl_boot = control.clone();
            tauri::async_runtime::spawn(async move {
                let comp = ctrl_boot.companion_router().await;
                let _ = sync_boot.reconfigure(sync_cfg, Some(comp)).await;
                let _ = ctrl_boot.apply_config(ctrl_cfg).await;
            });

            // 20Hz live tick + crash-recovery WAL autosave + power sleep guard
            let app_handle = app.handle().clone();
            let eng_tick = engine.clone();
            let store_tick = storage.clone();
            let guard_tick = sleep_guard.clone();
            tauri::async_runtime::spawn(async move {
                let mut ticker = tokio::time::interval(Duration::from_millis(50));
                let mut last_rev = 0u64;
                loop {
                    ticker.tick().await;
                    let snap = eng_tick.tick();
                    guard_tick.set_keep_awake(snap.run_state == RunState::Running);
                    if snap.revision != last_rev {
                        last_rev = snap.revision;
                        let _ = store_tick.save_live_session(&eng_tick.persisted_live_state());
                        if let Some(run) = eng_tick.current_actuals_run() {
                            let _ = store_tick.save_actuals_run(&run);
                        }
                    }
                    let _ = app_handle.emit("timer:snapshot", &snap);
                }
            });

            // Cue alert audio chimes + UI alert event emitter
            let app_alert = app.handle().clone();
            let mut ev_rx = engine.subscribe();
            let store_alert = storage.clone();
            tauri::async_runtime::spawn(async move {
                while let Ok(ev) = ev_rx.recv().await {
                    if let ShowEvent::AlertMarkReached { alert, .. } = ev {
                        let settings = store_alert.load_settings().unwrap_or_default();
                        if settings.sound_enabled {
                            AudioCuePlayer::play_async(
                                alert.sound.clone(),
                                settings.master_volume,
                                settings.audio_device_name.clone(),
                            );
                        }
                        let _ = app_alert.emit(
                            "timer:alert",
                            AlertEventPayload {
                                alert_id: alert.id,
                                label: alert.label,
                                visual_state: alert.visual_state,
                                vibrate: alert.vibrate && settings.vibration_enabled,
                                notify: alert.notify && settings.notifications_enabled,
                            },
                        );
                    }
                }
            });

            app.manage(AppState {
                storage,
                engine,
                sync,
                control,
                sleep_guard,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            get_current_show,
            list_shows,
            load_show,
            update_show_live,
            duplicate_show,
            delete_show,
            execute_command,
            get_settings,
            save_settings,
            list_actuals_runs,
            export_show_bundle,
            import_show_bundle,
            export_rundown_csv_cmd,
            export_rundown_markdown_cmd,
            export_actuals_csv_cmd,
            get_sync_config,
            get_sync_status,
            configure_sync,
            get_control_config,
            apply_control_config,
            get_control_status,
            set_outputs_armed,
            set_test_mode,
            emergency_release_all,
            test_fire_mapping,
            get_recent_audit,
            run_network_diagnostics,
            list_hardware_inventory,
            list_monitors,
            open_stage_display_window,
            close_stage_display_window
        ])
        .run(tauri::generate_context!())
        .expect("error while running ShowTimer Windows application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_dist_candidates_are_independent_of_cwd() {
        let candidates = stage_dist_candidates();
        assert!(!candidates.is_empty());
        for candidate in &candidates {
            assert!(
                candidate.is_absolute(),
                "stage dist candidate must be absolute so lookup does not depend on CWD: {}",
                candidate.display()
            );
        }
        assert!(
            candidates
                .iter()
                .any(|path| path.ends_with("stage-dist") || path.ends_with("dist")),
            "expected executable-relative or manifest-relative dist candidates"
        );
    }
}
