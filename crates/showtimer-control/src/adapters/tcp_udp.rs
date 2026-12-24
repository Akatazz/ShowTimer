use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{mpsc, watch};
use tracing::{debug, info, warn};

use crate::adapters::{InboundControlAction, parse_named_command};
use crate::config::{NetTransport, RawNetInputConfig, RawNetOutputTarget};
use crate::template::TemplateContext;

/// Parses a hex string like `"AA 01 0F"` or `"0xAA,0x01"` into raw bytes.
pub fn parse_hex_payload(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for token in input.split(|c: char| c.is_whitespace() || c == ',' || c == ':') {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            continue;
        }
        let clean = trimmed
            .strip_prefix("0x")
            .or_else(|| trimmed.strip_prefix("0X"))
            .unwrap_or(trimmed);
        let byte = u8::from_str_radix(clean, 16)
            .map_err(|e| format!("Invalid hex byte '{trimmed}': {e}"))?;
        out.push(byte);
    }
    Ok(out)
}

/// Spawns a raw TCP or UDP inbound control listener evaluating configured prefix rules.
pub async fn spawn_raw_net_input(
    cfg: RawNetInputConfig,
    action_tx: mpsc::UnboundedSender<(String, InboundControlAction)>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> Result<SocketAddr, String> {
    let bind_ip: Ipv4Addr = cfg.bind_interface.parse().unwrap_or(Ipv4Addr::UNSPECIFIED);
    let addr = SocketAddr::new(IpAddr::V4(bind_ip), cfg.port);

    match cfg.transport {
        NetTransport::Udp => {
            let udp = UdpSocket::bind(addr)
                .await
                .map_err(|e| format!("UDP Input bind {addr} failed: {e}"))?;
            let local = udp.local_addr().map_err(|e| e.to_string())?;
            let rules = cfg.rules.clone();
            info!("Raw UDP Input listening on udp://{local}");

            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                loop {
                    tokio::select! {
                        res = udp.recv_from(&mut buf) => {
                            if let Ok((len, peer)) = res {
                                let text = String::from_utf8_lossy(&buf[..len]).trim().to_string();
                                dispatch_net_line(&text, &rules, &format!("udp:{peer}"), &action_tx);
                            }
                        }
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() { break; }
                        }
                    }
                }
            });
            Ok(local)
        }
        NetTransport::Tcp => {
            let listener = TcpListener::bind(addr)
                .await
                .map_err(|e| format!("TCP Input bind {addr} failed: {e}"))?;
            let local = listener.local_addr().map_err(|e| e.to_string())?;
            let rules = cfg.rules.clone();
            info!("Raw TCP Input listening on tcp://{local}");

            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        res = listener.accept() => {
                            match res {
                                Ok((stream, peer)) => {
                                    let r_clone = rules.clone();
                                    let tx_clone = action_tx.clone();
                                    tokio::spawn(async move {
                                        let mut reader = BufReader::new(stream);
                                        let mut line = String::new();
                                        while let Ok(n) = reader.read_line(&mut line).await {
                                            if n == 0 { break; }
                                            dispatch_net_line(line.trim(), &r_clone, &format!("tcp:{peer}"), &tx_clone);
                                            line.clear();
                                        }
                                    });
                                }
                                Err(e) => warn!("TCP accept error: {e}"),
                            }
                        }
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() { break; }
                        }
                    }
                }
            });
            Ok(local)
        }
    }
}

fn dispatch_net_line(
    line: &str,
    rules: &[crate::config::NetCommandRule],
    source: &str,
    action_tx: &mpsc::UnboundedSender<(String, InboundControlAction)>,
) {
    let now_ms = chrono::Utc::now().timestamp_millis();
    for rule in rules {
        if let Some(rest) = line.strip_prefix(&rule.match_prefix) {
            let trimmed_rest = rest.trim();
            let arg = if !trimmed_rest.is_empty() {
                Some(trimmed_rest)
            } else {
                rule.argument.as_deref()
            };
            if let Some(act) = parse_named_command(&rule.command_name, arg, now_ms) {
                let _ = action_tx.send((format!("{source} {line}"), act));
                return;
            }
        }
    }
    debug!("Unmatched raw net command from {source}: {line}");
}

/// Dispatches an outbound raw TCP or UDP payload (UTF-8 template or hex bytes).
pub async fn send_raw_net_output(
    target: &RawNetOutputTarget,
    payload_template: &str,
    hex_mode: bool,
    ctx: &TemplateContext,
) -> Result<String, String> {
    let rendered = ctx.render(payload_template);
    let mut bytes = if hex_mode {
        parse_hex_payload(&rendered)?
    } else {
        rendered.into_bytes()
    };
    if !hex_mode && target.append_newline && !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }

    let dest = format!("{}:{}", target.host, target.port);
    match target.transport {
        NetTransport::Udp => {
            let udp = UdpSocket::bind("0.0.0.0:0")
                .await
                .map_err(|e| format!("UDP out bind failed: {e}"))?;
            udp.send_to(&bytes, &dest)
                .await
                .map_err(|e| format!("UDP send to {dest} failed: {e}"))?;
            Ok(format!("UDP -> {dest} ({} bytes)", bytes.len()))
        }
        NetTransport::Tcp => {
            let mut stream =
                tokio::time::timeout(std::time::Duration::from_secs(3), TcpStream::connect(&dest))
                    .await
                    .map_err(|_| format!("TCP connect timeout to {dest}"))?
                    .map_err(|e| format!("TCP connect to {dest} failed: {e}"))?;
            stream
                .write_all(&bytes)
                .await
                .map_err(|e| format!("TCP write to {dest} failed: {e}"))?;
            Ok(format!("TCP -> {dest} ({} bytes)", bytes.len()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_payload_cleanly() {
        assert_eq!(
            parse_hex_payload("FF 01 0x0A, 10").unwrap(),
            vec![0xFF, 0x01, 0x0A, 0x10]
        );
    }
}
