use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, Socket, Type};
use uuid::Uuid;

use crate::config::SacnOutputConfig;

pub const SACN_PORT: u16 = 5568;
pub const SACN_OPT_PREVIEW_DATA: u8 = 0x80;
pub const SACN_OPT_STREAM_TERMINATED: u8 = 0x40;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedSacnSource {
    pub cid: String,
    pub source_name: String,
    pub ip: String,
    pub universe: u16,
    pub priority: u8,
    pub preview_data: bool,
    pub sequence: u8,
}

/// Computes ANSI E1.31 multicast IPv4 address `239.255.<hi>.<lo>` for a universe (1..=63999).
pub fn sacn_multicast_ip(universe: u16) -> Ipv4Addr {
    let hi = ((universe >> 8) & 0xFF) as u8;
    let lo = (universe & 0xFF) as u8;
    Ipv4Addr::new(239, 255, hi, lo)
}

/// Encodes a strictly compliant 638-byte ANSI E1.31-2018 (sACN) Data Packet.
#[allow(clippy::too_many_arguments)]
pub fn encode_sacn_data_packet(
    cid: Uuid,
    source_name: &str,
    universe: u16,
    priority: u8,
    sequence: u8,
    preview_data: bool,
    stream_terminated: bool,
    dmx_slots: &[u8; 512],
) -> [u8; 638] {
    let mut pkt = [0u8; 638];

    // --- Root Layer (38 bytes, offsets 0..38) ---
    // Preamble size (0x0010), Post-amble size (0x0000)
    pkt[0..2].copy_from_slice(&0x0010u16.to_be_bytes());
    pkt[2..4].copy_from_slice(&0x0000u16.to_be_bytes());
    // ACN Packet Identifier: "ASC-E1.17\0\0\0"
    pkt[4..16].copy_from_slice(b"ASC-E1.17\0\0\0");
    // Flags & Length (Root PDU length = 638 - 16 = 622 = 0x026E -> 0x726E)
    pkt[16..18].copy_from_slice(&(0x7000u16 | 622u16).to_be_bytes());
    // Vector: VECTOR_ROOT_E131_DATA (0x00000004)
    pkt[18..22].copy_from_slice(&0x0000_0004u32.to_be_bytes());
    // CID (16-byte UUID)
    pkt[22..38].copy_from_slice(cid.as_bytes());

    // --- E1.31 Framing Layer (77 bytes, offsets 38..115) ---
    // Flags & Length (Framing PDU length = 638 - 38 = 600 -> 0x7258)
    pkt[38..40].copy_from_slice(&(0x7000u16 | 600u16).to_be_bytes());
    // Vector: VECTOR_E131_DATA_PACKET (0x00000002)
    pkt[40..44].copy_from_slice(&0x0000_0002u32.to_be_bytes());
    // Source Name (64-byte UTF-8 null-terminated)
    let name_bytes = source_name.as_bytes();
    let copy_len = name_bytes.len().min(63);
    pkt[44..(44 + copy_len)].copy_from_slice(&name_bytes[..copy_len]);
    // Priority (0..=200)
    pkt[108] = priority.min(200);
    // Synchronization Address (0 = unsynchronized)
    pkt[109..111].copy_from_slice(&0u16.to_be_bytes());
    // Sequence Number
    pkt[111] = sequence;
    // Options bitmask
    let mut opts = 0u8;
    if preview_data {
        opts |= SACN_OPT_PREVIEW_DATA;
    }
    if stream_terminated {
        opts |= SACN_OPT_STREAM_TERMINATED;
    }
    pkt[112] = opts;
    // Universe (1..=63999)
    pkt[113..115].copy_from_slice(&universe.to_be_bytes());

    // --- DMP Layer (523 bytes, offsets 115..638) ---
    // Flags & Length (DMP PDU length = 638 - 115 = 523 -> 0x720B)
    pkt[115..117].copy_from_slice(&(0x7000u16 | 523u16).to_be_bytes());
    // Vector: VECTOR_DMP_SET_PROPERTY (0x02)
    pkt[117] = 0x02;
    // Address Type & Data Type (0xA1)
    pkt[118] = 0xA1;
    // First Property Address (0x0000)
    pkt[119..121].copy_from_slice(&0x0000u16.to_be_bytes());
    // Address Increment (0x0001)
    pkt[121..123].copy_from_slice(&0x0001u16.to_be_bytes());
    // Property Value Count (1 start code + 512 slots = 513 = 0x0201)
    pkt[123..125].copy_from_slice(&513u16.to_be_bytes());
    // DMX512 Start Code (0x00)
    pkt[125] = 0x00;
    // 512 DMX channel slots
    pkt[126..638].copy_from_slice(dmx_slots);

    pkt
}

/// Decodes header metadata from an incoming ANSI E1.31 Data Packet for network diagnostics.
pub fn decode_sacn_header(buf: &[u8], src_ip: IpAddr) -> Option<ObservedSacnSource> {
    if buf.len() < 126 {
        return None;
    }
    if &buf[4..16] != b"ASC-E1.17\0\0\0" {
        return None;
    }
    let root_vec = u32::from_be_bytes([buf[18], buf[19], buf[20], buf[21]]);
    if root_vec != 0x0000_0004 {
        return None;
    }
    let mut cid_bytes = [0u8; 16];
    cid_bytes.copy_from_slice(&buf[22..38]);
    let cid = Uuid::from_bytes(cid_bytes).to_string();
    let source_name = String::from_utf8_lossy(&buf[44..108])
        .trim_end_matches('\0')
        .trim()
        .to_string();
    let priority = buf[108];
    let sequence = buf[111];
    let options = buf[112];
    let universe = u16::from_be_bytes([buf[113], buf[114]]);

    Some(ObservedSacnSource {
        cid,
        source_name,
        ip: src_ip.to_string(),
        universe,
        priority,
        preview_data: (options & SACN_OPT_PREVIEW_DATA) != 0,
        sequence,
    })
}

/// NIC-pinned ANSI E1.31 (sACN) transmitter with Priority, Preview_Data, Multicast/Unicast,
/// and spec-compliant 3x Stream_Terminated release burst.
pub struct SacnTransmitter {
    cid: Uuid,
    source_name: String,
    priority: u8,
    use_multicast: bool,
    unicast_targets: Vec<SocketAddr>,
    socket: UdpSocket,
    sequences: HashMap<u16, u8>,
}

impl SacnTransmitter {
    pub fn bind(cfg: &SacnOutputConfig) -> Result<Self, String> {
        let bind_ip: Ipv4Addr = cfg.bind_interface.parse().unwrap_or(Ipv4Addr::UNSPECIFIED);
        let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))
            .map_err(|e| format!("sACN socket create error: {e}"))?;
        sock.set_reuse_address(true).ok();
        if cfg.use_multicast {
            sock.set_multicast_if_v4(&bind_ip)
                .map_err(|e| format!("sACN IP_MULTICAST_IF ({bind_ip}) error: {e}"))?;
            sock.set_multicast_ttl_v4(20).ok();
        }
        sock.bind(&SocketAddr::new(IpAddr::V4(bind_ip), 0).into())
            .map_err(|e| format!("sACN bind failed on {bind_ip}: {e}"))?;

        let mut unicast_targets = Vec::new();
        for t in &cfg.unicast_targets {
            if let Ok(ip) = t.trim().parse::<Ipv4Addr>() {
                unicast_targets.push(SocketAddr::new(IpAddr::V4(ip), SACN_PORT));
            }
        }

        Ok(Self {
            cid: Uuid::new_v4(),
            source_name: cfg.source_name.clone(),
            priority: cfg.priority.min(200),
            use_multicast: cfg.use_multicast,
            unicast_targets,
            socket: sock.into(),
            sequences: HashMap::new(),
        })
    }

    fn next_seq(&mut self, universe: u16) -> u8 {
        let entry = self.sequences.entry(universe).or_insert(0);
        *entry = entry.wrapping_add(1);
        *entry
    }

    pub fn send_dmx(
        &mut self,
        universe: u16,
        dmx_slots: &[u8; 512],
        preview_data: bool,
    ) -> Result<usize, String> {
        if !(1..=63999).contains(&universe) {
            return Err(format!(
                "sACN universe {universe} out of valid range 1..=63999"
            ));
        }
        let seq = self.next_seq(universe);
        let pkt = encode_sacn_data_packet(
            self.cid,
            &self.source_name,
            universe,
            self.priority,
            seq,
            preview_data,
            false,
            dmx_slots,
        );
        self.dispatch_packet(universe, &pkt)
    }

    /// Sends 3x ANSI E1.31 Stream_Terminated packets so lighting consoles immediately release priority.
    pub fn terminate_universe(&mut self, universe: u16) -> Result<(), String> {
        let empty = [0u8; 512];
        for _ in 0..3 {
            let seq = self.next_seq(universe);
            let pkt = encode_sacn_data_packet(
                self.cid,
                &self.source_name,
                universe,
                self.priority,
                seq,
                false,
                true,
                &empty,
            );
            let _ = self.dispatch_packet(universe, &pkt);
        }
        Ok(())
    }

    fn dispatch_packet(&self, universe: u16, pkt: &[u8; 638]) -> Result<usize, String> {
        let mut sent = 0;
        if self.use_multicast {
            let mcast = SocketAddr::new(IpAddr::V4(sacn_multicast_ip(universe)), SACN_PORT);
            sent += self
                .socket
                .send_to(pkt, mcast)
                .map_err(|e| format!("sACN multicast send to {mcast} failed: {e}"))?;
        }
        for target in &self.unicast_targets {
            sent += self
                .socket
                .send_to(pkt, target)
                .map_err(|e| format!("sACN unicast send to {target} failed: {e}"))?;
        }
        Ok(sent)
    }
}

/// Diagnostic monitor: joins a universe multicast group briefly to report active competing sACN sources & priorities.
pub fn monitor_sacn_universe(
    bind_interface: &str,
    universe: u16,
    duration_ms: u64,
) -> Result<Vec<ObservedSacnSource>, String> {
    let iface_ip: Ipv4Addr = bind_interface.parse().unwrap_or(Ipv4Addr::UNSPECIFIED);
    let mcast_ip = sacn_multicast_ip(universe);

    let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))
        .map_err(|e| format!("sACN monitor socket error: {e}"))?;
    sock.set_reuse_address(true).ok();
    sock.bind(&SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), SACN_PORT).into())
        .map_err(|e| format!("sACN monitor bind :5568 failed: {e}"))?;
    sock.join_multicast_v4(&mcast_ip, &iface_ip)
        .map_err(|e| format!("sACN join multicast {mcast_ip} failed: {e}"))?;

    let udp: UdpSocket = sock.into();
    udp.set_read_timeout(Some(Duration::from_millis(120))).ok();

    let deadline = Instant::now() + Duration::from_millis(duration_ms.clamp(250, 3000));
    let mut sources: HashMap<String, ObservedSacnSource> = HashMap::new();
    let mut buf = [0u8; 1024];

    while Instant::now() < deadline {
        if let Ok((len, src)) = udp.recv_from(&mut buf)
            && let Some(obs) = decode_sacn_header(&buf[..len], src.ip())
            && obs.universe == universe
        {
            sources.insert(obs.cid.clone(), obs);
        }
    }

    Ok(sources.into_values().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sacn_packet_encodes_priority_preview_and_termination_flags() {
        let cid = Uuid::new_v4();
        let mut slots = [0u8; 512];
        slots[0] = 200;
        slots[9] = 42;

        let pkt = encode_sacn_data_packet(cid, "ShowTimer Primary", 5, 150, 7, true, false, &slots);
        assert_eq!(pkt.len(), 638);
        assert_eq!(&pkt[4..16], b"ASC-E1.17\0\0\0");
        assert_eq!(pkt[108], 150); // Priority
        assert_eq!(pkt[111], 7); // Sequence
        assert_eq!(pkt[112], SACN_OPT_PREVIEW_DATA); // Test Mode Preview_Data flag!
        assert_eq!(u16::from_be_bytes([pkt[113], pkt[114]]), 5); // Universe 5
        assert_eq!(pkt[125], 0); // DMX start code
        assert_eq!(pkt[126], 200); // Ch 1
        assert_eq!(pkt[135], 42); // Ch 10

        let decoded = decode_sacn_header(&pkt, IpAddr::V4(Ipv4Addr::LOCALHOST)).unwrap();
        assert_eq!(decoded.source_name, "ShowTimer Primary");
        assert_eq!(decoded.priority, 150);
        assert!(decoded.preview_data);
        assert_eq!(decoded.universe, 5);

        let term_pkt =
            encode_sacn_data_packet(cid, "ShowTimer Primary", 5, 150, 8, false, true, &slots);
        assert_eq!(term_pkt[112], SACN_OPT_STREAM_TERMINATED);
        assert_eq!(sacn_multicast_ip(258), Ipv4Addr::new(239, 255, 1, 2));
    }
}
