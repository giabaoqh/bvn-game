//! Real non-blocking IPv4 UDP transport for LAN GGRS sessions.
//!
//! Demultiplexes pre-session handshake packets and active GGRS session packets on
//! a single configurable UDP socket with strict packet size limits, peer filtering,
//! and session ID isolation.

use ggrs::{Message, NonBlockingSocket};
use std::collections::VecDeque;
use std::fmt;
use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};

pub const BVN_UDP_MAGIC: [u8; 4] = *b"BVN5";
pub const PKT_KIND_HANDSHAKE: u8 = 0x01;
pub const PKT_KIND_GGRS: u8 = 0x02;
pub const PKT_KIND_LOBBY: u8 = 0x03;
pub const PKT_KIND_DISCOVERY: u8 = 0x04;
pub const UDP_HEADER_LEN: usize = 13; // 4 magic + 1 kind + 8 session_id LE
pub const MAX_UDP_PACKET_BYTES: usize = 2048;
pub const MAX_BUFFERED_GGRS: usize = 256;

#[derive(Debug)]
pub enum LanTransportError {
    InvalidAddress(String),
    Ipv6NotSupported(SocketAddr),
    PortInUse(SocketAddr),
    BindFailed { addr: SocketAddr, reason: String },
    SendFailed(String),
    PacketTooLarge { size: usize, max: usize },
    Timeout(String),
    Rejected(String),
}

impl fmt::Display for LanTransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidAddress(s) => write!(f, "invalid UDP address: {s}"),
            Self::Ipv6NotSupported(a) => write!(f, "IPv6 address not supported in LAN v1: {a}"),
            Self::PortInUse(a) => write!(f, "UDP port already in use at {a}"),
            Self::BindFailed { addr, reason } => write!(f, "UDP bind failed on {addr}: {reason}"),
            Self::SendFailed(s) => write!(f, "UDP send failed: {s}"),
            Self::PacketTooLarge { size, max } => {
                write!(f, "UDP packet size {size} exceeds limit {max}")
            }
            Self::Timeout(s) => write!(f, "LAN connection timeout: {s}"),
            Self::Rejected(s) => write!(f, "LAN handshake rejected: {s}"),
        }
    }
}

impl std::error::Error for LanTransportError {}

#[derive(Clone, Debug, Default)]
pub struct UdpSocketCounters {
    pub packets_sent: u64,
    pub packets_received: u64,
    pub malformed_packets: u64,
    pub filtered_packets: u64,
    pub oversized_packets: u64,
}

/// Non-blocking IPv4 UDP socket implementing `ggrs::NonBlockingSocket<SocketAddr>`.
///
/// Socket ownership is closed gracefully when dropped.
pub struct LanUdpSocket {
    socket: UdpSocket,
    local_addr: SocketAddr,
    expected_session_id: Option<u64>,
    allowed_peer: Option<SocketAddr>,
    buffered_ggrs: VecDeque<(SocketAddr, Message)>,
    recv_buf: [u8; MAX_UDP_PACKET_BYTES + 64],
    pub counters: UdpSocketCounters,
}

impl LanUdpSocket {
    /// Parse an IPv4 `ip:port` string and bind a non-blocking UDP socket.
    pub fn bind_str(addr_str: &str) -> Result<Self, LanTransportError> {
        let addr: SocketAddr = addr_str
            .parse()
            .map_err(|e| LanTransportError::InvalidAddress(format!("{addr_str}: {e}")))?;
        Self::bind_ipv4(addr)
    }

    /// Bind a non-blocking IPv4 UDP socket to the given address.
    pub fn bind_ipv4(addr: SocketAddr) -> Result<Self, LanTransportError> {
        if !addr.is_ipv4() {
            return Err(LanTransportError::Ipv6NotSupported(addr));
        }
        let socket = UdpSocket::bind(addr).map_err(|e| {
            if e.kind() == ErrorKind::AddrInUse {
                LanTransportError::PortInUse(addr)
            } else {
                LanTransportError::BindFailed {
                    addr,
                    reason: e.to_string(),
                }
            }
        })?;
        socket
            .set_nonblocking(true)
            .map_err(|e| LanTransportError::BindFailed {
                addr,
                reason: e.to_string(),
            })?;
        let local_addr = socket
            .local_addr()
            .map_err(|e| LanTransportError::BindFailed {
                addr,
                reason: e.to_string(),
            })?;
        Ok(Self {
            socket,
            local_addr,
            expected_session_id: None,
            allowed_peer: None,
            buffered_ggrs: VecDeque::new(),
            recv_buf: [0u8; MAX_UDP_PACKET_BYTES + 64],
            counters: UdpSocketCounters::default(),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Lock this socket to a specific peer endpoint and session ID for GGRS traffic.
    pub fn set_session_filter(&mut self, session_id: u64, peer_addr: SocketAddr) {
        if self.expected_session_id != Some(session_id) || self.allowed_peer != Some(peer_addr) {
            self.buffered_ggrs.clear();
        }
        self.expected_session_id = Some(session_id);
        self.allowed_peer = Some(peer_addr);
    }

    pub fn has_buffered_ggrs(&self) -> bool {
        !self.buffered_ggrs.is_empty()
    }

    pub fn buffered_ggrs_len(&self) -> usize {
        self.buffered_ggrs.len()
    }

    pub fn counters(&self) -> &UdpSocketCounters {
        &self.counters
    }

    /// Send a raw framed packet (`BVN5 | kind | session_id | payload`).
    pub fn send_framed(
        &mut self,
        kind: u8,
        session_id: u64,
        payload: &[u8],
        addr: SocketAddr,
    ) -> Result<usize, LanTransportError> {
        let total = UDP_HEADER_LEN + payload.len();
        if total > MAX_UDP_PACKET_BYTES {
            self.counters.oversized_packets += 1;
            return Err(LanTransportError::PacketTooLarge {
                size: total,
                max: MAX_UDP_PACKET_BYTES,
            });
        }
        let mut pkt = Vec::with_capacity(total);
        pkt.extend_from_slice(&BVN_UDP_MAGIC);
        pkt.push(kind);
        pkt.extend_from_slice(&session_id.to_le_bytes());
        pkt.extend_from_slice(payload);
        let sent = self
            .socket
            .send_to(&pkt, addr)
            .map_err(|e| LanTransportError::SendFailed(e.to_string()))?;
        self.counters.packets_sent += 1;
        Ok(sent)
    }

    /// Poll the socket for handshake payloads. Any valid GGRS packets for the active
    /// session that arrive early are buffered for `receive_all_messages()`.
    pub fn poll_handshake_packets(&mut self) -> Vec<(SocketAddr, u64, Vec<u8>)> {
        self.poll_control_packets(PKT_KIND_HANDSHAKE)
    }

    /// Poll the socket for LAN lobby payloads (`PKT_KIND_LOBBY`). Any valid GGRS packets
    /// for the active session that arrive early are buffered for `receive_all_messages()`.
    pub fn poll_lobby_packets(&mut self) -> Vec<(SocketAddr, u64, Vec<u8>)> {
        self.poll_control_packets(PKT_KIND_LOBBY)
    }

    fn poll_control_packets(&mut self, expected_kind: u8) -> Vec<(SocketAddr, u64, Vec<u8>)> {
        let mut packets = Vec::new();
        loop {
            match self.socket.recv_from(&mut self.recv_buf) {
                Ok((n, src)) => {
                    if n > MAX_UDP_PACKET_BYTES {
                        self.counters.oversized_packets += 1;
                        continue;
                    }
                    if n < UDP_HEADER_LEN || self.recv_buf[0..4] != BVN_UDP_MAGIC {
                        self.counters.malformed_packets += 1;
                        continue;
                    }
                    let kind = self.recv_buf[4];
                    let mut sid_bytes = [0u8; 8];
                    sid_bytes.copy_from_slice(&self.recv_buf[5..13]);
                    let session_id = u64::from_le_bytes(sid_bytes);
                    let payload = &self.recv_buf[UDP_HEADER_LEN..n];

                    if kind == expected_kind {
                        self.counters.packets_received += 1;
                        packets.push((src, session_id, payload.to_vec()));
                    } else if kind == PKT_KIND_GGRS {
                        if self.is_allowed_ggrs_source(src, session_id) {
                            if let Ok(msg) = bincode::deserialize::<Message>(payload) {
                                self.counters.packets_received += 1;
                                if self.buffered_ggrs.len() < MAX_BUFFERED_GGRS {
                                    self.buffered_ggrs.push_back((src, msg));
                                } else {
                                    self.counters.filtered_packets += 1;
                                }
                            } else {
                                self.counters.malformed_packets += 1;
                            }
                        } else {
                            self.counters.filtered_packets += 1;
                        }
                    } else {
                        self.counters.filtered_packets += 1;
                    }
                }
                Err(ref e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(ref e) if e.kind() == ErrorKind::ConnectionReset => continue,
                Err(_) => break,
            }
        }
        packets
    }

    fn is_allowed_ggrs_source(&self, src: SocketAddr, session_id: u64) -> bool {
        matches!(self.allowed_peer, Some(p) if p == src)
            && matches!(self.expected_session_id, Some(sid) if sid == session_id)
    }
}

impl NonBlockingSocket<SocketAddr> for LanUdpSocket {
    fn send_to(&mut self, msg: &Message, addr: &SocketAddr) {
        let Ok(payload) = bincode::serialize(msg) else {
            return;
        };
        let session_id = self.expected_session_id.unwrap_or(0);
        let _ = self.send_framed(PKT_KIND_GGRS, session_id, &payload, *addr);
    }

    fn receive_all_messages(&mut self) -> Vec<(SocketAddr, Message)> {
        let mut out: Vec<(SocketAddr, Message)> = self.buffered_ggrs.drain(..).collect();
        loop {
            match self.socket.recv_from(&mut self.recv_buf) {
                Ok((n, src)) => {
                    if n > MAX_UDP_PACKET_BYTES {
                        self.counters.oversized_packets += 1;
                        continue;
                    }
                    if n < UDP_HEADER_LEN || self.recv_buf[0..4] != BVN_UDP_MAGIC {
                        self.counters.malformed_packets += 1;
                        continue;
                    }
                    let kind = self.recv_buf[4];
                    let mut sid_bytes = [0u8; 8];
                    sid_bytes.copy_from_slice(&self.recv_buf[5..13]);
                    let session_id = u64::from_le_bytes(sid_bytes);
                    if kind != PKT_KIND_GGRS || !self.is_allowed_ggrs_source(src, session_id) {
                        self.counters.filtered_packets += 1;
                        continue;
                    }
                    let payload = &self.recv_buf[UDP_HEADER_LEN..n];
                    match bincode::deserialize::<Message>(payload) {
                        Ok(msg) => {
                            self.counters.packets_received += 1;
                            out.push((src, msg));
                        }
                        Err(_) => {
                            self.counters.malformed_packets += 1;
                        }
                    }
                }
                Err(ref e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(ref e) if e.kind() == ErrorKind::ConnectionReset => continue,
                Err(_) => break,
            }
        }
        out
    }
}
