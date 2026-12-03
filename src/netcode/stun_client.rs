//! Non-blocking RFC 8489 STUN Binding client using `stun-types = "2.0.5"`, plus a
//! local deterministic STUN test responder (`LocalTestStunServer`) for offline CI & NAT simulation.
//!
//! Uses the caller's exact UDP socket (`DatagramIo` or `UdpSocket`) so NAT port mappings
//! discovered via STUN are preserved when handing off to ICE and `SecurePeerTransport`.

use crate::netcode::udp_transport::LanTransportError;
use std::collections::HashSet;
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use stun_types::attribute::{AttributeType, MappedSocketAddr, XorMappedAddress};
use stun_types::message::{
    Message, MessageClass, MessageType, MessageWriteVec, TransactionId, BINDING, MAGIC_COOKIE,
};
use stun_types::prelude::{MessageWrite, MessageWriteExt};

pub const STUN_HEADER_LEN: usize = 20;
pub const MAX_STUN_PACKET_BYTES: usize = 1280;
pub const MAX_PENDING_STUN_TRANSACTIONS: usize = 8;
pub const DEFAULT_STUN_DNS_TIMEOUT_MS: u64 = 1200;
pub const DEFAULT_STUN_RETRY_MS: u64 = 200;
pub const DEFAULT_STUN_MAX_RETRIES: u32 = 4;
pub const DEFAULT_STUN_TIMEOUT_MS: u64 = 2000;

/// Fast RFC 8489 §6 framing predicate separating STUN/ICE messages from `BVNS`/`BVN5` packets.
/// Checks first 2 bits == `0b00`, aligned multiple-of-4 length, and fixed magic cookie `0x2112A442`.
pub fn looks_like_stun_packet(buf: &[u8]) -> bool {
    if buf.len() < STUN_HEADER_LEN || buf.len() > MAX_STUN_PACKET_BYTES {
        return false;
    }
    if (buf[0] & 0b1100_0000) != 0 {
        return false;
    }
    let body_len = u16::from_be_bytes([buf[2], buf[3]]) as usize;
    if (body_len & 0b11) != 0 || STUN_HEADER_LEN + body_len != buf.len() {
        return false;
    }
    u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]) == MAGIC_COOKIE
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StunGatherState {
    Idle,
    Gathering,
    Completed,
    TimedOut,
    Cancelled,
    Failed(String),
}

impl StunGatherState {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Gathering => "Gathering",
            Self::Completed => "Completed",
            Self::TimedOut => "TimedOut",
            Self::Cancelled => "Cancelled",
            Self::Failed(_) => "Failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StunDiscoveredEndpoint {
    pub server_addr: SocketAddr,
    pub base_local_addr: SocketAddr,
    pub mapped_addr: SocketAddr,
    pub rtt_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StunGatherCounters {
    pub requests_sent: u64,
    pub responses_valid: u64,
    pub duplicate_responses: u64,
    pub wrong_source_rejected: u64,
    pub unknown_tx_rejected: u64,
    pub malformed_rejected: u64,
}

#[derive(Clone, Debug)]
struct PendingStunTx {
    tx_id: TransactionId,
    tx_bytes: [u8; 12],
    request_wire: Vec<u8>,
    server_addr: SocketAddr,
    base_local_addr: SocketAddr,
    created_at: Instant,
    last_sent_at: Instant,
    retries_sent: u32,
    completed: bool,
}

/// Resolve an optional `stun:`-prefixed or `host:port` IPv4 STUN endpoint with bounded timeout.
pub fn resolve_stun_ipv4_with_timeout(
    raw: &str,
    timeout: Duration,
) -> Result<SocketAddr, LanTransportError> {
    let stripped = raw
        .trim()
        .strip_prefix("stun:")
        .unwrap_or(raw.trim())
        .to_string();
    if stripped.is_empty() {
        return Err(LanTransportError::InvalidAddress(
            "STUN server string cannot be empty".to_string(),
        ));
    }
    if let Ok(addr) = stripped.parse::<SocketAddr>() {
        if !addr.is_ipv4() {
            return Err(LanTransportError::Ipv6NotSupported(addr));
        }
        if addr.ip().is_unspecified() || addr.port() == 0 {
            return Err(LanTransportError::InvalidAddress(format!(
                "invalid STUN server address {addr}"
            )));
        }
        return Ok(addr);
    }

    let (tx, rx) = mpsc::channel();
    let target = stripped.clone();
    std::thread::spawn(move || {
        let res = target.to_socket_addrs().map(|mut iter| {
            iter.find(|a| a.is_ipv4() && !a.ip().is_unspecified() && a.port() != 0)
        });
        let _ = tx.send(res);
    });

    match rx.recv_timeout(timeout) {
        Ok(Ok(Some(addr))) => Ok(addr),
        Ok(Ok(None)) => Err(LanTransportError::InvalidAddress(format!(
            "no IPv4 endpoint resolved for STUN server '{stripped}'"
        ))),
        Ok(Err(e)) => Err(LanTransportError::InvalidAddress(format!(
            "STUN DNS resolution failed for '{stripped}': {e}"
        ))),
        Err(_) => Err(LanTransportError::Timeout(format!(
            "STUN DNS resolution timed out for '{stripped}'"
        ))),
    }
}

/// Non-blocking Sans-IO STUN Binding gatherer attached to caller-owned sockets.
pub struct StunBindingGatherer {
    state: StunGatherState,
    pending: Vec<PendingStunTx>,
    completed_txs: HashSet<[u8; 12]>,
    discovered: Vec<StunDiscoveredEndpoint>,
    outgoing: Vec<(SocketAddr, SocketAddr, Vec<u8>)>, // (from_base, to_server, bytes)
    maintenance_tx: Option<PendingStunTx>,
    maintenance_result: Option<(SocketAddr, SocketAddr, SocketAddr, Instant)>,
    retry_interval: Duration,
    max_retries: u32,
    overall_timeout: Duration,
    started_at: Instant,
    pub counters: StunGatherCounters,
}

impl StunBindingGatherer {
    pub fn new(retry_interval: Duration, max_retries: u32, overall_timeout: Duration) -> Self {
        Self {
            state: StunGatherState::Idle,
            pending: Vec::new(),
            completed_txs: HashSet::new(),
            discovered: Vec::new(),
            outgoing: Vec::new(),
            maintenance_tx: None,
            maintenance_result: None,
            retry_interval,
            max_retries,
            overall_timeout,
            started_at: Instant::now(),
            counters: StunGatherCounters::default(),
        }
    }

    pub fn default_config() -> Self {
        Self::new(
            Duration::from_millis(DEFAULT_STUN_RETRY_MS),
            DEFAULT_STUN_MAX_RETRIES,
            Duration::from_millis(DEFAULT_STUN_TIMEOUT_MS),
        )
    }

    pub fn state(&self) -> &StunGatherState {
        &self.state
    }

    pub fn discovered(&self) -> &[StunDiscoveredEndpoint] {
        &self.discovered
    }

    /// Queue a STUN Binding request using OS CSPRNG TransactionId on the specified local base socket.
    pub fn add_probe(
        &mut self,
        base_local_addr: SocketAddr,
        server_addr: SocketAddr,
    ) -> Result<(), String> {
        if !server_addr.is_ipv4() || server_addr.ip().is_unspecified() || server_addr.port() == 0 {
            return Err(format!("invalid STUN server IPv4 address {server_addr}"));
        }
        if self.pending.len() >= MAX_PENDING_STUN_TRANSACTIONS {
            return Err(format!(
                "pending STUN transaction limit reached ({MAX_PENDING_STUN_TRANSACTIONS})"
            ));
        }
        let mut tx_bytes = [0u8; 12];
        getrandom::fill(&mut tx_bytes).map_err(|e| format!("CSPRNG STUN tx_id: {e}"))?;
        let tx_u96 = u128::from_be_bytes({
            let mut b = [0u8; 16];
            b[4..16].copy_from_slice(&tx_bytes);
            b
        });
        let tx_id = TransactionId::from(tx_u96);
        let mtype = MessageType::from_class_method(MessageClass::Request, BINDING);
        let msg = Message::builder(mtype, tx_id, MessageWriteVec::new());
        let wire = msg.finish();
        if self.state == StunGatherState::Idle {
            self.started_at = Instant::now();
            self.state = StunGatherState::Gathering;
        }
        let now = Instant::now();
        self.outgoing
            .push((base_local_addr, server_addr, wire.clone()));
        self.counters.requests_sent += 1;
        self.pending.push(PendingStunTx {
            tx_id,
            tx_bytes,
            request_wire: wire,
            server_addr,
            base_local_addr,
            created_at: now,
            last_sent_at: now,
            retries_sent: 0,
            completed: false,
        });
        Ok(())
    }

    pub fn cancel(&mut self) {
        if matches!(
            self.state,
            StunGatherState::Idle | StunGatherState::Gathering
        ) {
            self.outgoing.clear();
            self.maintenance_tx = None;
            self.state = StunGatherState::Cancelled;
        }
    }

    /// Build and register an out-of-band NAT-mapping verification STUN Binding request
    /// without altering the initial `discovered` list used for exported connection codes.
    pub fn send_keepalive_probe(
        &mut self,
        base_local_addr: SocketAddr,
        server_addr: SocketAddr,
        now: Instant,
    ) -> Result<(SocketAddr, SocketAddr, Vec<u8>), String> {
        if !server_addr.is_ipv4() || server_addr.ip().is_unspecified() || server_addr.port() == 0 {
            return Err(format!("invalid STUN keepalive server {server_addr}"));
        }
        let mut tx_bytes = [0u8; 12];
        getrandom::fill(&mut tx_bytes).map_err(|e| format!("CSPRNG STUN tx_id: {e}"))?;
        let tx_u96 = u128::from_be_bytes({
            let mut b = [0u8; 16];
            b[4..16].copy_from_slice(&tx_bytes);
            b
        });
        let tx_id = TransactionId::from(tx_u96);
        let mtype = MessageType::from_class_method(MessageClass::Request, BINDING);
        let wire = Message::builder(mtype, tx_id, MessageWriteVec::new()).finish();
        self.counters.requests_sent += 1;
        self.maintenance_tx = Some(PendingStunTx {
            tx_id,
            tx_bytes,
            request_wire: wire.clone(),
            server_addr,
            base_local_addr,
            created_at: now,
            last_sent_at: now,
            retries_sent: 0,
            completed: false,
        });
        Ok((base_local_addr, server_addr, wire))
    }

    pub fn take_maintenance_result(
        &mut self,
    ) -> Option<(SocketAddr, SocketAddr, SocketAddr, Instant)> {
        self.maintenance_result.take()
    }

    /// Advance retry/timeout timers and drain queued outgoing STUN Binding requests.
    pub fn poll_outgoing(&mut self, now: Instant) -> Vec<(SocketAddr, SocketAddr, Vec<u8>)> {
        if !matches!(self.state, StunGatherState::Gathering) {
            return Vec::new();
        }
        if now.saturating_duration_since(self.started_at) >= self.overall_timeout {
            if self.discovered.is_empty() {
                self.state = StunGatherState::TimedOut;
            } else {
                self.state = StunGatherState::Completed;
            }
            return Vec::new();
        }
        for tx in &mut self.pending {
            if tx.completed {
                continue;
            }
            if now.saturating_duration_since(tx.last_sent_at) >= self.retry_interval {
                if tx.retries_sent < self.max_retries {
                    tx.retries_sent += 1;
                    tx.last_sent_at = now;
                    self.counters.requests_sent += 1;
                    self.outgoing.push((
                        tx.base_local_addr,
                        tx.server_addr,
                        tx.request_wire.clone(),
                    ));
                } else {
                    tx.completed = true;
                }
            }
        }
        if self.pending.iter().all(|t| t.completed)
            && matches!(self.state, StunGatherState::Gathering)
        {
            self.state = if self.discovered.is_empty() {
                StunGatherState::TimedOut
            } else {
                StunGatherState::Completed
            };
        }
        std::mem::take(&mut self.outgoing)
    }

    /// Validate an incoming packet as a STUN Binding Success response and extract `srflx` endpoint.
    /// Returns `true` if the packet belonged to this gatherer's active/recent STUN probes.
    pub fn handle_incoming(
        &mut self,
        base_local_addr: SocketAddr,
        src: SocketAddr,
        buf: &[u8],
        now: Instant,
    ) -> bool {
        if !looks_like_stun_packet(buf) {
            return false;
        }
        let Ok(msg) = Message::from_bytes(buf) else {
            self.counters.malformed_rejected += 1;
            return true;
        };
        if !msg.has_method(BINDING) {
            return false;
        }
        if msg.has_class(MessageClass::Error) || msg.has_class(MessageClass::Request) {
            return false;
        }
        if !msg.has_class(MessageClass::Success) {
            self.counters.malformed_rejected += 1;
            return true;
        }

        let rx_tx_id = msg.transaction_id();
        let mut rx_tx_bytes = [0u8; 12];
        let raw_u128: u128 = rx_tx_id.into();
        rx_tx_bytes.copy_from_slice(&raw_u128.to_be_bytes()[4..16]);

        if self.completed_txs.contains(&rx_tx_bytes) {
            self.counters.duplicate_responses += 1;
            return true;
        }

        let Some(pos) = self.pending.iter().position(|t| t.tx_id == rx_tx_id) else {
            if let Some(mtx) = self.maintenance_tx.take() {
                if mtx.tx_id == rx_tx_id {
                    if src != mtx.server_addr || base_local_addr != mtx.base_local_addr {
                        self.counters.wrong_source_rejected += 1;
                        self.maintenance_tx = Some(mtx);
                        return true;
                    }
                    let mapped = msg
                        .attribute::<XorMappedAddress>()
                        .map(|x| x.addr(rx_tx_id))
                        .ok()
                        .or_else(|| {
                            msg.raw_attribute(AttributeType::new(0x0001))
                                .and_then(|raw| MappedSocketAddr::from_raw(&raw).ok())
                                .map(|m| m.addr())
                        });
                    let Some(mapped_addr) = mapped else {
                        self.counters.malformed_rejected += 1;
                        return true;
                    };
                    if !mapped_addr.is_ipv4()
                        || mapped_addr.ip().is_unspecified()
                        || mapped_addr.port() == 0
                    {
                        self.counters.malformed_rejected += 1;
                        return true;
                    }
                    self.completed_txs.insert(mtx.tx_bytes);
                    self.counters.responses_valid += 1;
                    self.maintenance_result =
                        Some((base_local_addr, mtx.server_addr, mapped_addr, now));
                    return true;
                }
                self.maintenance_tx = Some(mtx);
            }
            let from_active_stun_server = matches!(self.state, StunGatherState::Gathering)
                && self
                    .pending
                    .iter()
                    .any(|t| !t.completed && t.server_addr == src);
            if from_active_stun_server {
                self.counters.unknown_tx_rejected += 1;
                return true;
            }
            return false;
        };

        let tx = &mut self.pending[pos];
        if src != tx.server_addr || base_local_addr != tx.base_local_addr {
            self.counters.wrong_source_rejected += 1;
            return true;
        }

        let mapped = msg
            .attribute::<XorMappedAddress>()
            .map(|x| x.addr(rx_tx_id))
            .ok()
            .or_else(|| {
                msg.raw_attribute(AttributeType::new(0x0001))
                    .and_then(|raw| MappedSocketAddr::from_raw(&raw).ok())
                    .map(|m| m.addr())
            });

        let Some(mapped_addr) = mapped else {
            self.counters.malformed_rejected += 1;
            return true;
        };
        if !mapped_addr.is_ipv4() || mapped_addr.ip().is_unspecified() || mapped_addr.port() == 0 {
            self.counters.malformed_rejected += 1;
            return true;
        }

        tx.completed = true;
        self.completed_txs.insert(tx.tx_bytes);
        let rtt_ms = now.saturating_duration_since(tx.created_at).as_millis() as u64;
        self.counters.responses_valid += 1;
        if !self
            .discovered
            .iter()
            .any(|d| d.mapped_addr == mapped_addr && d.base_local_addr == base_local_addr)
        {
            self.discovered.push(StunDiscoveredEndpoint {
                server_addr: tx.server_addr,
                base_local_addr,
                mapped_addr,
                rtt_ms,
            });
        }
        if self.pending.iter().all(|t| t.completed) {
            self.state = StunGatherState::Completed;
        }
        true
    }
}

/// Deterministic local RFC 8489 STUN Binding server for automated `cargo test` & localhost ICE tests.
/// Optionally overrides reported external `IpAddr`/port transform to simulate Cone NAT mapping.
pub struct LocalTestStunServer {
    socket: UdpSocket,
    local_addr: SocketAddr,
    nat_override_ip: Option<IpAddr>,
    nat_port_offset: i32,
    pub requests_served: u64,
    pub malformed_ignored: u64,
}

impl LocalTestStunServer {
    pub fn bind_loopback() -> Result<Self, String> {
        let socket = UdpSocket::bind("127.0.0.1:0").map_err(|e| format!("bind STUN: {e}"))?;
        socket
            .set_nonblocking(true)
            .map_err(|e| format!("nonblocking STUN: {e}"))?;
        let local_addr = socket.local_addr().map_err(|e| format!("addr STUN: {e}"))?;
        Ok(Self {
            socket,
            local_addr,
            nat_override_ip: None,
            nat_port_offset: 0,
            requests_served: 0,
            malformed_ignored: 0,
        })
    }

    pub fn with_nat_mapping(mut self, public_ip: IpAddr, port_offset: i32) -> Self {
        self.nat_override_ip = Some(public_ip);
        self.nat_port_offset = port_offset;
        self
    }

    pub fn set_nat_port_offset(&mut self, port_offset: i32) {
        self.nat_port_offset = port_offset;
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn poll_once(&mut self) -> usize {
        let mut buf = [0u8; MAX_STUN_PACKET_BYTES];
        let mut count = 0;
        loop {
            match self.socket.recv_from(&mut buf) {
                Ok((n, src)) => {
                    if !looks_like_stun_packet(&buf[..n]) {
                        self.malformed_ignored += 1;
                        continue;
                    }
                    let Ok(msg) = Message::from_bytes(&buf[..n]) else {
                        self.malformed_ignored += 1;
                        continue;
                    };
                    if msg.has_method(BINDING) && msg.has_class(MessageClass::Request) {
                        let tx_id = msg.transaction_id();
                        let reported_ip = self.nat_override_ip.unwrap_or_else(|| src.ip());
                        let reported_port =
                            ((src.port() as i32 + self.nat_port_offset).clamp(1, 65535)) as u16;
                        let mapped = SocketAddr::new(reported_ip, reported_port);

                        let mut reply = Message::builder_success(&msg, MessageWriteVec::new());
                        let xma = XorMappedAddress::new(mapped, tx_id);
                        if reply.add_attribute(&xma).is_ok() {
                            let bytes = reply.finish();
                            if self.socket.send_to(&bytes, src).is_ok() {
                                self.requests_served += 1;
                                count += 1;
                            }
                        }
                    }
                }
                Err(ref e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(ref e) if e.kind() == ErrorKind::ConnectionReset => continue,
                Err(_) => break,
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stun_client_discovers_mapped_addr_and_rejects_bad_source_tx_and_duplicates() {
        let mut server = LocalTestStunServer::bind_loopback().expect("local test STUN");
        let client_sock = UdpSocket::bind("127.0.0.1:0").expect("client sock");
        client_sock.set_nonblocking(true).unwrap();
        let client_addr = client_sock.local_addr().unwrap();

        let mut gatherer = StunBindingGatherer::default_config();
        gatherer
            .add_probe(client_addr, server.local_addr())
            .unwrap();
        assert_eq!(gatherer.state(), &StunGatherState::Gathering);

        for (_, dst, wire) in gatherer.poll_outgoing(Instant::now()) {
            client_sock.send_to(&wire, dst).unwrap();
        }
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(server.poll_once(), 1);

        let mut rx = [0u8; 1024];
        let (n, src) = client_sock.recv_from(&mut rx).expect("STUN reply");

        // Wrong source IP/port MUST be rejected
        let bogus_src: SocketAddr = "127.0.0.1:9999".parse().unwrap();
        assert!(gatherer.handle_incoming(client_addr, bogus_src, &rx[..n], Instant::now()));
        assert_eq!(gatherer.counters.wrong_source_rejected, 1);
        assert!(gatherer.discovered().is_empty());

        // Malformed STUN cookie rejected without crashing
        let mut bad_bytes = rx[..n].to_vec();
        bad_bytes[4] ^= 0xff;
        assert!(!looks_like_stun_packet(&bad_bytes));

        // Corrupt transaction ID byte rejected
        let mut bad_tx = rx[..n].to_vec();
        bad_tx[8] ^= 0xff;
        assert!(gatherer.handle_incoming(client_addr, src, &bad_tx, Instant::now()));
        assert_eq!(gatherer.counters.unknown_tx_rejected, 1);

        // Genuine response succeeds and maps exact loopback client endpoint
        assert!(gatherer.handle_incoming(client_addr, src, &rx[..n], Instant::now()));
        assert_eq!(gatherer.state(), &StunGatherState::Completed);
        assert_eq!(gatherer.discovered().len(), 1);
        assert_eq!(gatherer.discovered()[0].mapped_addr, client_addr);
        assert_eq!(gatherer.discovered()[0].base_local_addr, client_addr);

        // Duplicate response rejected without duplicate candidate
        assert!(gatherer.handle_incoming(client_addr, src, &rx[..n], Instant::now()));
        assert_eq!(gatherer.counters.duplicate_responses, 1);
        assert_eq!(gatherer.discovered().len(), 1);
    }

    #[test]
    fn stun_client_timeout_cancel_and_tx_cap() {
        let unused = UdpSocket::bind("127.0.0.1:0").unwrap();
        let dead_server = unused.local_addr().unwrap();
        drop(unused);

        let local_addr: SocketAddr = "127.0.0.1:51000".parse().unwrap();
        let mut g =
            StunBindingGatherer::new(Duration::from_millis(10), 2, Duration::from_millis(40));
        g.add_probe(local_addr, dead_server).unwrap();
        let start = Instant::now();
        let _ = g.poll_outgoing(start);
        let _ = g.poll_outgoing(start + Duration::from_millis(50));
        assert_eq!(g.state(), &StunGatherState::TimedOut);

        let mut g_cancel = StunBindingGatherer::default_config();
        for i in 0..MAX_PENDING_STUN_TRANSACTIONS {
            let srv: SocketAddr = format!("127.0.0.1:{}", 3478 + i).parse().unwrap();
            g_cancel.add_probe(local_addr, srv).unwrap();
        }
        assert!(g_cancel
            .add_probe(local_addr, "127.0.0.1:3999".parse().unwrap())
            .is_err());
        g_cancel.cancel();
        assert_eq!(g_cancel.state(), &StunGatherState::Cancelled);
    }
}
