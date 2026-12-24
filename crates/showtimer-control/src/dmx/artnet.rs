use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use artnet_protocol::{ArtCommand, Output, Poll, PortAddress};
use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, Socket, Type};

use crate::config::ArtNetOutputConfig;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredArtNetNode {
    pub ip: String,
    pub short_name: String,
    pub long_name: String,
    pub port: u16,
    pub universes: Vec<u16>,
}

/// Art-Net 4 DMX transmitter supporting 15-bit PortAddress (Net/Sub-Net/Universe),
/// NIC-bound unicast or directed broadcast, and sequence numbering.
pub struct ArtNetTransmitter {
    socket: UdpSocket,
    target_addr: SocketAddr,
    sequences: HashMap<u16, u8>,
}

impl ArtNetTransmitter {
    pub fn bind(cfg: &ArtNetOutputConfig) -> Result<Self, String> {
        let bind_ip: Ipv4Addr = cfg.bind_interface.parse().unwrap_or(Ipv4Addr::UNSPECIFIED);
        let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))
            .map_err(|e| format!("Art-Net socket create error: {e}"))?;
        sock.set_reuse_address(true).ok();
        if cfg.broadcast {
            sock.set_broadcast(true)
                .map_err(|e| format!("Art-Net SO_BROADCAST error: {e}"))?;
        }
        let bind_addr = SocketAddr::new(IpAddr::V4(bind_ip), 0);
        sock.bind(&bind_addr.into())
            .map_err(|e| format!("Art-Net bind on {bind_addr} failed: {e}"))?;

        let target_ip: Ipv4Addr = cfg
            .target_ip
            .parse()
            .map_err(|e| format!("Invalid Art-Net target IP '{}': {e}", cfg.target_ip))?;
        let target_addr = SocketAddr::new(IpAddr::V4(target_ip), cfg.port);

        Ok(Self {
            socket: sock.into(),
            target_addr,
            sequences: HashMap::new(),
        })
    }

    pub fn build_dmx_packet(
        &mut self,
        net: u8,
        subnet: u8,
        universe: u16,
        dmx_data: &[u8; 512],
    ) -> Result<Vec<u8>, String> {
        let port_addr_val: u16 = if universe > 15 {
            universe & 0x7FFF
        } else {
            (((net as u16) & 0x7F) << 8) | (((subnet as u16) & 0x0F) << 4) | (universe & 0x0F)
        };
        let port_address = PortAddress::try_from(port_addr_val)
            .map_err(|e| format!("Invalid Art-Net PortAddress {port_addr_val}: {e:?}"))?;

        let seq_entry = self.sequences.entry(port_addr_val).or_insert(0);
        *seq_entry = if *seq_entry == 255 { 1 } else { *seq_entry + 1 };

        let cmd = ArtCommand::Output(Output {
            sequence: *seq_entry,
            port_address,
            data: dmx_data.to_vec().into(),
            ..Output::default()
        });

        cmd.write_to_buffer()
            .map_err(|e| format!("Art-Net encode failed: {e:?}"))
    }

    pub fn send_dmx(
        &mut self,
        net: u8,
        subnet: u8,
        universe: u16,
        dmx_data: &[u8; 512],
    ) -> Result<usize, String> {
        let bytes = self.build_dmx_packet(net, subnet, universe, dmx_data)?;
        self.socket
            .send_to(&bytes, self.target_addr)
            .map_err(|e| format!("Art-Net send_to {} failed: {e}", self.target_addr))
    }
}

/// Sends an ArtPoll packet on the chosen NIC and listens briefly for ArtPollReply lighting nodes.
pub fn scan_artnet_nodes(
    bind_interface: &str,
    broadcast_ip: &str,
    port: u16,
    timeout_ms: u64,
) -> Result<Vec<DiscoveredArtNetNode>, String> {
    let bind_ip: Ipv4Addr = bind_interface.parse().unwrap_or(Ipv4Addr::UNSPECIFIED);
    let bcast_ip: Ipv4Addr = broadcast_ip.parse().unwrap_or(Ipv4Addr::BROADCAST);

    let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))
        .map_err(|e| format!("ArtPoll socket error: {e}"))?;
    sock.set_reuse_address(true).ok();
    sock.set_broadcast(true).ok();
    sock.bind(&SocketAddr::new(IpAddr::V4(bind_ip), 0).into())
        .map_err(|e| format!("ArtPoll bind error: {e}"))?;

    let udp: UdpSocket = sock.into();
    udp.set_read_timeout(Some(Duration::from_millis(120))).ok();

    let poll_bytes = ArtCommand::Poll(Poll::default())
        .write_to_buffer()
        .map_err(|e| format!("ArtPoll encode error: {e:?}"))?;
    udp.send_to(&poll_bytes, SocketAddr::new(IpAddr::V4(bcast_ip), port))
        .map_err(|e| format!("ArtPoll send error: {e}"))?;

    let deadline = Instant::now() + Duration::from_millis(timeout_ms.clamp(200, 3000));
    let mut nodes: HashMap<String, DiscoveredArtNetNode> = HashMap::new();
    let mut buf = [0u8; 1024];

    while Instant::now() < deadline {
        match udp.recv_from(&mut buf) {
            Ok((len, src)) => {
                if let Ok(ArtCommand::PollReply(reply)) = ArtCommand::from_buffer(&buf[..len]) {
                    let ip = src.ip().to_string();
                    let short_name = String::from_utf8_lossy(&reply.short_name)
                        .trim_end_matches('\0')
                        .trim()
                        .to_string();
                    let long_name = String::from_utf8_lossy(&reply.long_name)
                        .trim_end_matches('\0')
                        .trim()
                        .to_string();
                    let net_sub = ((reply.port_address[0] as u16) << 8)
                        | ((reply.port_address[1] as u16) << 4);
                    let universes: Vec<u16> = reply
                        .swout
                        .iter()
                        .map(|&u| net_sub | (u as u16 & 0x0F))
                        .collect();
                    nodes.insert(
                        ip.clone(),
                        DiscoveredArtNetNode {
                            ip,
                            short_name,
                            long_name,
                            port: reply.port,
                            universes,
                        },
                    );
                }
            }
            Err(_) => continue,
        }
    }

    Ok(nodes.into_values().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_artnet4_opdmx_packet() {
        let cfg = ArtNetOutputConfig::default();
        let mut tx = ArtNetTransmitter::bind(&cfg).unwrap();
        let mut dmx = [0u8; 512];
        dmx[0] = 255;
        dmx[511] = 128;

        let bytes = tx.build_dmx_packet(1, 2, 3, &dmx).unwrap();
        assert_eq!(&bytes[0..8], b"Art-Net\0");
        // OpOutput (0x5000 little-endian -> 0x00, 0x50)
        assert_eq!(bytes[8], 0x00);
        assert_eq!(bytes[9], 0x50);
        let parsed = ArtCommand::from_buffer(&bytes).expect("valid Art-Net packet");
        match parsed {
            ArtCommand::Output(out) => {
                assert_eq!(out.data.as_ref()[0], 255);
                assert_eq!(out.data.as_ref()[511], 128);
            }
            other => panic!("unexpected ArtCommand: {other:?}"),
        }
    }
}
