use std::io::Write;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch};
use tracing::{info, warn};

use crate::adapters::{InboundControlAction, parse_named_command};
use crate::config::{GpiInputConfig, RelayActionMode, RelayDriverKind, RelayOutputTarget};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerialPortSummary {
    pub name: String,
    pub description: String,
}

pub fn list_serial_ports() -> Vec<SerialPortSummary> {
    serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            let desc = match p.port_type {
                serialport::SerialPortType::UsbPort(u) => u
                    .product
                    .or(u.manufacturer)
                    .unwrap_or_else(|| "USB Serial".into()),
                serialport::SerialPortType::BluetoothPort => "Bluetooth Serial".into(),
                serialport::SerialPortType::PciPort => "PCI Serial".into(),
                serialport::SerialPortType::Unknown => "Serial Port".into(),
            };
            SerialPortSummary {
                name: p.port_name,
                description: desc,
            }
        })
        .collect()
}

/// Encodes serial relay command bytes for common USB relay hardware protocols.
pub fn encode_serial_relay_command(
    driver: &RelayDriverKind,
    channel: u8,
    turn_on: bool,
) -> Option<Vec<u8>> {
    match driver {
        RelayDriverKind::SerialKmTronic { .. } => {
            // KMTronic USB Relay protocol: [0xFF, channel (1..=8), 0x01 (on) | 0x00 (off)]
            Some(vec![
                0xFF,
                channel.clamp(1, 8),
                if turn_on { 0x01 } else { 0x00 },
            ])
        }
        RelayDriverKind::SerialNumato { .. } => {
            // Numato Labs USB Relay ASCII protocol: "relay on <idx>\r" / "relay off <idx>\r"
            let verb = if turn_on { "on" } else { "off" };
            Some(format!("relay {verb} {}\r", channel.saturating_sub(1)).into_bytes())
        }
        RelayDriverKind::SerialCustomAscii {
            on_template,
            off_template,
            ..
        } => {
            let tpl = if turn_on { on_template } else { off_template };
            let rendered = tpl.replace("{{channel}}", &channel.to_string());
            Some(format!("{rendered}\r\n").into_bytes())
        }
        _ => None,
    }
}

/// Executes a Relay / GPO output action (On, Off, or Momentary Pulse) across Serial or Network relay drivers.
pub async fn trigger_relay_output(
    client: &reqwest::Client,
    target: &RelayOutputTarget,
    channel: u8,
    action: &RelayActionMode,
) -> Result<String, String> {
    match action {
        RelayActionMode::On => set_relay_state(client, target, channel, true).await,
        RelayActionMode::Off => set_relay_state(client, target, channel, false).await,
        RelayActionMode::Pulse { duration_ms } => {
            let msg = set_relay_state(client, target, channel, true).await?;
            let client_c = client.clone();
            let target_c = target.clone();
            let dur = (*duration_ms).clamp(50, 30_000);
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(dur)).await;
                if let Err(e) = set_relay_state(&client_c, &target_c, channel, false).await {
                    warn!("Relay pulse release failed for {}: {e}", target_c.name);
                }
            });
            Ok(format!("{msg} (pulse {dur}ms)"))
        }
    }
}

async fn set_relay_state(
    client: &reqwest::Client,
    target: &RelayOutputTarget,
    channel: u8,
    on: bool,
) -> Result<String, String> {
    match &target.driver {
        RelayDriverKind::SerialKmTronic { port, baud_rate }
        | RelayDriverKind::SerialNumato { port, baud_rate }
        | RelayDriverKind::SerialCustomAscii {
            port, baud_rate, ..
        } => {
            let payload = encode_serial_relay_command(&target.driver, channel, on)
                .ok_or_else(|| "Unsupported serial relay driver".to_string())?;
            let port_name = port.clone();
            let baud = *baud_rate;
            tokio::task::spawn_blocking(move || {
                let mut sp = serialport::new(&port_name, baud)
                    .timeout(Duration::from_millis(500))
                    .open()
                    .map_err(|e| format!("Serial port '{port_name}' open failed: {e}"))?;
                sp.write_all(&payload)
                    .map_err(|e| format!("Serial write on '{port_name}' failed: {e}"))?;
                Ok::<(), String>(())
            })
            .await
            .map_err(|e| e.to_string())??;
            Ok(format!(
                "Relay '{}' ch{} -> {}",
                target.name,
                channel,
                if on { "ON" } else { "OFF" }
            ))
        }
        RelayDriverKind::HttpShellyGen2 { base_url } => {
            let id = channel.saturating_sub(1);
            let url = format!(
                "{}/rpc/Switch.Set?id={id}&on={}",
                base_url.trim_end_matches('/'),
                if on { "true" } else { "false" }
            );
            let resp = client
                .get(&url)
                .timeout(Duration::from_secs(3))
                .send()
                .await
                .map_err(|e| format!("Shelly relay request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Shelly relay HTTP {}", resp.status()));
            }
            Ok(format!("Shelly '{}' ch{} -> {}", target.name, channel, on))
        }
        RelayDriverKind::HttpGeneric {
            on_url_template,
            off_url_template,
        } => {
            let tpl = if on {
                on_url_template
            } else {
                off_url_template
            };
            let url = tpl.replace("{{channel}}", &channel.to_string());
            let resp = client
                .get(&url)
                .timeout(Duration::from_secs(3))
                .send()
                .await
                .map_err(|e| format!("HTTP relay request failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("HTTP relay returned {}", resp.status()));
            }
            Ok(format!(
                "HTTP Relay '{}' ch{} -> {}",
                target.name, channel, on
            ))
        }
    }
}

/// Spawns a serial GPI contact-closure listener (reads newline-delimited tokens like `GPI1`
/// from Arduino/USB-GPIO bridges with hardware debounce).
pub fn spawn_serial_gpi_input(
    cfg: GpiInputConfig,
    action_tx: mpsc::UnboundedSender<(String, InboundControlAction)>,
    shutdown_rx: watch::Receiver<bool>,
) -> Result<String, String> {
    let port_name = cfg
        .serial_port
        .clone()
        .ok_or_else(|| "No serial port configured for GPI input".to_string())?;
    let mut sp = serialport::new(&port_name, cfg.baud_rate)
        .timeout(Duration::from_millis(150))
        .open()
        .map_err(|e| format!("Failed to open GPI serial port '{port_name}': {e}"))?;

    let display_name = port_name.clone();
    info!("GPI Serial Input active on {display_name}");

    std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = [0u8; 256];
        let mut line = String::new();
        let mut last_fired: std::collections::HashMap<String, i64> =
            std::collections::HashMap::new();

        while !*shutdown_rx.borrow() {
            match sp.read(&mut buf) {
                Ok(n) if n > 0 => {
                    line.push_str(&String::from_utf8_lossy(&buf[..n]));
                    while let Some(pos) = line.find('\n') {
                        let token = line[..pos].trim().to_string();
                        line.drain(..=pos);
                        if token.is_empty() {
                            continue;
                        }
                        let now_ms = chrono::Utc::now().timestamp_millis();
                        if let Some(&prev) = last_fired.get(&token)
                            && now_ms - prev < cfg.debounce_ms as i64
                        {
                            continue;
                        }
                        for b in &cfg.bindings {
                            if b.token.eq_ignore_ascii_case(&token)
                                && let Some(act) = parse_named_command(
                                    &b.command_name,
                                    b.argument.as_deref(),
                                    now_ms,
                                )
                            {
                                last_fired.insert(token.clone(), now_ms);
                                let _ = action_tx.send((format!("gpi:{port_name} {token}"), act));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    });

    Ok(display_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_kmtronic_and_numato_relay_protocols() {
        let km = RelayDriverKind::SerialKmTronic {
            port: "COM3".into(),
            baud_rate: 9600,
        };
        assert_eq!(
            encode_serial_relay_command(&km, 2, true).unwrap(),
            vec![0xFF, 0x02, 0x01]
        );
        assert_eq!(
            encode_serial_relay_command(&km, 2, false).unwrap(),
            vec![0xFF, 0x02, 0x00]
        );

        let numato = RelayDriverKind::SerialNumato {
            port: "COM4".into(),
            baud_rate: 19200,
        };
        assert_eq!(
            encode_serial_relay_command(&numato, 1, true).unwrap(),
            b"relay on 0\r".to_vec()
        );
    }
}
