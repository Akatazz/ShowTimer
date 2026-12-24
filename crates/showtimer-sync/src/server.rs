use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use showtimer_core::{EngineCommand, ShowEngine, ShowPlan, TimerSnapshot};
use tokio::sync::{broadcast, watch};
use tower_http::cors::{Any, CorsLayer};
use tracing::{debug, info, warn};
use uuid::Uuid;

use crate::protocol::{ClientRole, RemoteCuePatch, SyncConfig, SyncWireMessage};

#[derive(Clone)]
struct ServerState {
    server_id: String,
    engine: Arc<ShowEngine>,
    config: SyncConfig,
    connected_clients: Arc<AtomicUsize>,
    outbound_tx: broadcast::Sender<String>,
    stage_dist_dir: Option<PathBuf>,
}

pub struct RunningSyncServer {
    pub bound_addr: SocketAddr,
    pub connected_clients: Arc<AtomicUsize>,
    shutdown_tx: watch::Sender<bool>,
}

impl RunningSyncServer {
    pub fn connected_count(&self) -> usize {
        self.connected_clients.load(Ordering::Relaxed)
    }

    pub fn shutdown(&self) {
        let _ = self.shutdown_tx.send(true);
    }
}

impl Drop for RunningSyncServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub async fn start_sync_server(
    engine: Arc<ShowEngine>,
    config: SyncConfig,
    stage_dist_dir: Option<PathBuf>,
    extra_routes: Option<Router>,
) -> std::io::Result<RunningSyncServer> {
    let (outbound_tx, _) = broadcast::channel::<String>(256);
    let connected_clients = Arc::new(AtomicUsize::new(0));
    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

    let state = ServerState {
        server_id: Uuid::new_v4().to_string(),
        engine: engine.clone(),
        config: config.clone(),
        connected_clients: connected_clients.clone(),
        outbound_tx: outbound_tx.clone(),
        stage_dist_dir,
    };

    // Background 10Hz snapshot publisher so every WebSocket client stays tightly synced.
    let engine_pub = engine.clone();
    let tx_pub = outbound_tx.clone();
    let mut pub_shutdown = shutdown_tx.subscribe();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(100));
        loop {
            tokio::select! {
                _ = interval.tick() => {
                    if tx_pub.receiver_count() == 0 {
                        continue;
                    }
                    let snap = engine_pub.snapshot();
                    let server_utc_ms = engine_pub.clock().wall_utc_ms();
                    let msg = SyncWireMessage::SnapshotBroadcast {
                        snapshot: snap,
                        server_utc_ms,
                    };
                    if let Ok(text) = serde_json::to_string(&msg) {
                        let _ = tx_pub.send(text);
                    }
                }
                _ = pub_shutdown.changed() => {
                    if *pub_shutdown.borrow() {
                        break;
                    }
                }
            }
        }
    });

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let mut app = Router::new()
        .route("/health", get(health_handler))
        .route("/api/v1/snapshot", get(snapshot_handler))
        .route("/api/v1/show", get(show_handler))
        .route("/api/v1/command", post(command_handler))
        .route("/api/v1/cue-update", post(cue_update_handler))
        .route("/ws/sync", get(ws_sync_handler))
        .route("/stage", get(stage_index_handler))
        .route("/stage/", get(stage_index_handler))
        .route("/stage/{*path}", get(stage_asset_handler))
        .route("/assets/{*path}", get(stage_root_asset_handler))
        .with_state(state)
        .layer(cors);

    if let Some(extra) = extra_routes {
        app = app.merge(extra);
    }

    let bind_str = format!("{}:{}", config.bind_interface, config.port);
    let listener = tokio::net::TcpListener::bind(&bind_str).await?;
    let bound_addr = listener.local_addr()?;
    info!("ShowTimer Sync & Stage Display server listening on http://{bound_addr}");

    tokio::spawn(async move {
        let serve = axum::serve(listener, app).with_graceful_shutdown(async move {
            let _ = shutdown_rx.changed().await;
        });
        if let Err(e) = serve.await {
            warn!("ShowTimer sync server exited with error: {e}");
        }
    });

    Ok(RunningSyncServer {
        bound_addr,
        connected_clients,
        shutdown_tx,
    })
}

fn check_http_auth(headers: &HeaderMap, expected: &Option<String>) -> bool {
    let Some(token) = expected.as_deref().filter(|t| !t.is_empty()) else {
        return true;
    };
    headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(|provided| provided == token)
        .unwrap_or(false)
}

async fn health_handler() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok", "service": "showtimer-sync" }))
}

async fn snapshot_handler(State(state): State<ServerState>) -> Json<TimerSnapshot> {
    Json(state.engine.snapshot())
}

async fn show_handler(State(state): State<ServerState>) -> Json<ShowPlan> {
    Json(state.engine.current_show())
}

async fn command_handler(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(cmd): Json<EngineCommand>,
) -> Response {
    if !check_http_auth(&headers, &state.config.auth_token) {
        return (StatusCode::UNAUTHORIZED, "Invalid bearer token").into_response();
    }
    match state.engine.execute(cmd) {
        Ok(snap) => {
            let msg = SyncWireMessage::SnapshotBroadcast {
                snapshot: snap.clone(),
                server_utc_ms: state.engine.clock().wall_utc_ms(),
            };
            if let Ok(txt) = serde_json::to_string(&msg) {
                let _ = state.outbound_tx.send(txt);
            }
            (StatusCode::OK, Json(snap)).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

async fn cue_update_handler(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Json(patch): Json<RemoteCuePatch>,
) -> Response {
    if !check_http_auth(&headers, &state.config.auth_token) {
        return (StatusCode::UNAUTHORIZED, "Invalid bearer token").into_response();
    }
    match apply_cue_patch(&state, patch) {
        Ok(show) => (StatusCode::OK, Json(show)).into_response(),
        Err(msg) => (StatusCode::NOT_FOUND, msg).into_response(),
    }
}

fn apply_cue_patch(state: &ServerState, patch: RemoteCuePatch) -> Result<ShowPlan, String> {
    let mut show = state.engine.current_show();
    let Some(seg) = show.segments.iter_mut().find(|s| s.id == patch.segment_id) else {
        return Err(format!("segment {} not found", patch.segment_id));
    };
    if let Some(title) = patch.title {
        seg.title = title;
    }
    if let Some(speaker) = patch.speaker {
        seg.speaker = speaker;
    }
    if let Some(notes) = patch.notes {
        seg.notes = notes;
    }
    if let Some(dur) = patch.planned_duration_ms {
        seg.planned_duration_ms = dur.max(0);
    }
    show.updated_at_utc_ms = state.engine.clock().wall_utc_ms();
    let snap = state.engine.update_show_live(show.clone());

    if let Ok(txt) = serde_json::to_string(&SyncWireMessage::ShowPlanUpdated { show: show.clone() })
    {
        let _ = state.outbound_tx.send(txt);
    }
    if let Ok(txt) = serde_json::to_string(&SyncWireMessage::SnapshotBroadcast {
        snapshot: snap,
        server_utc_ms: state.engine.clock().wall_utc_ms(),
    }) {
        let _ = state.outbound_tx.send(txt);
    }
    Ok(show)
}

async fn ws_sync_handler(
    ws: WebSocketUpgrade,
    State(state): State<ServerState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws_client(socket, state))
}

async fn handle_ws_client(socket: WebSocket, state: ServerState) {
    state.connected_clients.fetch_add(1, Ordering::Relaxed);
    let (mut sender, mut receiver) = socket.split();
    let mut rx_broadcast = state.outbound_tx.subscribe();
    let mut client_role = state.config.default_ws_role;

    // Immediately send Welcome snapshot so passive Stage Displays render without waiting.
    let welcome = SyncWireMessage::Welcome {
        server_id: state.server_id.clone(),
        assigned_role: client_role,
        server_utc_ms: state.engine.clock().wall_utc_ms(),
        show: state.engine.current_show(),
        snapshot: state.engine.snapshot(),
    };
    if let Ok(txt) = serde_json::to_string(&welcome) {
        let _ = sender.send(Message::Text(txt.into())).await;
    }

    loop {
        tokio::select! {
            broadcast_msg = rx_broadcast.recv() => {
                match broadcast_msg {
                    Ok(txt) => {
                        if sender.send(Message::Text(txt.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = receiver.next() => {
                let Some(Ok(msg)) = incoming else {
                    break;
                };
                let Message::Text(raw) = msg else {
                    if matches!(msg, Message::Close(_)) {
                        break;
                    }
                    continue;
                };
                let parsed: Result<SyncWireMessage, _> = serde_json::from_str(&raw);
                match parsed {
                    Ok(SyncWireMessage::Hello { requested_role, auth_token, device_name, .. }) => {
                        let token_ok = match state.config.auth_token.as_deref().filter(|t| !t.is_empty()) {
                            None => true,
                            Some(expected) => auth_token.as_deref() == Some(expected),
                        };
                        client_role = if token_ok {
                            requested_role
                        } else {
                            ClientRole::Viewer
                        };
                        debug!("Sync client '{device_name}' authenticated as {client_role:?}");
                        let reply = SyncWireMessage::Welcome {
                            server_id: state.server_id.clone(),
                            assigned_role: client_role,
                            server_utc_ms: state.engine.clock().wall_utc_ms(),
                            show: state.engine.current_show(),
                            snapshot: state.engine.snapshot(),
                        };
                        if let Ok(txt) = serde_json::to_string(&reply) {
                            let _ = sender.send(Message::Text(txt.into())).await;
                        }
                    }
                    Ok(SyncWireMessage::ClockPing { seq, client_send_ms }) => {
                        let recv_ms = state.engine.clock().wall_utc_ms();
                        let pong = SyncWireMessage::ClockPong {
                            seq,
                            client_send_ms,
                            server_recv_ms: recv_ms,
                            server_send_ms: state.engine.clock().wall_utc_ms(),
                        };
                        if let Ok(txt) = serde_json::to_string(&pong) {
                            let _ = sender.send(Message::Text(txt.into())).await;
                        }
                    }
                    Ok(SyncWireMessage::RemoteCommand { command }) => {
                        if client_role < ClientRole::Operator {
                            let err = SyncWireMessage::Error {
                                code: "forbidden".into(),
                                message: "Operator role required for transport commands".into(),
                            };
                            if let Ok(txt) = serde_json::to_string(&err) {
                                let _ = sender.send(Message::Text(txt.into())).await;
                            }
                            continue;
                        }
                        if let Ok(snap) = state.engine.execute(command) {
                            let bcast = SyncWireMessage::SnapshotBroadcast {
                                snapshot: snap,
                                server_utc_ms: state.engine.clock().wall_utc_ms(),
                            };
                            if let Ok(txt) = serde_json::to_string(&bcast) {
                                let _ = state.outbound_tx.send(txt);
                            }
                        }
                    }
                    Ok(SyncWireMessage::RemoteCueUpdate { patch }) => {
                        if client_role < ClientRole::Producer {
                            let err = SyncWireMessage::Error {
                                code: "forbidden".into(),
                                message: "Producer or Operator role required for cue edits".into(),
                            };
                            if let Ok(txt) = serde_json::to_string(&err) {
                                let _ = sender.send(Message::Text(txt.into())).await;
                            }
                            continue;
                        }
                        let _ = apply_cue_patch(&state, patch);
                    }
                    Ok(SyncWireMessage::StageMessageCommand { message }) => {
                        if client_role < ClientRole::Producer {
                            let err = SyncWireMessage::Error {
                                code: "forbidden".into(),
                                message: "Producer or Operator role required for stage messages".into(),
                            };
                            if let Ok(txt) = serde_json::to_string(&err) {
                                let _ = sender.send(Message::Text(txt.into())).await;
                            }
                            continue;
                        }
                        let cmd = match message {
                            Some(m) => EngineCommand::SetStageMessage { message: m },
                            None => EngineCommand::ClearStageMessage,
                        };
                        let _ = state.engine.execute(cmd);
                    }
                    Ok(_) => {}
                    Err(e) => {
                        debug!("Ignoring malformed WS sync message: {e}");
                    }
                }
            }
        }
    }

    state.connected_clients.fetch_sub(1, Ordering::Relaxed);
}

async fn stage_index_handler(State(state): State<ServerState>) -> Response {
    if let Some(ref dist) = state.stage_dist_dir {
        let index_path = dist.join("index.html");
        if let Ok(html) = tokio::fs::read_to_string(&index_path).await {
            return Html(html).into_response();
        }
    }
    Html(FALLBACK_STAGE_HTML).into_response()
}

async fn stage_asset_handler(
    State(state): State<ServerState>,
    Path(path): Path<String>,
) -> Response {
    serve_dist_file(&state.stage_dist_dir, &path).await
}

async fn stage_root_asset_handler(
    State(state): State<ServerState>,
    Path(path): Path<String>,
) -> Response {
    serve_dist_file(&state.stage_dist_dir, &format!("assets/{path}")).await
}

async fn serve_dist_file(dist_dir: &Option<PathBuf>, rel_path: &str) -> Response {
    let Some(dist) = dist_dir else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if rel_path.contains("..") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let full = dist.join(rel_path);
    match tokio::fs::read(&full).await {
        Ok(bytes) => {
            let content_type = if rel_path.ends_with(".js") {
                "application/javascript; charset=utf-8"
            } else if rel_path.ends_with(".css") {
                "text/css; charset=utf-8"
            } else if rel_path.ends_with(".svg") {
                "image/svg+xml"
            } else if rel_path.ends_with(".html") {
                "text/html; charset=utf-8"
            } else {
                "application/octet-stream"
            };
            ([(axum::http::header::CONTENT_TYPE, content_type)], bytes).into_response()
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Zero-dependency built-in high-contrast Stage Display fallback served whenever the compiled
/// `web/ui/dist` folder is not bundled alongside the binary (works on any LAN tablet/browser).
const FALLBACK_STAGE_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>ShowTimer — Stage Display</title>
<style>
  :root { color-scheme: dark; --bg: #070a0f; --fg: #f8fafc; --accent: #22c55e; }
  * { box-sizing: border-box; }
  body { margin: 0; background: var(--bg); color: var(--fg); font-family: system-ui, -apple-system, Segoe UI, sans-serif;
         height: 100vh; display: flex; flex-direction: column; justify-content: space-between; padding: 3vmin 4vmin; overflow: hidden; }
  .top { display: flex; justify-content: space-between; align-items: center; font-size: 3vmin; opacity: .9; }
  .badge { padding: .6vmin 1.6vmin; border-radius: 999px; font-weight: 700; border: 2px solid var(--accent); color: var(--accent); text-transform: uppercase; letter-spacing: .06em; }
  .clock { font-variant-numeric: tabular-nums; font-weight: 800; font-size: clamp(4rem, 23vmin, 18rem); text-align: center; line-height: 1; letter-spacing: -.03em; }
  .title { text-align: center; font-size: clamp(1.5rem, 5vmin, 4rem); font-weight: 700; margin-top: 1vmin; }
  .msg { background: #facc15; color: #09090b; padding: 2vmin 3vmin; border-radius: 1.5vmin; font-size: 4.5vmin; font-weight: 800; text-align: center; display: none; }
  .bar-wrap { height: 2.2vmin; background: #1e293b; border-radius: 999px; overflow: hidden; }
  .bar { height: 100%; width: 0%; background: var(--accent); transition: width 120ms linear; }
  .bottom { display: flex; justify-content: space-between; font-size: 2.8vmin; opacity: .85; font-variant-numeric: tabular-nums; }
  body.near_end { --accent: #f59e0b; }
  body.wrap { --accent: #f97316; }
  body.overtime { --accent: #ef4444; --bg: #220508; }
</style>
</head>
<body>
  <div class="top">
    <div id="showTitle">ShowTimer Stage Display</div>
    <div class="badge" id="stateBadge">ON TRACK</div>
    <div id="wallClock">--:--:--</div>
  </div>
  <div>
    <div class="msg" id="stageMsg"></div>
    <div class="clock" id="countdown">00:00</div>
    <div class="title" id="segTitle">Waiting for connection…</div>
  </div>
  <div>
    <div class="bar-wrap"><div class="bar" id="bar"></div></div>
    <div class="bottom" style="margin-top:1.5vmin">
      <div id="nextUp">Next: —</div>
      <div id="variance">Schedule: On Track</div>
    </div>
  </div>
<script>
  const fmt = (ms) => {
    const neg = ms < 0; const s = Math.floor(Math.abs(ms) / 1000);
    const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), sec = s % 60;
    const p = (n) => String(n).padStart(2, '0');
    return (neg ? '+' : '') + (h > 0 ? `${p(h)}:${p(m)}:${p(sec)}` : `${p(m)}:${p(sec)}`);
  };
  let lastState = '';
  function connect() {
    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
    const ws = new WebSocket(`${proto}//${location.host}/ws/sync`);
    ws.onmessage = (ev) => {
      const msg = JSON.parse(ev.data);
      const snap = msg.snapshot;
      if (!snap) return;
      document.body.className = snap.visual_state;
      document.getElementById('showTitle').textContent = snap.show_title;
      document.getElementById('stateBadge').textContent = snap.visual_state.replace('_', ' ');
      document.getElementById('countdown').textContent = snap.segment_overtime_ms > 0 ? `+${fmt(snap.segment_overtime_ms)}` : fmt(snap.segment_remaining_ms);
      document.getElementById('segTitle').textContent = snap.active_segment_title || 'Ready';
      document.getElementById('nextUp').textContent = snap.next_segment_title ? `Next: ${snap.next_segment_title}` : 'End of Show';
      document.getElementById('bar').style.width = `${Math.round((snap.progress_ratio || 0) * 100)}%`;
      const v = snap.schedule_variance_ms || 0;
      document.getElementById('variance').textContent = Math.abs(v) < 1000 ? 'On Schedule' : (v > 0 ? `Behind +${fmt(v)}` : `Ahead -${fmt(-v)}`);
      const msgEl = document.getElementById('stageMsg');
      if (snap.active_stage_message && snap.active_stage_message.text) {
        msgEl.textContent = snap.active_stage_message.text;
        msgEl.style.display = 'block';
      } else {
        msgEl.style.display = 'none';
      }
      if (snap.visual_state !== lastState && navigator.vibrate && snap.visual_state !== 'on_track') {
        navigator.vibrate(snap.visual_state === 'overtime' ? [200, 100, 200] : [140]);
      }
      lastState = snap.visual_state;
    };
    ws.onclose = () => setTimeout(connect, 1500);
  }
  setInterval(() => { document.getElementById('wallClock').textContent = new Date().toLocaleTimeString([], { hour12: false }); }, 500);
  connect();
</script>
</body>
</html>
"#;
