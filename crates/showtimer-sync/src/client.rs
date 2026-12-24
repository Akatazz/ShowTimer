use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use showtimer_core::{EngineCommand, ShowEngine, TimerSnapshot};
use tokio::sync::{RwLock, mpsc, watch};
use tokio_tungstenite::tungstenite::Message;
use tracing::{debug, info, warn};
use uuid::Uuid;

use crate::clock_sync::ClockOffsetTracker;
use crate::protocol::{ClientRole, RemoteCuePatch, SyncWireMessage};

/// Follower / Hot-Standby WebSocket sync client with auto-reconnect, clock-offset tracking,
/// and bidirectional remote cue updates.
pub struct FollowerSyncClient {
    connected: Arc<AtomicBool>,
    clock_offset_ms: Arc<AtomicI64>,
    rtt_ms: Arc<AtomicI64>,
    latest_remote_snapshot: Arc<RwLock<Option<TimerSnapshot>>>,
    last_error: Arc<RwLock<Option<String>>>,
    outbound_tx: mpsc::UnboundedSender<SyncWireMessage>,
    shutdown_tx: watch::Sender<bool>,
}

impl FollowerSyncClient {
    pub fn connect(
        leader_ws_url: String,
        device_name: String,
        requested_role: ClientRole,
        auth_token: Option<String>,
        local_engine: Arc<ShowEngine>,
    ) -> Self {
        let connected = Arc::new(AtomicBool::new(false));
        let clock_offset_ms = Arc::new(AtomicI64::new(0));
        let rtt_ms = Arc::new(AtomicI64::new(0));
        let latest_remote_snapshot = Arc::new(RwLock::new(None));
        let last_error = Arc::new(RwLock::new(None));
        let (outbound_tx, mut outbound_rx) = mpsc::unbounded_channel::<SyncWireMessage>();
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

        let conn_bg = connected.clone();
        let offset_bg = clock_offset_ms.clone();
        let rtt_bg = rtt_ms.clone();
        let snap_bg = latest_remote_snapshot.clone();
        let err_bg = last_error.clone();
        let client_id = Uuid::new_v4().to_string();

        tokio::spawn(async move {
            let mut backoff_ms = 500u64;
            let ping_seq = AtomicU64::new(1);
            let mut tracker = ClockOffsetTracker::new(8);

            loop {
                if *shutdown_rx.borrow() {
                    break;
                }
                match tokio_tungstenite::connect_async(&leader_ws_url).await {
                    Ok((ws_stream, _)) => {
                        info!("Connected to ShowTimer Leader at {leader_ws_url}");
                        backoff_ms = 500;
                        conn_bg.store(true, Ordering::SeqCst);
                        *err_bg.write().await = None;

                        let (mut ws_tx, mut ws_rx) = ws_stream.split();

                        // Authenticate with Hello
                        let hello = SyncWireMessage::Hello {
                            client_id: client_id.clone(),
                            device_name: device_name.clone(),
                            requested_role,
                            auth_token: auth_token.clone(),
                        };
                        let hello_sent = match serde_json::to_string(&hello) {
                            Ok(txt) => ws_tx.send(Message::Text(txt.into())).await.is_ok(),
                            Err(err) => {
                                warn!("sync hello serialize failed: {err}");
                                false
                            }
                        };
                        if !hello_sent {
                            conn_bg.store(false, Ordering::SeqCst);
                            continue;
                        }

                        let mut ping_timer = tokio::time::interval(Duration::from_secs(3));

                        loop {
                            tokio::select! {
                                _ = ping_timer.tick() => {
                                    let seq = ping_seq.fetch_add(1, Ordering::Relaxed);
                                    let ping = SyncWireMessage::ClockPing {
                                        seq,
                                        client_send_ms: local_engine.clock().wall_utc_ms(),
                                    };
                                    match serde_json::to_string(&ping) {
                                        Ok(txt) => {
                                            if ws_tx.send(Message::Text(txt.into())).await.is_err() {
                                                break;
                                            }
                                        }
                                        Err(err) => {
                                            warn!("sync ping serialize failed: {err}");
                                            break;
                                        }
                                    }
                                }
                                Some(out_msg) = outbound_rx.recv() => {
                                    match serde_json::to_string(&out_msg) {
                                        Ok(txt) => {
                                            if ws_tx.send(Message::Text(txt.into())).await.is_err() {
                                                break;
                                            }
                                        }
                                        Err(err) => {
                                            warn!("sync outbound serialize failed: {err}");
                                            break;
                                        }
                                    }
                                }
                                incoming = ws_rx.next() => {
                                    let Some(Ok(msg)) = incoming else {
                                        break;
                                    };
                                    if let Message::Text(raw) = msg {
                                        match serde_json::from_str::<SyncWireMessage>(&raw) {
                                            Ok(SyncWireMessage::Welcome { show, snapshot, .. }) => {
                                                local_engine.update_show_live(show);
                                                *snap_bg.write().await = Some(snapshot);
                                            }
                                            Ok(SyncWireMessage::ShowPlanUpdated { show }) => {
                                                local_engine.update_show_live(show);
                                            }
                                            Ok(SyncWireMessage::SnapshotBroadcast { snapshot, .. }) => {
                                                *snap_bg.write().await = Some(snapshot);
                                            }
                                            Ok(SyncWireMessage::ClockPong {
                                                client_send_ms,
                                                server_recv_ms,
                                                server_send_ms,
                                                ..
                                            }) => {
                                                let t3 = local_engine.clock().wall_utc_ms();
                                                tracker.record(client_send_ms, server_recv_ms, server_send_ms, t3);
                                                offset_bg.store(tracker.offset_ms(), Ordering::SeqCst);
                                                rtt_bg.store(tracker.rtt_ms(), Ordering::SeqCst);
                                            }
                                            Ok(SyncWireMessage::Error { message, .. }) => {
                                                *err_bg.write().await = Some(message);
                                            }
                                            Ok(_) => {}
                                            Err(e) => debug!("Sync client parse skip: {e}"),
                                        }
                                    } else if matches!(msg, Message::Close(_)) {
                                        break;
                                    }
                                }
                                _ = shutdown_rx.changed() => {
                                    if *shutdown_rx.borrow() {
                                        let _ = ws_tx.close().await;
                                        conn_bg.store(false, Ordering::SeqCst);
                                        return;
                                    }
                                }
                            }
                        }

                        conn_bg.store(false, Ordering::SeqCst);
                        warn!(
                            "Lost connection to Leader {leader_ws_url}; holding local clock & reconnecting..."
                        );
                    }
                    Err(e) => {
                        conn_bg.store(false, Ordering::SeqCst);
                        *err_bg.write().await = Some(e.to_string());
                    }
                }

                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(backoff_ms)) => {}
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                }
                backoff_ms = (backoff_ms * 2).min(5_000);
            }
        });

        Self {
            connected,
            clock_offset_ms,
            rtt_ms,
            latest_remote_snapshot,
            last_error,
            outbound_tx,
            shutdown_tx,
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::SeqCst)
    }

    pub fn clock_offset_ms(&self) -> i64 {
        self.clock_offset_ms.load(Ordering::SeqCst)
    }

    pub fn rtt_ms(&self) -> i64 {
        self.rtt_ms.load(Ordering::SeqCst)
    }

    pub async fn latest_snapshot(&self) -> Option<TimerSnapshot> {
        self.latest_remote_snapshot.read().await.clone()
    }

    pub async fn last_error(&self) -> Option<String> {
        self.last_error.read().await.clone()
    }

    pub fn send_remote_command(&self, command: EngineCommand) {
        let _ = self
            .outbound_tx
            .send(SyncWireMessage::RemoteCommand { command });
    }

    pub fn send_remote_cue_update(&self, patch: RemoteCuePatch) {
        let _ = self
            .outbound_tx
            .send(SyncWireMessage::RemoteCueUpdate { patch });
    }

    pub fn disconnect(&self) {
        let _ = self.shutdown_tx.send(true);
    }
}

impl Drop for FollowerSyncClient {
    fn drop(&mut self) {
        self.disconnect();
    }
}
