pub mod companion;
pub mod gpio_relay;
pub mod http_webhook;
pub mod midi;
pub mod osc;
pub mod tcp_udp;

use showtimer_core::{EngineCommand, StageMessage};

/// Parses a normalized control command name + optional argument (used by OSC, Companion,
/// MIDI bindings, TCP/UDP rules, and GPI inputs) into an EngineCommand or ControlCommand.
#[derive(Debug, Clone)]
pub enum InboundControlAction {
    Engine(EngineCommand),
    SetOutputsArmed(bool),
    SetTestMode(bool),
    EmergencyReleaseAll,
}

pub fn parse_named_command(
    name: &str,
    arg: Option<&str>,
    now_utc_ms: i64,
) -> Option<InboundControlAction> {
    let lower = name.trim().to_ascii_lowercase();
    match lower.as_str() {
        "start" | "go" => Some(InboundControlAction::Engine(EngineCommand::Start)),
        "pause" | "stop" => Some(InboundControlAction::Engine(EngineCommand::Pause)),
        "resume" => Some(InboundControlAction::Engine(EngineCommand::Resume)),
        "toggle" | "toggle_start_pause" => Some(InboundControlAction::Engine(
            EngineCommand::ToggleStartPause,
        )),
        "reset" | "reset_segment" => {
            Some(InboundControlAction::Engine(EngineCommand::ResetSegment))
        }
        "reset_show" => Some(InboundControlAction::Engine(EngineCommand::ResetShow)),
        "next" | "skip" => Some(InboundControlAction::Engine(EngineCommand::NextSegment)),
        "prev" | "previous" => Some(InboundControlAction::Engine(EngineCommand::PreviousSegment)),
        "jump_cue" => {
            let cue = arg?.trim().to_string();
            if cue.is_empty() {
                return None;
            }
            Some(InboundControlAction::Engine(EngineCommand::JumpToCueId {
                cue_id: cue,
            }))
        }
        "jump_index" => {
            let idx = arg?.trim().parse::<usize>().ok()?;
            Some(InboundControlAction::Engine(EngineCommand::JumpToIndex {
                index: idx,
            }))
        }
        "adjust" | "adjust_sec" => {
            let secs = arg?.trim().parse::<i64>().ok()?;
            Some(InboundControlAction::Engine(
                EngineCommand::AdjustCurrentDuration {
                    delta_ms: secs * 1000,
                },
            ))
        }
        "message" => {
            let text = arg?.trim().to_string();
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
        "message_clear" | "clear_message" => Some(InboundControlAction::Engine(
            EngineCommand::ClearStageMessage,
        )),
        "rehearsal_on" => Some(InboundControlAction::Engine(
            EngineCommand::SetRehearsalMode {
                enabled: true,
                speed_multiplier: 1.0,
            },
        )),
        "rehearsal_off" => Some(InboundControlAction::Engine(
            EngineCommand::SetRehearsalMode {
                enabled: false,
                speed_multiplier: 1.0,
            },
        )),
        "outputs_arm" => Some(InboundControlAction::SetOutputsArmed(true)),
        "outputs_disarm" => Some(InboundControlAction::SetOutputsArmed(false)),
        "test_mode_on" => Some(InboundControlAction::SetTestMode(true)),
        "test_mode_off" => Some(InboundControlAction::SetTestMode(false)),
        "panic" | "emergency_release" => Some(InboundControlAction::EmergencyReleaseAll),
        _ => None,
    }
}
