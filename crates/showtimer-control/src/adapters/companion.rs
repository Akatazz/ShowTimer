use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use showtimer_core::export::format_duration_hms;
use showtimer_core::{ShowEngine, TimerSnapshot};
use tokio::sync::{mpsc, watch};
use tracing::warn;

use crate::adapters::{InboundControlAction, parse_named_command};
use crate::safety::SafetyController;

/// Structured state payload pushed continuously to Bitfocus Companion for
/// Variables and Boolean/Style Feedbacks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionStatePayload {
    pub r#type: String,
    pub variables: HashMap<String, String>,
    pub feedbacks: CompanionFeedbackFlags,
    pub snapshot: TimerSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionFeedbackFlags {
    pub is_running: bool,
    pub is_paused: bool,
    pub is_idle: bool,
    pub visual_state: String,
    pub is_overtime: bool,
    pub is_behind_schedule: bool,
    pub is_ahead_schedule: bool,
    pub outputs_armed: bool,
    pub test_mode: bool,
    pub rehearsal_mode: bool,
    pub active_cue_id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CompanionActionRequest {
    pub action: String,
    pub argument: Option<String>,
}

pub fn build_companion_payload(
    snap: &TimerSnapshot,
    safety: &SafetyController,
) -> CompanionStatePayload {
    let mut vars = HashMap::new();
    let rem_str = if snap.segment_overtime_ms > 0 {
        format!("+{}", format_duration_hms(snap.segment_overtime_ms))
    } else {
        format_duration_hms(snap.segment_remaining_ms)
    };
    let var_str = if snap.schedule_variance_ms.abs() < 1000 {
        "00:00".to_string()
    } else if snap.schedule_variance_ms > 0 {
        format!("+{}", format_duration_hms(snap.schedule_variance_ms))
    } else {
        format!("-{}", format_duration_hms(-snap.schedule_variance_ms))
    };

    vars.insert("show_title".into(), snap.show_title.clone());
    vars.insert(
        "current_title".into(),
        snap.active_segment_title.clone().unwrap_or_default(),
    );
    vars.insert(
        "current_cue_id".into(),
        snap.active_cue_id.clone().unwrap_or_default(),
    );
    vars.insert(
        "next_title".into(),
        snap.next_segment_title.clone().unwrap_or_default(),
    );
    vars.insert(
        "next_cue_id".into(),
        snap.next_cue_id.clone().unwrap_or_default(),
    );
    vars.insert("remaining_hms".into(), rem_str);
    vars.insert(
        "elapsed_hms".into(),
        format_duration_hms(snap.segment_elapsed_ms),
    );
    vars.insert(
        "overtime_hms".into(),
        format_duration_hms(snap.segment_overtime_ms),
    );
    vars.insert(
        "show_remaining_hms".into(),
        format_duration_hms(snap.show_remaining_ms),
    );
    vars.insert("variance_hms".into(), var_str);
    vars.insert(
        "visual_state".into(),
        format!("{:?}", snap.visual_state).to_lowercase(),
    );
    vars.insert(
        "run_state".into(),
        format!("{:?}", snap.run_state).to_lowercase(),
    );
    vars.insert(
        "outputs_armed".into(),
        if safety.is_outputs_armed() {
            "ARMED"
        } else {
            "DISARMED"
        }
        .into(),
    );
    vars.insert(
        "rehearsal_mode".into(),
        if snap.rehearsal_mode { "ON" } else { "OFF" }.into(),
    );

    let feedbacks = CompanionFeedbackFlags {
        is_running: matches!(snap.run_state, showtimer_core::RunState::Running),
        is_paused: matches!(snap.run_state, showtimer_core::RunState::Paused),
        is_idle: matches!(
            snap.run_state,
            showtimer_core::RunState::Idle | showtimer_core::RunState::Completed
        ),
        visual_state: format!("{:?}", snap.visual_state).to_lowercase(),
        is_overtime: snap.segment_overtime_ms > 0,
        is_behind_schedule: snap.schedule_variance_ms >= 1000,
        is_ahead_schedule: snap.schedule_variance_ms <= -1000,
        outputs_armed: safety.is_outputs_armed(),
        test_mode: safety.is_test_mode(),
        rehearsal_mode: snap.rehearsal_mode,
        active_cue_id: snap.active_cue_id.clone().unwrap_or_default(),
    };

    CompanionStatePayload {
        r#type: "companion_state".into(),
        variables: vars,
        feedbacks,
        snapshot: snap.clone(),
    }
}

/// Serializes a WebSocket JSON payload.
/// Callers should skip a failed tick rather than drop the socket: these
/// snapshots are rebuilt on the next interval, and a transient encode error
/// should not disconnect Companion controllers mid-show.
fn encode_ws_text<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    serde_json::to_string(value)
}

#[derive(Clone)]
struct CompanionRouteState {
    engine: Arc<ShowEngine>,
    safety: Arc<SafetyController>,
    auth_token: Option<String>,
    action_tx: mpsc::UnboundedSender<(String, InboundControlAction)>,
}

/// Builds an Axum router exposing `/api/v1/companion/state`, `/api/v1/companion/action`,
/// and bidirectional `/ws/companion` for the official Bitfocus Companion module.
pub fn companion_router(
    engine: Arc<ShowEngine>,
    safety: Arc<SafetyController>,
    auth_token: Option<String>,
    action_tx: mpsc::UnboundedSender<(String, InboundControlAction)>,
) -> Router {
    let state = CompanionRouteState {
        engine,
        safety,
        auth_token,
        action_tx,
    };
    Router::new()
        .route("/api/v1/companion/state", get(companion_state_http))
        .route("/api/v1/companion/action", post(companion_action_http))
        .route("/ws/companion", get(companion_ws_handler))
        .with_state(state)
}

fn check_token(headers: &HeaderMap, expected: &Option<String>) -> bool {
    let Some(token) = expected.as_deref().filter(|t| !t.is_empty()) else {
        return true;
    };
    headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(|v| v == token)
        .unwrap_or(false)
}

async fn companion_state_http(
    State(state): State<CompanionRouteState>,
    headers: HeaderMap,
) -> Response {
    if !check_token(&headers, &state.auth_token) {
        return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    }
    let snap = state.engine.snapshot();
    Json(build_companion_payload(&snap, &state.safety)).into_response()
}

async fn companion_action_http(
    State(state): State<CompanionRouteState>,
    headers: HeaderMap,
    Json(req): Json<CompanionActionRequest>,
) -> Response {
    if !check_token(&headers, &state.auth_token) {
        return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    }
    let now = state.engine.clock().wall_utc_ms();
    if let Some(act) = parse_named_command(&req.action, req.argument.as_deref(), now) {
        let _ = state
            .action_tx
            .send((format!("companion:http {}", req.action), act));
        (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
    } else {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "ok": false, "error": "Unknown companion action" })),
        )
            .into_response()
    }
}

async fn companion_ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<CompanionRouteState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_companion_ws(socket, state))
}

async fn handle_companion_ws(socket: WebSocket, state: CompanionRouteState) {
    let (mut sender, mut receiver) = socket.split();
    let mut tick = tokio::time::interval(Duration::from_millis(200));

    // Push immediate state upon connection
    let init = build_companion_payload(&state.engine.snapshot(), &state.safety);
    match encode_ws_text(&init) {
        Ok(txt) => {
            if sender.send(Message::Text(txt.into())).await.is_err() {
                return;
            }
        }
        Err(err) => {
            warn!("companion initial state serialize failed: {err}");
            return;
        }
    }

    loop {
        tokio::select! {
            _ = tick.tick() => {
                let payload = build_companion_payload(&state.engine.snapshot(), &state.safety);
                match encode_ws_text(&payload) {
                    Ok(txt) => {
                        if sender.send(Message::Text(txt.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(err) => {
                        warn!("companion state serialize failed: {err}");
                    }
                }
            }
            msg = receiver.next() => {
                let Some(Ok(msg)) = msg else { break; };
                if let Message::Text(raw) = msg {
                    if let Ok(req) = serde_json::from_str::<CompanionActionRequest>(&raw) {
                        let now = state.engine.clock().wall_utc_ms();
                        if let Some(act) = parse_named_command(&req.action, req.argument.as_deref(), now) {
                            let _ = state.action_tx.send((format!("companion:ws {}", req.action), act));
                        }
                    }
                } else if matches!(msg, Message::Close(_)) {
                    break;
                }
            }
        }
    }
}

/// Optional standalone Companion HTTP/WS server listener when hosted on a dedicated port.
pub async fn spawn_companion_server(
    bind_interface: &str,
    port: u16,
    router: Router,
    mut shutdown_rx: watch::Receiver<bool>,
) -> Result<std::net::SocketAddr, String> {
    let listener = tokio::net::TcpListener::bind(format!("{bind_interface}:{port}"))
        .await
        .map_err(|e| format!("Companion bind {bind_interface}:{port} failed: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    tokio::spawn(async move {
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.changed().await;
            })
            .await;
    });
    Ok(addr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use showtimer_core::ShowPlan;

    #[test]
    fn companion_payload_serializes_to_json() {
        let engine = ShowEngine::new(ShowPlan::sample_live_event(1_700_000_000_000));
        let safety = SafetyController::new(true, true);
        let payload = build_companion_payload(&engine.snapshot(), &safety);
        let txt = encode_ws_text(&payload).expect("companion payload should serialize");
        assert!(txt.contains("companion_state"));
        assert!(txt.contains("show_title"));
    }

    #[test]
    fn encode_ws_text_errors_when_serialize_fails() {
        struct FailSerialize;
        impl Serialize for FailSerialize {
            fn serialize<S>(&self, _serializer: S) -> Result<S::Ok, S::Error>
            where
                S: serde::Serializer,
            {
                Err(serde::ser::Error::custom("forced serialization failure"))
            }
        }
        assert!(encode_ws_text(&FailSerialize).is_err());
    }
}
