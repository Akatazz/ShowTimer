use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use rosc::{OscMessage, OscPacket, OscType};
use showtimer_core::{EngineCommand, StageMessage, TimerSnapshot};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, watch};
use tracing::{debug, info, warn};

use crate::adapters::InboundControlAction;
use crate::config::{OscArgSpec, OscInputConfig, OscOutputTarget};
use crate::safety::{AuditDirection, AuditSeverity, SafetyController};
use crate::template::TemplateContext;

/// Decodes an incoming ShowTimer OSC message into a control action.
pub fn decode_osc_command(msg: &OscMessage, now_utc_ms: i64) -> Option<InboundControlAction> {
    let addr = msg.addr.trim();
    match addr {
        "/showtimer/start" => Some(InboundControlAction::Engine(EngineCommand::Start)),
        "/showtimer/pause" => Some(InboundControlAction::Engine(EngineCommand::Pause)),
        "/showtimer/resume" => Some(InboundControlAction::Engine(EngineCommand::Resume)),
        "/showtimer/toggle" => Some(InboundControlAction::Engine(
            EngineCommand::ToggleStartPause,
        )),
        "/showtimer/reset" | "/showtimer/reset/segment" => {
            Some(InboundControlAction::Engine(EngineCommand::ResetSegment))
        }
        "/showtimer/reset/show" => Some(InboundControlAction::Engine(EngineCommand::ResetShow)),
        "/showtimer/next" => Some(InboundControlAction::Engine(EngineCommand::NextSegment)),
        "/showtimer/prev" => Some(InboundControlAction::Engine(EngineCommand::PreviousSegment)),
        "/showtimer/jump/index" => {
            let idx = match msg.args.first()? {
                OscType::Int(v) if *v >= 0 => *v as usize,
                OscType::Float(v) if *v >= 0.0 => *v as usize,
                _ => return None,
            };
            Some(InboundControlAction::Engine(EngineCommand::JumpToIndex {
                index: idx,
            }))
        }
        "/showtimer/jump/cue" => {
            let cue = match msg.args.first()? {
                OscType::String(s) => s.clone(),
                OscType::Int(i) => i.to_string(),
                _ => return None,
            };
            Some(InboundControlAction::Engine(EngineCommand::JumpToCueId {
                cue_id: cue,
            }))
        }
        "/showtimer/adjust" => {
            let secs = match msg.args.first()? {
                OscType::Int(i) => *i as i64,
                OscType::Float(f) => f.round() as i64,
                _ => return None,
            };
            Some(InboundControlAction::Engine(
                EngineCommand::AdjustCurrentDuration {
                    delta_ms: secs * 1000,
                },
            ))
        }
        "/showtimer/message" => {
            let text = match msg.args.first() {
                Some(OscType::String(s)) => s.trim().to_string(),
                _ => String::new(),
            };
            if text.is_empty() {
                Some(InboundControlAction::Engine(
                    EngineCommand::ClearStageMessage,
                ))
            } else {
                Some(InboundControlAction::Engine(
                    EngineCommand::SetStageMessage {
                        message: StageMessage {
                            text,
                            urgent: false,
                            flash: true,
                            issued_at_utc_ms: now_utc_ms,
                            expires_at_utc_ms: None,
                        },
                    },
                ))
            }
        }
        "/showtimer/message/clear" => Some(InboundControlAction::Engine(
            EngineCommand::ClearStageMessage,
        )),
        "/showtimer/outputs/arm" => {
            let armed = osc_arg_to_bool(msg.args.first()).unwrap_or(false);
            Some(InboundControlAction::SetOutputsArmed(armed))
        }
        "/showtimer/outputs/test" => {
            let enabled = osc_arg_to_bool(msg.args.first()).unwrap_or(false);
            Some(InboundControlAction::SetTestMode(enabled))
        }
        "/showtimer/rehearsal" => {
            let enabled = osc_arg_to_bool(msg.args.first()).unwrap_or(false);
            Some(InboundControlAction::Engine(
                EngineCommand::SetRehearsalMode {
                    enabled,
                    speed_multiplier: 1.0,
                },
            ))
        }
        "/showtimer/panic" => Some(InboundControlAction::EmergencyReleaseAll),
        _ => None,
    }
}

fn osc_arg_to_bool(arg: Option<&OscType>) -> Option<bool> {
    match arg? {
        OscType::Bool(b) => Some(*b),
        OscType::Int(i) => Some(*i != 0),
        OscType::Float(f) => Some(*f != 0.0),
        _ => None,
    }
}

/// Binds an OSC UDP Input Server on the operator-chosen interface & port.
pub async fn spawn_osc_input_server(
    cfg: OscInputConfig,
    action_tx: mpsc::UnboundedSender<(String, InboundControlAction)>,
    safety: Arc<SafetyController>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> Result<SocketAddr, String> {
    let bind_ip: Ipv4Addr = cfg.bind_interface.parse().unwrap_or(Ipv4Addr::UNSPECIFIED);
    let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))
        .map_err(|e| format!("OSC socket create failed: {e}"))?;
    sock.set_reuse_address(true).ok();
    sock.set_nonblocking(true)
        .map_err(|e| format!("OSC nonblocking failed: {e}"))?;
    let bind_addr = SocketAddr::new(IpAddr::V4(bind_ip), cfg.port);
    sock.bind(&bind_addr.into())
        .map_err(|e| format!("OSC bind {bind_addr} failed: {e}"))?;

    let std_udp: std::net::UdpSocket = sock.into();
    let udp = UdpSocket::from_std(std_udp).map_err(|e| format!("OSC tokio udp error: {e}"))?;
    let local_addr = udp.local_addr().map_err(|e| e.to_string())?;
    info!("OSC Input Server listening on udp://{local_addr}");

    tokio::spawn(async move {
        let mut buf = [0u8; 4096];
        loop {
            tokio::select! {
                res = udp.recv_from(&mut buf) => {
                    match res {
                        Ok((len, peer)) => {
                            if let Ok((_, packet)) = rosc::decoder::decode_udp(&buf[..len]) {
                                process_osc_packet(packet, peer, &action_tx, &safety);
                            }
                        }
                        Err(e) => {
                            warn!("OSC recv error: {e}");
                        }
                    }
                }
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
            }
        }
    });

    Ok(local_addr)
}

fn process_osc_packet(
    packet: OscPacket,
    peer: SocketAddr,
    action_tx: &mpsc::UnboundedSender<(String, InboundControlAction)>,
    safety: &SafetyController,
) {
    let now_ms = chrono::Utc::now().timestamp_millis();
    match packet {
        OscPacket::Message(msg) => {
            if safety.is_probable_loopback("osc", &msg.addr, now_ms) {
                safety.log(
                    now_ms,
                    AuditDirection::Inbound,
                    "osc",
                    AuditSeverity::Blocked,
                    format!("Blocked loopback OSC message {} from {peer}", msg.addr),
                    None,
                );
                return;
            }
            if let Some(action) = decode_osc_command(&msg, now_ms) {
                let source = format!("osc:{peer} {}", msg.addr);
                let _ = action_tx.send((source, action));
            } else {
                debug!("Unhandled OSC address {} from {peer}", msg.addr);
            }
        }
        OscPacket::Bundle(bundle) => {
            for p in bundle.content {
                process_osc_packet(p, peer, action_tx, safety);
            }
        }
    }
}

/// Sends an outbound OSC message to a configured target with template variable expansion.
pub async fn send_osc_message(
    target: &OscOutputTarget,
    address_template: &str,
    args: &[OscArgSpec],
    ctx: &TemplateContext,
    safety: &SafetyController,
    now_utc_ms: i64,
) -> Result<String, String> {
    let addr = ctx.render(address_template);
    let osc_args: Vec<OscType> = args
        .iter()
        .map(|a| match a {
            OscArgSpec::Int(v) => OscType::Int(*v),
            OscArgSpec::Float(v) => OscType::Float(*v),
            OscArgSpec::String(s) => OscType::String(ctx.render(s)),
            OscArgSpec::Bool(b) => OscType::Bool(*b),
        })
        .collect();

    let packet = OscPacket::Message(OscMessage {
        addr: addr.clone(),
        args: osc_args,
    });
    let bytes = rosc::encoder::encode(&packet).map_err(|e| format!("OSC encode error: {e}"))?;

    let bind_ip: Ipv4Addr = target
        .bind_interface
        .parse()
        .unwrap_or(Ipv4Addr::UNSPECIFIED);
    let udp = UdpSocket::bind(SocketAddr::new(IpAddr::V4(bind_ip), 0))
        .await
        .map_err(|e| format!("OSC client bind failed: {e}"))?;
    let dest = format!("{}:{}", target.host, target.port);
    safety.record_outbound_fingerprint("osc", &addr, now_utc_ms);
    udp.send_to(&bytes, &dest)
        .await
        .map_err(|e| format!("OSC send to {dest} failed: {e}"))?;
    Ok(format!("OSC -> {dest} {addr}"))
}

/// Pushes two-way OSC state feedback bundle when OSC Feedback is enabled.
pub async fn send_osc_feedback(
    cfg: &OscInputConfig,
    snap: &TimerSnapshot,
    outputs_armed: bool,
) -> Result<(), String> {
    if !cfg.feedback_enabled {
        return Ok(());
    }
    let dest = format!("{}:{}", cfg.feedback_target_host, cfg.feedback_target_port);
    let udp = UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(|e| e.to_string())?;
    let messages = vec![
        OscMessage {
            addr: "/showtimer/state/remaining_sec".into(),
            args: vec![OscType::Int((snap.segment_remaining_ms / 1000) as i32)],
        },
        OscMessage {
            addr: "/showtimer/state/overtime_sec".into(),
            args: vec![OscType::Int((snap.segment_overtime_ms / 1000) as i32)],
        },
        OscMessage {
            addr: "/showtimer/state/visual".into(),
            args: vec![OscType::String(
                format!("{:?}", snap.visual_state).to_lowercase(),
            )],
        },
        OscMessage {
            addr: "/showtimer/state/title".into(),
            args: vec![OscType::String(
                snap.active_segment_title.clone().unwrap_or_default(),
            )],
        },
        OscMessage {
            addr: "/showtimer/state/outputs_armed".into(),
            args: vec![OscType::Int(if outputs_armed { 1 } else { 0 })],
        },
    ];
    for m in messages {
        if let Ok(bytes) = rosc::encoder::encode(&OscPacket::Message(m)) {
            let _ = udp.send_to(&bytes, &dest).await;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn osc_roundtrip_receives_and_decodes_commands() {
        let safety = Arc::new(SafetyController::new(true, true));
        let (tx, mut rx) = mpsc::unbounded_channel();
        let (sd_tx, sd_rx) = watch::channel(false);

        let cfg = OscInputConfig {
            enabled: true,
            bind_interface: "127.0.0.1".into(),
            port: 0,
            ..Default::default()
        };
        let bound = spawn_osc_input_server(cfg, tx, safety, sd_rx)
            .await
            .expect("bind osc");

        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let bytes = rosc::encoder::encode(&OscPacket::Message(OscMessage {
            addr: "/showtimer/jump/cue".into(),
            args: vec![OscType::String("3".into())],
        }))
        .unwrap();
        client.send_to(&bytes, bound).await.unwrap();

        let (src, act) = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(src.contains("/showtimer/jump/cue"));
        assert!(matches!(
            act,
            InboundControlAction::Engine(EngineCommand::JumpToCueId { ref cue_id }) if cue_id == "3"
        ));
        let _ = sd_tx.send(true);
    }
}
