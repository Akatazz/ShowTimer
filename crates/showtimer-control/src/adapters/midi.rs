use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use serde::{Deserialize, Serialize};
use showtimer_core::EngineCommand;
use tokio::sync::mpsc;
use tracing::{info, warn};

use crate::adapters::{InboundControlAction, parse_named_command};
use crate::config::{MidiInputConfig, MscCommand};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiDeviceInventory {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
}

pub fn list_midi_devices() -> MidiDeviceInventory {
    let inputs = MidiInput::new("showtimer-scan-in")
        .map(|mi| {
            mi.ports()
                .iter()
                .filter_map(|p| mi.port_name(p).ok())
                .collect()
        })
        .unwrap_or_default();

    let outputs = MidiOutput::new("showtimer-scan-out")
        .map(|mo| {
            mo.ports()
                .iter()
                .filter_map(|p| mo.port_name(p).ok())
                .collect()
        })
        .unwrap_or_default();

    MidiDeviceInventory { inputs, outputs }
}

/// Encodes a standard MIDI Show Control (MSC) Universal Real-Time SysEx packet:
/// `F0 7F <device_id> 02 <command_format> <command> [cue_number ASCII] F7`
pub fn encode_msc_sysex(
    device_id: u8,
    command_format: u8,
    command: MscCommand,
    cue_number: Option<&str>,
) -> Vec<u8> {
    let cmd_byte: u8 = match command {
        MscCommand::Go => 0x01,
        MscCommand::Stop => 0x02,
        MscCommand::Resume => 0x03,
        MscCommand::Reset => 0x0A,
        MscCommand::Fire => 0x0B,
    };
    let mut out = vec![
        0xF0,
        0x7F,
        device_id & 0x7F,
        0x02,
        command_format & 0x7F,
        cmd_byte,
    ];
    if let Some(cue) = cue_number.map(str::trim).filter(|c| !c.is_empty()) {
        for b in cue.bytes() {
            if b.is_ascii_digit() || b == b'.' {
                out.push(b);
            }
        }
    }
    out.push(0xF7);
    out
}

/// Decodes an incoming MIDI Show Control (MSC) SysEx message into an InboundControlAction.
pub fn decode_msc_sysex(bytes: &[u8], expected_device_id: u8) -> Option<InboundControlAction> {
    if bytes.len() < 7
        || bytes[0] != 0xF0
        || bytes[1] != 0x7F
        || bytes[3] != 0x02
        || *bytes.last()? != 0xF7
    {
        return None;
    }
    let dev = bytes[2];
    if expected_device_id != 0x7F && dev != 0x7F && dev != expected_device_id {
        return None;
    }
    let cmd = bytes[5];
    let payload = &bytes[6..bytes.len() - 1];
    let cue_str = payload
        .split(|&b| b == 0x00)
        .next()
        .map(|s| String::from_utf8_lossy(s).trim().to_string())
        .filter(|s| !s.is_empty());

    match cmd {
        0x01 => {
            if let Some(cue_id) = cue_str {
                Some(InboundControlAction::Engine(EngineCommand::JumpToCueId {
                    cue_id,
                }))
            } else {
                Some(InboundControlAction::Engine(EngineCommand::NextSegment))
            }
        }
        0x02 => Some(InboundControlAction::Engine(EngineCommand::Pause)),
        0x03 => Some(InboundControlAction::Engine(EngineCommand::Resume)),
        0x0A => Some(InboundControlAction::Engine(EngineCommand::ResetShow)),
        _ => None,
    }
}

pub struct ActiveMidiInput {
    _conn: MidiInputConnection<()>,
    pub port_name: String,
}

impl ActiveMidiInput {
    pub fn open(
        cfg: &MidiInputConfig,
        action_tx: mpsc::UnboundedSender<(String, InboundControlAction)>,
    ) -> Result<Self, String> {
        let mut midi_in = MidiInput::new("showtimer-in").map_err(|e| e.to_string())?;
        midi_in.ignore(Ignore::None);
        let ports = midi_in.ports();
        let target = if let Some(ref wanted) = cfg.port_name {
            ports
                .iter()
                .find(|p| midi_in.port_name(p).ok().as_deref() == Some(wanted.as_str()))
                .cloned()
                .ok_or_else(|| format!("MIDI Input port '{wanted}' not found"))?
        } else {
            ports
                .first()
                .cloned()
                .ok_or_else(|| "No MIDI Input devices available".to_string())?
        };
        let resolved_name = midi_in
            .port_name(&target)
            .unwrap_or_else(|_| "MIDI In".to_string());
        let accept_msc = cfg.accept_msc;
        let msc_dev = cfg.msc_device_id;
        let bindings = cfg.bindings.clone();

        let conn = midi_in
            .connect(
                &target,
                "showtimer-midi-in",
                move |_stamp, message, _| {
                    let now_ms = chrono::Utc::now().timestamp_millis();
                    if accept_msc && message.first() == Some(&0xF0) {
                        if let Some(act) = decode_msc_sysex(message, msc_dev) {
                            let _ = action_tx.send(("midi:msc".into(), act));
                        }
                        return;
                    }
                    if message.len() >= 3 {
                        let status = message[0] & 0xF0;
                        let channel = (message[0] & 0x0F) + 1;
                        let d1 = message[1];
                        let d2 = message[2];
                        let is_note_on = status == 0x90 && d2 > 0;
                        let is_cc = status == 0xB0 && d2 >= 64;
                        for b in &bindings {
                            if b.channel == channel
                                && b.note_or_cc == d1
                                && ((b.is_cc && is_cc) || (!b.is_cc && is_note_on))
                                && let Some(act) = parse_named_command(
                                    &b.command_name,
                                    b.argument.as_deref(),
                                    now_ms,
                                )
                            {
                                let _ = action_tx.send((format!("midi:ch{channel}#{d1}"), act));
                            }
                        }
                    }
                },
                (),
            )
            .map_err(|e| format!("Failed to open MIDI Input '{resolved_name}': {e}"))?;

        info!("Opened MIDI Input port: {resolved_name}");
        Ok(Self {
            _conn: conn,
            port_name: resolved_name,
        })
    }
}

pub struct ActiveMidiOutput {
    conn: MidiOutputConnection,
    pub port_name: String,
}

impl ActiveMidiOutput {
    pub fn open(port_name: Option<&str>) -> Result<Self, String> {
        let midi_out = MidiOutput::new("showtimer-out").map_err(|e| e.to_string())?;
        let ports = midi_out.ports();
        let target = if let Some(wanted) = port_name {
            ports
                .iter()
                .find(|p| midi_out.port_name(p).ok().as_deref() == Some(wanted))
                .cloned()
                .ok_or_else(|| format!("MIDI Output port '{wanted}' not found"))?
        } else {
            ports
                .first()
                .cloned()
                .ok_or_else(|| "No MIDI Output devices available".to_string())?
        };
        let resolved_name = midi_out
            .port_name(&target)
            .unwrap_or_else(|_| "MIDI Out".to_string());
        let conn = midi_out
            .connect(&target, "showtimer-midi-out")
            .map_err(|e| format!("Failed to open MIDI Output '{resolved_name}': {e}"))?;
        info!("Opened MIDI Output port: {resolved_name}");
        Ok(Self {
            conn,
            port_name: resolved_name,
        })
    }

    pub fn send_raw(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.conn.send(bytes).map_err(|e| {
            warn!("MIDI send error: {e}");
            e.to_string()
        })
    }

    pub fn send_note_on(&mut self, channel: u8, note: u8, velocity: u8) -> Result<(), String> {
        let ch = channel.clamp(1, 16) - 1;
        self.send_raw(&[0x90 | ch, note & 0x7F, velocity & 0x7F])
    }

    pub fn send_note_off(&mut self, channel: u8, note: u8) -> Result<(), String> {
        let ch = channel.clamp(1, 16) - 1;
        self.send_raw(&[0x80 | ch, note & 0x7F, 0])
    }

    pub fn send_cc(&mut self, channel: u8, controller: u8, value: u8) -> Result<(), String> {
        let ch = channel.clamp(1, 16) - 1;
        self.send_raw(&[0xB0 | ch, controller & 0x7F, value & 0x7F])
    }

    pub fn send_program_change(&mut self, channel: u8, program: u8) -> Result<(), String> {
        let ch = channel.clamp(1, 16) - 1;
        self.send_raw(&[0xC0 | ch, program & 0x7F])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_msc_sysex() {
        let pkt = encode_msc_sysex(0x7F, 0x01, MscCommand::Go, Some("12.5"));
        assert_eq!(pkt[0], 0xF0);
        assert_eq!(*pkt.last().unwrap(), 0xF7);
        let decoded = decode_msc_sysex(&pkt, 0x01).expect("decode MSC");
        assert!(matches!(
            decoded,
            InboundControlAction::Engine(EngineCommand::JumpToCueId { ref cue_id }) if cue_id == "12.5"
        ));
    }
}
