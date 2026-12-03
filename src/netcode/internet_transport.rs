//! Noise Protocol (`Noise_XX_25519_ChaChaPoly_BLAKE2s`) encrypted UDP datagram transport
//! for Phase 5C-1 Internet P2P connections.
//!
//! Uses `snow` `HandshakeState` + `StatelessTransportState` (explicit nonces + AEAD over outer header AAD)
//! so UDP packet loss/reordering never stalls decryption and unauthenticated packets are rejected before
//! reaching `LanLobbyRuntime` or `ggrs::P2PSession`.

use crate::netcode::handshake::{BUILD_COMPAT_ID, INPUT_PROTOCOL_VERSION};
use crate::netcode::internet_peer::{
    InternetRole, PeerIdentityKeypair, PeerPublicIdentity, INTERNET_CONN_PROTOCOL_VERSION,
    NOISE_PATTERN,
};
use crate::netcode::stun_client::looks_like_stun_packet;
use crate::netcode::transport_abstraction::{
    BoxedGameplaySocket, IceCandidate, LobbyControlTransport, PeerEndpoint, SelectedTransportPath,
    TransportAddressSet, TransportBackendKind, VerifiedPeerEndpoint,
};
use crate::netcode::udp_transport::{
    LanTransportError, PKT_KIND_GGRS, PKT_KIND_HANDSHAKE, PKT_KIND_LOBBY,
};
use crate::simulation::MATCH_STATE_VERSION;
use ggrs::{Message, NonBlockingSocket};
use is::stun::{StunMessage, StunPacket};
use is::{IceAgent, Protocol};
use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

pub const INTERNET_WIRE_MAGIC: [u8; 4] = *b"BVNS";
pub const PKT_NET_HS_INIT: u8 = 0x10;
pub const PKT_NET_HS_RESP: u8 = 0x11;
pub const PKT_NET_HS_FIN: u8 = 0x12;
pub const PKT_NET_ENCRYPTED: u8 = 0x20;

pub const INNER_GGRS: u8 = PKT_KIND_GGRS;
pub const INNER_LOBBY: u8 = PKT_KIND_LOBBY;
pub const INNER_HANDSHAKE: u8 = PKT_KIND_HANDSHAKE;
pub const INNER_KEEPALIVE: u8 = 0x30;
pub const INNER_DISCONNECT: u8 = 0x31;

/// 4B magic + 1B kind + 8B connection_id + 8B nonce (for encrypted) = 21 bytes.
pub const INTERNET_ENC_HEADER_LEN: usize = 21;
/// 4B magic + 1B kind + 8B connection_id + 4B seq = 17 bytes.
pub const INTERNET_HS_HEADER_LEN: usize = 17;
/// 1B inner_type + 8B inner session_id = 9 bytes.
pub const INTERNET_INNER_HEADER_LEN: usize = 9;
pub const AEAD_TAG_LEN: usize = 16;
/// Fixed per-packet wire+crypto overhead: 21 (outer) + 9 (inner) + 16 (Poly1305 tag) = 46 bytes
/// (compared to 13 bytes LAN `BVN5` header -> +33 bytes net overhead per gameplay datagram).
pub const INTERNET_OVERHEAD_BYTES: usize =
    INTERNET_ENC_HEADER_LEN + INTERNET_INNER_HEADER_LEN + AEAD_TAG_LEN;
/// Fits comfortably below standard 1500B IPv4 MTU to prevent UDP fragmentation.
pub const MAX_INTERNET_PACKET_BYTES: usize = 1400;
pub const MAX_BUFFERED_INTERNET_GGRS: usize = 256;
pub const MAX_BUFFERED_INTERNET_LOBBY: usize = 64;
pub const MAX_NOISE_HANDSHAKE_BYTES: usize = 1024;
pub const DEFAULT_HANDSHAKE_RETRY_MS: u64 = 150;
pub const DEFAULT_MAX_HANDSHAKE_RETRIES: u32 = 40;
pub const DEFAULT_INTERRUPT_AFTER_MS: u64 = 1200;
pub const DEFAULT_DISCONNECT_AFTER_MS: u64 = 5000;

/// Abstraction over raw datagram socket so both real `UdpSocket` and impaired test harnesses
/// run the identical Noise handshake, encryption, and replay-protection code.
pub trait DatagramIo: Send + Sync {
    fn local_addr(&self) -> SocketAddr;
    fn send_datagram(&mut self, buf: &[u8], to: SocketAddr) -> Result<usize, LanTransportError>;
    fn recv_datagram(
        &mut self,
        buf: &mut [u8],
    ) -> Result<Option<(usize, SocketAddr)>, LanTransportError>;
}

pub struct UdpDatagramIo {
    socket: UdpSocket,
    local_addr: SocketAddr,
}

impl UdpDatagramIo {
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
        Ok(Self { socket, local_addr })
    }
}

impl DatagramIo for UdpDatagramIo {
    fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    fn send_datagram(&mut self, buf: &[u8], to: SocketAddr) -> Result<usize, LanTransportError> {
        self.socket
            .send_to(buf, to)
            .map_err(|e| LanTransportError::SendFailed(e.to_string()))
    }

    fn recv_datagram(
        &mut self,
        buf: &mut [u8],
    ) -> Result<Option<(usize, SocketAddr)>, LanTransportError> {
        match self.socket.recv_from(buf) {
            Ok((n, src)) => Ok(Some((n, src))),
            Err(ref e) if e.kind() == ErrorKind::WouldBlock => Ok(None),
            // Windows UDP raises WSAECONNRESET (`ErrorKind::ConnectionReset`) after ICMP Port Unreachable.
            Err(ref e) if e.kind() == ErrorKind::ConnectionReset => Ok(None),
            Err(e) => Err(LanTransportError::SendFailed(format!("recv_from: {e}"))),
        }
    }
}

/// Sliding 64-bit anti-replay nonce window for UDP datagrams.
///
/// Always invoked ONLY AFTER AEAD authentication succeeds so unauthenticated attackers
/// cannot advance `highest_nonce` and poison the window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplayNonceWindow {
    highest_nonce: u64,
    bitmap: u64,
}

impl ReplayNonceWindow {
    pub fn check_and_accept(&mut self, nonce: u64) -> bool {
        if nonce == 0 {
            return false;
        }
        if self.highest_nonce == 0 {
            self.highest_nonce = nonce;
            self.bitmap = 1;
            return true;
        }
        if nonce > self.highest_nonce {
            let shift = nonce - self.highest_nonce;
            self.bitmap = if shift >= 64 {
                1
            } else {
                (self.bitmap << shift) | 1
            };
            self.highest_nonce = nonce;
            return true;
        }
        let delta = self.highest_nonce - nonce;
        if delta >= 64 {
            return false;
        }
        let mask = 1u64 << delta;
        if (self.bitmap & mask) != 0 {
            return false;
        }
        self.bitmap |= mask;
        true
    }

    pub fn highest_nonce(&self) -> u64 {
        self.highest_nonce
    }
}

/// Explicit non-blocking lifecycle states required by Phase 5C-1 & 5C-2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InternetConnectionState {
    Idle,
    Preparing,
    GatheringCandidates,
    WaitingForPeerInfo,
    CheckingConnectivity,
    NominatingPair,
    Connecting,
    Authenticating,
    Connected,
    Interrupted,
    Failed(String),
    Disconnected(String),
}

impl InternetConnectionState {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Preparing => "Preparing",
            Self::GatheringCandidates => "GatheringCandidates",
            Self::WaitingForPeerInfo => "WaitingForPeerInfo",
            Self::CheckingConnectivity => "CheckingConnectivity",
            Self::NominatingPair => "NominatingPair",
            Self::Connecting => "Connecting",
            Self::Authenticating => "Authenticating",
            Self::Connected => "Connected",
            Self::Interrupted => "Interrupted",
            Self::Failed(_) => "Failed",
            Self::Disconnected(_) => "Disconnected",
        }
    }
}

/// Safe public metrics and counters (never contains secret keys or private scalars).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SecureTransportMetrics {
    pub state_label: String,
    pub packets_sent: u64,
    pub packets_received: u64,
    pub encrypted_sent: u64,
    pub encrypted_received: u64,
    pub stun_maintenance_packets: u64,
    pub handshake_retries: u32,
    pub auth_failures: u64,
    pub decrypt_failures: u64,
    pub replay_rejects: u64,
    pub malformed_packets: u64,
    pub oversized_packets: u64,
    pub filtered_packets: u64,
    pub buffered_ggrs_drops: u64,
    pub buffered_lobby_drops: u64,
    pub connect_latency_ms: Option<u64>,
    pub wire_overhead_bytes: usize,
    pub interruption_count: u32,
    pub last_recovery_duration_ms: Option<u64>,
    pub recovery_duration_total_ms: u64,
    pub peer_graceful_exit: bool,
}

#[derive(Clone, Debug)]
pub struct InternetTransportConfig {
    pub role: InternetRole,
    pub connection_id: u64,
    pub connection_timeout: Duration,
    pub interrupt_after: Duration,
    pub handshake_retry_interval: Duration,
    pub max_handshake_retries: u32,
    pub require_remote_pubkey_pin: bool,
}

impl InternetTransportConfig {
    pub fn for_role(role: InternetRole, connection_id: u64) -> Self {
        Self {
            role,
            connection_id,
            connection_timeout: Duration::from_millis(DEFAULT_DISCONNECT_AFTER_MS),
            interrupt_after: Duration::from_millis(DEFAULT_INTERRUPT_AFTER_MS),
            handshake_retry_interval: Duration::from_millis(DEFAULT_HANDSHAKE_RETRY_MS),
            max_handshake_retries: DEFAULT_MAX_HANDSHAKE_RETRIES,
            require_remote_pubkey_pin: role == InternetRole::Guest,
        }
    }

    /// Strict mutual authentication required for Internet ICE mode (both Host and Guest pinned).
    pub fn for_ice_mutual(role: InternetRole, connection_id: u64) -> Self {
        Self {
            require_remote_pubkey_pin: true,
            ..Self::for_role(role, connection_id)
        }
    }
}

enum HandshakeRuntime {
    None,
    InitiatorStart,
    InitiatorWaitResp {
        hs: Box<snow::HandshakeState>,
        last_msg1_pkt: Vec<u8>,
    },
    ResponderListen,
    ResponderWaitFin {
        hs: Box<snow::HandshakeState>,
        peer_addr: SocketAddr,
        msg1_cache: Vec<u8>,
        last_msg2_pkt: Vec<u8>,
    },
    Established {
        transport: Box<snow::StatelessTransportState>,
        cached_final_reply: Option<Vec<u8>>,
        last_handshake_echo: Option<Vec<u8>>,
    },
}

/// Direct encrypted peer transport backed by `Noise_XX_25519_ChaChaPoly_BLAKE2s`.
///
/// Implements both `LobbyControlTransport` and `ggrs::NonBlockingSocket<SocketAddr>` so
/// Lobby negotiation and GGRS gameplay share one authenticated, encrypted UDP association.
pub struct SecurePeerTransport {
    io: Box<dyn DatagramIo>,
    config: InternetTransportConfig,
    local_keys: PeerIdentityKeypair,
    expected_remote_pubkey: Option<PeerPublicIdentity>,
    authenticated_remote_pubkey: Option<PeerPublicIdentity>,
    pub addresses: TransportAddressSet,
    state: InternetConnectionState,
    hs_runtime: HandshakeRuntime,
    replay_window: ReplayNonceWindow,
    send_nonce: u64,
    expected_session_id: Option<u64>,
    buffered_lobby: VecDeque<(SocketAddr, u64, Vec<u8>)>,
    buffered_handshake: VecDeque<(SocketAddr, u64, Vec<u8>)>,
    buffered_ggrs: VecDeque<(SocketAddr, Message)>,
    recv_buf: [u8; MAX_INTERNET_PACKET_BYTES + 128],
    started_at: Instant,
    auth_started_at: Option<Instant>,
    last_hs_send_at: Instant,
    last_recv_at: Option<Instant>,
    last_keepalive_sent_at: Instant,
    hs_seq: u32,
    ice_agent: Option<Box<IceAgent>>,
    early_bvns: VecDeque<(SocketAddr, Vec<u8>)>,
    selected_path: SelectedTransportPath,
    interrupted_since: Option<Instant>,
    pub metrics: SecureTransportMetrics,
}

pub fn build_noise_prologue(connection_id: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(48);
    out.extend_from_slice(b"BVN-5C1|");
    out.extend_from_slice(&INTERNET_CONN_PROTOCOL_VERSION.to_le_bytes());
    out.extend_from_slice(&connection_id.to_le_bytes());
    out.extend_from_slice(BUILD_COMPAT_ID.as_bytes());
    out.extend_from_slice(&MATCH_STATE_VERSION.to_le_bytes());
    out.extend_from_slice(&INPUT_PROTOCOL_VERSION.to_le_bytes());
    out
}

impl SecurePeerTransport {
    pub fn bind_udp(
        bind_addr: SocketAddr,
        config: InternetTransportConfig,
        local_keys: PeerIdentityKeypair,
    ) -> Result<Self, LanTransportError> {
        let io = UdpDatagramIo::bind_ipv4(bind_addr)?;
        Self::with_io(Box::new(io), bind_addr, config, local_keys)
    }

    pub fn with_io(
        io: Box<dyn DatagramIo>,
        bind_addr: SocketAddr,
        config: InternetTransportConfig,
        local_keys: PeerIdentityKeypair,
    ) -> Result<Self, LanTransportError> {
        if config.connection_id == 0 {
            return Err(LanTransportError::Rejected(
                "connection_id cannot be 0".to_string(),
            ));
        }
        let local_endpoint = io.local_addr();
        let initial_state = match config.role {
            InternetRole::Host => InternetConnectionState::WaitingForPeerInfo,
            InternetRole::Guest => InternetConnectionState::WaitingForPeerInfo,
        };
        let hs_runtime = match config.role {
            InternetRole::Host => HandshakeRuntime::ResponderListen,
            InternetRole::Guest => HandshakeRuntime::InitiatorStart,
        };
        let now = Instant::now();
        let mut metrics = SecureTransportMetrics {
            wire_overhead_bytes: INTERNET_OVERHEAD_BYTES,
            ..Default::default()
        };
        metrics.state_label = initial_state.label().to_string();
        Ok(Self {
            io,
            config,
            local_keys,
            expected_remote_pubkey: None,
            authenticated_remote_pubkey: None,
            addresses: TransportAddressSet::new(bind_addr, local_endpoint),
            state: initial_state,
            hs_runtime,
            replay_window: ReplayNonceWindow::default(),
            send_nonce: 1,
            expected_session_id: None,
            buffered_lobby: VecDeque::new(),
            buffered_handshake: VecDeque::new(),
            buffered_ggrs: VecDeque::new(),
            recv_buf: [0u8; MAX_INTERNET_PACKET_BYTES + 128],
            started_at: now,
            auth_started_at: None,
            last_hs_send_at: now - Duration::from_secs(10),
            last_recv_at: None,
            last_keepalive_sent_at: now,
            hs_seq: 1,
            ice_agent: None,
            early_bvns: VecDeque::new(),
            selected_path: SelectedTransportPath::DirectUdpIpv4,
            interrupted_since: None,
            metrics,
        })
    }

    pub fn state(&self) -> &InternetConnectionState {
        &self.state
    }

    pub fn is_connected(&self) -> bool {
        matches!(
            self.state,
            InternetConnectionState::Connected | InternetConnectionState::Interrupted
        )
    }

    pub fn is_authenticated(&self) -> bool {
        matches!(
            self.state,
            InternetConnectionState::Connected | InternetConnectionState::Interrupted
        ) && self.authenticated_remote_pubkey.is_some()
            && self.addresses.validated_endpoint.is_some()
    }

    pub fn local_public_identity(&self) -> PeerPublicIdentity {
        self.local_keys.public_identity()
    }

    pub fn authenticated_remote_identity(&self) -> Option<PeerPublicIdentity> {
        self.authenticated_remote_pubkey
    }

    pub fn connection_id(&self) -> u64 {
        self.config.connection_id
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.addresses.local_endpoint
    }

    pub fn peer_addr(&self) -> Option<SocketAddr> {
        self.addresses
            .validated_endpoint
            .or(self.addresses.remote_endpoint)
    }

    /// Pin expected remote peer endpoint and/or public key before starting connection/authentication.
    pub fn configure_remote_peer(
        &mut self,
        remote_addr: Option<SocketAddr>,
        expected_pubkey: Option<PeerPublicIdentity>,
    ) -> Result<(), LanTransportError> {
        if let Some(addr) = remote_addr {
            self.addresses.set_remote_endpoint(addr)?;
        }
        self.expected_remote_pubkey = expected_pubkey;
        if self.config.require_remote_pubkey_pin && self.expected_remote_pubkey.is_none() {
            return Err(LanTransportError::Rejected(
                "remote public key pin required before connecting".to_string(),
            ));
        }
        match self.config.role {
            InternetRole::Guest => {
                if self.addresses.remote_endpoint.is_some() {
                    self.transition_state(InternetConnectionState::Connecting);
                    self.auth_started_at = Some(Instant::now());
                } else {
                    self.transition_state(InternetConnectionState::WaitingForPeerInfo);
                }
            }
            InternetRole::Host => {
                self.transition_state(InternetConnectionState::Connecting);
                self.auth_started_at = Some(Instant::now());
            }
        }
        Ok(())
    }

    /// Host prepares to listen even before receiving Guest's descriptor (endpoint learned on msg1
    /// if no explicit remote endpoint is pre-configured, optionally pinned by pubkey).
    pub fn begin_listening(&mut self, expected_guest_pubkey: Option<PeerPublicIdentity>) {
        self.expected_remote_pubkey = expected_guest_pubkey;
        self.auth_started_at = Some(Instant::now());
        if self.config.require_remote_pubkey_pin && expected_guest_pubkey.is_none() {
            self.fail("Host requires Guest public key pin under strict config".to_string());
            return;
        }
        self.transition_state(InternetConnectionState::Connecting);
    }

    pub fn cancel(&mut self) {
        if !matches!(
            self.state,
            InternetConnectionState::Disconnected(_) | InternetConnectionState::Failed(_)
        ) {
            if self.is_connected() {
                self.send_inner_control(INNER_DISCONNECT, 0, b"cancelled");
            }
            self.hs_runtime = HandshakeRuntime::None;
            self.transition_state(InternetConnectionState::Disconnected(
                "cancelled by local user".to_string(),
            ));
        }
    }

    /// Attach nominated ICE maintenance (`is::IceAgent` for STUN consent/keepalive replies),
    /// any `BVNS` packets buffered during late ICE checks, and selected transport path.
    pub fn attach_ice_context(
        &mut self,
        agent: Option<Box<IceAgent>>,
        early_bvns: VecDeque<(SocketAddr, Vec<u8>)>,
        path: SelectedTransportPath,
    ) {
        self.ice_agent = agent;
        for item in early_bvns {
            if self.early_bvns.len() < 32 {
                self.early_bvns.push_back(item);
            }
        }
        self.selected_path = path;
    }

    pub fn selected_path(&self) -> SelectedTransportPath {
        self.selected_path
    }

    pub fn reset_handshake_clock_at(&mut self, now: Instant) {
        self.started_at = now;
        if self.auth_started_at.is_some() {
            self.auth_started_at = Some(now);
        }
        self.last_hs_send_at = now - Duration::from_secs(10);
        self.last_keepalive_sent_at = now;
    }

    /// Non-blocking poll advancing handshake state, keepalive/interruption detection,
    /// AEAD decryption, anti-replay checks, and inner packet demultiplexing.
    pub fn poll(&mut self) -> &InternetConnectionState {
        self.poll_at(Instant::now())
    }

    pub fn poll_at(&mut self, now: Instant) -> &InternetConnectionState {
        if matches!(
            self.state,
            InternetConnectionState::Failed(_) | InternetConnectionState::Disconnected(_)
        ) {
            return &self.state;
        }

        // 0. Drain any early BVNS packets buffered before ICE finished nominating
        while let Some((src, bytes)) = self.early_bvns.pop_front() {
            if src.is_ipv4() && !src.ip().is_unspecified() && src.port() != 0 {
                self.handle_bvns_bytes(&bytes, src, now);
                if matches!(
                    self.state,
                    InternetConnectionState::Failed(_) | InternetConnectionState::Disconnected(_)
                ) {
                    return &self.state;
                }
            }
        }

        // 1. Check initiator kickoff / retries
        self.drive_outgoing_handshake_at(now);

        // 1b. Drive ICE consent/keepalive maintenance if attached after handoff
        self.drive_ice_maintenance(now);

        // 2. Drain non-blocking datagrams
        loop {
            let recv_res = {
                let buf = &mut self.recv_buf;
                self.io.recv_datagram(buf)
            };
            match recv_res {
                Ok(Some((n, src))) => {
                    self.handle_raw_datagram_at(n, src, now);
                    if matches!(
                        self.state,
                        InternetConnectionState::Failed(_)
                            | InternetConnectionState::Disconnected(_)
                    ) {
                        break;
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    self.fail(format!("UDP socket error: {e}"));
                    break;
                }
            }
        }

        // 3. Check timeouts & liveness
        if !self.is_connected() {
            if let Some(auth_start) = self.auth_started_at {
                if now.saturating_duration_since(auth_start) >= self.config.connection_timeout {
                    self.fail("Internet P2P authentication handshake timed out".to_string());
                }
            } else if now.saturating_duration_since(self.started_at)
                >= self.config.connection_timeout
            {
                self.fail("timed out waiting for peer connection configuration".to_string());
            }
        } else if let Some(last_rx) = self.last_recv_at {
            let silence = now.saturating_duration_since(last_rx);
            if silence >= self.config.connection_timeout {
                self.hs_runtime = HandshakeRuntime::None;
                self.interrupted_since = None;
                self.transition_state(InternetConnectionState::Disconnected(
                    "peer connection timed out".to_string(),
                ));
            } else if silence >= self.config.interrupt_after {
                if self.state != InternetConnectionState::Interrupted {
                    self.interrupted_since = Some(now);
                    self.metrics.interruption_count =
                        self.metrics.interruption_count.saturating_add(1);
                    self.transition_state(InternetConnectionState::Interrupted);
                }
                if now.saturating_duration_since(self.last_keepalive_sent_at)
                    >= Duration::from_millis(250)
                {
                    self.send_inner_control(INNER_KEEPALIVE, 0, &[]);
                    self.last_keepalive_sent_at = now;
                }
            } else if self.state == InternetConnectionState::Interrupted {
                if let Some(started) = self.interrupted_since.take() {
                    let ms = now.saturating_duration_since(started).as_millis() as u64;
                    self.metrics.last_recovery_duration_ms = Some(ms);
                    self.metrics.recovery_duration_total_ms =
                        self.metrics.recovery_duration_total_ms.saturating_add(ms);
                }
                self.transition_state(InternetConnectionState::Connected);
            }
        }

        // Periodic keepalive while connected so long idle lobby waits don't trip timeout.
        if self.is_connected()
            && now.saturating_duration_since(self.last_keepalive_sent_at)
                >= Duration::from_millis(350)
        {
            self.send_inner_control(INNER_KEEPALIVE, 0, &[]);
            self.last_keepalive_sent_at = now;
        }

        &self.state
    }

    pub fn set_session_filter(&mut self, session_id: u64, peer_addr: SocketAddr) {
        if self.expected_session_id != Some(session_id)
            || self.addresses.validated_endpoint != Some(peer_addr)
        {
            self.buffered_ggrs.clear();
        }
        self.expected_session_id = Some(session_id);
        let _ = self.addresses.mark_validated(peer_addr);
    }

    pub fn send_encrypted_channel(
        &mut self,
        inner_kind: u8,
        session_id: u64,
        payload: &[u8],
    ) -> Result<usize, LanTransportError> {
        if !self.is_authenticated() {
            return Err(LanTransportError::Rejected(
                "cannot send data over unauthenticated Internet P2P transport".to_string(),
            ));
        }
        let Some(peer_addr) = self.addresses.validated_endpoint else {
            return Err(LanTransportError::Rejected(
                "missing validated peer endpoint".to_string(),
            ));
        };
        let total_wire_len =
            INTERNET_ENC_HEADER_LEN + INTERNET_INNER_HEADER_LEN + payload.len() + AEAD_TAG_LEN;
        if total_wire_len > MAX_INTERNET_PACKET_BYTES {
            self.metrics.oversized_packets += 1;
            return Err(LanTransportError::PacketTooLarge {
                size: total_wire_len,
                max: MAX_INTERNET_PACKET_BYTES,
            });
        }
        let nonce = self.send_nonce;
        self.send_nonce = self
            .send_nonce
            .checked_add(1)
            .ok_or_else(|| LanTransportError::Rejected("nonce space exhausted".to_string()))?;

        let HandshakeRuntime::Established { ref transport, .. } = self.hs_runtime else {
            return Err(LanTransportError::Rejected(
                "transport state missing".to_string(),
            ));
        };

        let mut plaintext = Vec::with_capacity(INTERNET_INNER_HEADER_LEN + payload.len());
        plaintext.push(inner_kind);
        plaintext.extend_from_slice(&session_id.to_le_bytes());
        plaintext.extend_from_slice(payload);

        let mut wire = vec![0u8; total_wire_len];
        wire[0..4].copy_from_slice(&INTERNET_WIRE_MAGIC);
        wire[4] = PKT_NET_ENCRYPTED;
        wire[5..13].copy_from_slice(&self.config.connection_id.to_le_bytes());
        wire[13..21].copy_from_slice(&nonce.to_le_bytes());

        let header_aad: [u8; INTERNET_ENC_HEADER_LEN] = wire[0..INTERNET_ENC_HEADER_LEN]
            .try_into()
            .expect("header slice length fixed");
        let ct_len = transport
            .write_message_with_additional_data(
                nonce,
                &header_aad,
                &plaintext,
                &mut wire[INTERNET_ENC_HEADER_LEN..],
            )
            .map_err(|e| LanTransportError::SendFailed(format!("AEAD encrypt failed: {e}")))?;
        wire.truncate(INTERNET_ENC_HEADER_LEN + ct_len);

        let sent = self.io.send_datagram(&wire, peer_addr)?;
        self.metrics.packets_sent += 1;
        self.metrics.encrypted_sent += 1;
        Ok(sent)
    }

    pub fn build_verified_peer_endpoint(&self) -> Option<VerifiedPeerEndpoint> {
        let remote = self
            .addresses
            .validated_endpoint
            .or(self.addresses.remote_endpoint)?;
        Some(VerifiedPeerEndpoint {
            connection_id: self.config.connection_id,
            bind_addr: self.addresses.bind_addr,
            local_endpoint: self.addresses.local_endpoint,
            remote_endpoint: remote,
            validated_endpoint: self.addresses.validated_endpoint,
            authenticated_peer_pubkey: self.authenticated_remote_pubkey.map(|p| p.0),
            selected_path: self.selected_path,
            local_candidates: Vec::new(),
            remote_candidates: Vec::new(),
        })
    }

    pub fn host_ice_candidates_stub(&self) -> Vec<IceCandidate> {
        Vec::new()
    }

    fn send_inner_control(&mut self, inner_kind: u8, session_id: u64, payload: &[u8]) {
        let _ = self.send_encrypted_channel(inner_kind, session_id, payload);
    }

    fn transition_state(&mut self, next: InternetConnectionState) {
        self.metrics.state_label = next.label().to_string();
        self.state = next;
    }

    fn fail(&mut self, reason: String) {
        self.hs_runtime = HandshakeRuntime::None;
        self.transition_state(InternetConnectionState::Failed(reason));
    }

    fn build_handshake_wire(&mut self, kind: u8, noise_payload: &[u8]) -> Result<Vec<u8>, String> {
        let total = INTERNET_HS_HEADER_LEN + noise_payload.len();
        if total > MAX_INTERNET_PACKET_BYTES {
            return Err("handshake message exceeds MAX_INTERNET_PACKET_BYTES".to_string());
        }
        let mut pkt = Vec::with_capacity(total);
        pkt.extend_from_slice(&INTERNET_WIRE_MAGIC);
        pkt.push(kind);
        pkt.extend_from_slice(&self.config.connection_id.to_le_bytes());
        pkt.extend_from_slice(&self.hs_seq.to_le_bytes());
        self.hs_seq = self.hs_seq.wrapping_add(1);
        pkt.extend_from_slice(noise_payload);
        Ok(pkt)
    }

    fn drive_outgoing_handshake_at(&mut self, now: Instant) {
        match &self.hs_runtime {
            HandshakeRuntime::InitiatorStart => {
                if !matches!(self.state, InternetConnectionState::Connecting) {
                    return;
                }
                let Some(remote_addr) = self.addresses.remote_endpoint else {
                    return;
                };
                if self.config.require_remote_pubkey_pin && self.expected_remote_pubkey.is_none() {
                    self.fail("Guest missing required expected Host public key".to_string());
                    return;
                }
                let params: snow::params::NoiseParams = match NOISE_PATTERN.parse() {
                    Ok(p) => p,
                    Err(e) => {
                        self.fail(format!("noise params error: {e}"));
                        return;
                    }
                };
                let prologue = build_noise_prologue(self.config.connection_id);
                let mut hs = match snow::Builder::new(params)
                    .local_private_key(self.local_keys.private_key_bytes())
                    .and_then(|b| b.prologue(&prologue))
                    .and_then(|b| b.build_initiator())
                {
                    Ok(h) => h,
                    Err(e) => {
                        self.fail(format!("noise initiator build error: {e}"));
                        return;
                    }
                };
                let mut msg_buf = [0u8; MAX_NOISE_HANDSHAKE_BYTES];
                let msg_len = match hs.write_message(&[], &mut msg_buf) {
                    Ok(n) => n,
                    Err(e) => {
                        self.fail(format!("noise msg1 write error: {e}"));
                        return;
                    }
                };
                let pkt = match self.build_handshake_wire(PKT_NET_HS_INIT, &msg_buf[..msg_len]) {
                    Ok(p) => p,
                    Err(e) => {
                        self.fail(e);
                        return;
                    }
                };
                let _ = self.io.send_datagram(&pkt, remote_addr);
                self.metrics.packets_sent += 1;
                self.last_hs_send_at = now;
                self.auth_started_at.get_or_insert(now);
                self.hs_runtime = HandshakeRuntime::InitiatorWaitResp {
                    hs: Box::new(hs),
                    last_msg1_pkt: pkt,
                };
                self.transition_state(InternetConnectionState::Authenticating);
            }
            HandshakeRuntime::InitiatorWaitResp { last_msg1_pkt, .. } => {
                if now.saturating_duration_since(self.last_hs_send_at)
                    >= self.config.handshake_retry_interval
                {
                    if self.metrics.handshake_retries >= self.config.max_handshake_retries {
                        self.fail("handshake retry budget exhausted (msg1)".to_string());
                        return;
                    }
                    if let Some(remote_addr) = self.addresses.remote_endpoint {
                        let pkt = last_msg1_pkt.clone();
                        let _ = self.io.send_datagram(&pkt, remote_addr);
                        self.metrics.packets_sent += 1;
                        self.metrics.handshake_retries += 1;
                        self.last_hs_send_at = now;
                    }
                }
            }
            HandshakeRuntime::ResponderWaitFin {
                peer_addr,
                last_msg2_pkt,
                ..
            } => {
                if now.saturating_duration_since(self.last_hs_send_at)
                    >= self.config.handshake_retry_interval
                {
                    if self.metrics.handshake_retries >= self.config.max_handshake_retries {
                        self.fail("handshake retry budget exhausted (msg2)".to_string());
                        return;
                    }
                    let pkt = last_msg2_pkt.clone();
                    let target = *peer_addr;
                    let _ = self.io.send_datagram(&pkt, target);
                    self.metrics.packets_sent += 1;
                    self.metrics.handshake_retries += 1;
                    self.last_hs_send_at = now;
                }
            }
            HandshakeRuntime::ResponderListen
            | HandshakeRuntime::Established { .. }
            | HandshakeRuntime::None => {}
        }
    }

    fn drive_ice_maintenance(&mut self, now: Instant) {
        let Some(ref mut agent) = self.ice_agent else {
            return;
        };
        if agent.poll_timeout().is_some_and(|t| now >= t) {
            agent.handle_timeout(now);
        }
        while let Some(tx) = agent.poll_transmit() {
            if self.io.send_datagram(&tx.contents, tx.destination).is_ok() {
                self.metrics.packets_sent += 1;
            }
        }
        while let Some(_ev) = agent.poll_event() {
            // Post-handoff: preserve authenticated Noise endpoint; do not switch endpoints silently.
        }
    }

    fn handle_raw_datagram_at(&mut self, n: usize, src: SocketAddr, now: Instant) {
        if n > MAX_INTERNET_PACKET_BYTES {
            self.metrics.oversized_packets += 1;
            return;
        }
        if !src.is_ipv4() || src.ip().is_unspecified() || src.port() == 0 {
            self.metrics.filtered_packets += 1;
            return;
        }
        let slice = self.recv_buf[..n].to_vec();
        if looks_like_stun_packet(&slice) {
            if let Some(ref mut agent) = self.ice_agent {
                if let Ok(message) = StunMessage::parse(&slice) {
                    let pkt = StunPacket {
                        proto: Protocol::Udp,
                        source: src,
                        destination: self.addresses.local_endpoint,
                        message,
                    };
                    agent.handle_packet(now, pkt);
                    self.metrics.stun_maintenance_packets += 1;
                    self.drive_ice_maintenance(now);
                    return;
                }
            }
            self.metrics.filtered_packets += 1;
            return;
        }
        self.handle_bvns_bytes(&slice, src, now);
    }

    fn handle_bvns_bytes(&mut self, packet: &[u8], src: SocketAddr, now: Instant) {
        let n = packet.len();
        if n > MAX_INTERNET_PACKET_BYTES {
            self.metrics.oversized_packets += 1;
            return;
        }
        if n < 13 || packet[0..4] != INTERNET_WIRE_MAGIC {
            self.metrics.malformed_packets += 1;
            return;
        }
        let kind = packet[4];
        let mut cid_bytes = [0u8; 8];
        cid_bytes.copy_from_slice(&packet[5..13]);
        let conn_id = u64::from_le_bytes(cid_bytes);
        if conn_id != self.config.connection_id {
            self.metrics.filtered_packets += 1;
            return;
        }

        match kind {
            PKT_NET_HS_INIT | PKT_NET_HS_RESP | PKT_NET_HS_FIN => {
                if n < INTERNET_HS_HEADER_LEN {
                    self.metrics.malformed_packets += 1;
                    return;
                }
                self.handle_handshake_packet(kind, src, &packet[INTERNET_HS_HEADER_LEN..n], now);
            }
            PKT_NET_ENCRYPTED => {
                if n < INTERNET_ENC_HEADER_LEN + INTERNET_INNER_HEADER_LEN + AEAD_TAG_LEN {
                    self.metrics.malformed_packets += 1;
                    return;
                }
                self.handle_encrypted_packet(src, packet, now);
            }
            _ => {
                self.metrics.filtered_packets += 1;
            }
        }
    }

    fn handle_handshake_packet(
        &mut self,
        kind: u8,
        src: SocketAddr,
        noise_bytes: &[u8],
        now: Instant,
    ) {
        if let Some(expected_remote) = self.addresses.remote_endpoint {
            if src != expected_remote {
                self.metrics.filtered_packets += 1;
                return;
            }
        }
        if noise_bytes.is_empty() || noise_bytes.len() > MAX_NOISE_HANDSHAKE_BYTES {
            self.metrics.malformed_packets += 1;
            return;
        }

        match kind {
            PKT_NET_HS_INIT => {
                if self.config.role != InternetRole::Host {
                    self.metrics.filtered_packets += 1;
                    return;
                }
                let existing = std::mem::replace(&mut self.hs_runtime, HandshakeRuntime::None);
                match existing {
                    HandshakeRuntime::ResponderListen => {
                        let params: snow::params::NoiseParams = match NOISE_PATTERN.parse() {
                            Ok(p) => p,
                            Err(e) => {
                                self.fail(format!("noise params error: {e}"));
                                return;
                            }
                        };
                        let prologue = build_noise_prologue(self.config.connection_id);
                        let mut hs = match snow::Builder::new(params)
                            .local_private_key(self.local_keys.private_key_bytes())
                            .and_then(|b| b.prologue(&prologue))
                            .and_then(|b| b.build_responder())
                        {
                            Ok(h) => h,
                            Err(e) => {
                                self.fail(format!("noise responder build error: {e}"));
                                return;
                            }
                        };
                        let mut dummy_out = [0u8; 256];
                        if hs.read_message(noise_bytes, &mut dummy_out).is_err() {
                            self.metrics.auth_failures += 1;
                            self.hs_runtime = HandshakeRuntime::ResponderListen;
                            return;
                        }
                        let mut msg2_buf = [0u8; MAX_NOISE_HANDSHAKE_BYTES];
                        let msg2_len = match hs.write_message(&[], &mut msg2_buf) {
                            Ok(n) => n,
                            Err(e) => {
                                self.fail(format!("noise msg2 write error: {e}"));
                                return;
                            }
                        };
                        let pkt2 = match self
                            .build_handshake_wire(PKT_NET_HS_RESP, &msg2_buf[..msg2_len])
                        {
                            Ok(p) => p,
                            Err(e) => {
                                self.fail(e);
                                return;
                            }
                        };
                        let _ = self.io.send_datagram(&pkt2, src);
                        self.metrics.packets_sent += 1;
                        self.metrics.packets_received += 1;
                        let _ = self.addresses.set_remote_endpoint(src);
                        self.last_hs_send_at = now;
                        self.last_recv_at = Some(now);
                        self.auth_started_at.get_or_insert(now);
                        self.transition_state(InternetConnectionState::Authenticating);
                        self.hs_runtime = HandshakeRuntime::ResponderWaitFin {
                            hs: Box::new(hs),
                            peer_addr: src,
                            msg1_cache: noise_bytes.to_vec(),
                            last_msg2_pkt: pkt2,
                        };
                    }
                    HandshakeRuntime::ResponderWaitFin {
                        hs,
                        peer_addr,
                        msg1_cache,
                        last_msg2_pkt,
                    } => {
                        if src == peer_addr && noise_bytes == msg1_cache.as_slice() {
                            let _ = self.io.send_datagram(&last_msg2_pkt, peer_addr);
                            self.metrics.packets_sent += 1;
                            self.last_hs_send_at = now;
                        } else {
                            self.metrics.filtered_packets += 1;
                        }
                        self.hs_runtime = HandshakeRuntime::ResponderWaitFin {
                            hs,
                            peer_addr,
                            msg1_cache,
                            last_msg2_pkt,
                        };
                    }
                    other => {
                        self.hs_runtime = other;
                        self.metrics.filtered_packets += 1;
                    }
                }
            }
            PKT_NET_HS_RESP => {
                if self.config.role != InternetRole::Guest {
                    self.metrics.filtered_packets += 1;
                    return;
                }
                let existing = std::mem::replace(&mut self.hs_runtime, HandshakeRuntime::None);
                match existing {
                    HandshakeRuntime::InitiatorWaitResp {
                        mut hs,
                        last_msg1_pkt: _,
                    } => {
                        let mut dummy_out = [0u8; 256];
                        if let Err(e) = hs.read_message(noise_bytes, &mut dummy_out) {
                            self.metrics.auth_failures += 1;
                            self.fail(format!("Noise handshake msg2 auth failed: {e}"));
                            return;
                        }
                        let Some(remote_static) = hs.get_remote_static() else {
                            self.metrics.auth_failures += 1;
                            self.fail("peer missing static public key in Noise msg2".to_string());
                            return;
                        };
                        if remote_static.len() != 32 {
                            self.metrics.auth_failures += 1;
                            self.fail("unexpected remote static key size".to_string());
                            return;
                        }
                        if let Some(expected) = self.expected_remote_pubkey {
                            if !expected.ct_eq(remote_static) {
                                self.metrics.auth_failures += 1;
                                self.fail(
                                    "Host static public key does not match out-of-band descriptor"
                                        .to_string(),
                                );
                                return;
                            }
                        }
                        let mut pk = [0u8; 32];
                        pk.copy_from_slice(remote_static);

                        let mut msg3_buf = [0u8; MAX_NOISE_HANDSHAKE_BYTES];
                        let msg3_len = match hs.write_message(&[], &mut msg3_buf) {
                            Ok(n) => n,
                            Err(e) => {
                                self.fail(format!("noise msg3 write failed: {e}"));
                                return;
                            }
                        };
                        let pkt3 = match self
                            .build_handshake_wire(PKT_NET_HS_FIN, &msg3_buf[..msg3_len])
                        {
                            Ok(p) => p,
                            Err(e) => {
                                self.fail(e);
                                return;
                            }
                        };
                        let transport = match hs.into_stateless_transport_mode() {
                            Ok(t) => t,
                            Err(e) => {
                                self.fail(format!("into_stateless_transport_mode failed: {e}"));
                                return;
                            }
                        };
                        let _ = self.io.send_datagram(&pkt3, src);
                        self.metrics.packets_sent += 1;
                        self.metrics.packets_received += 1;
                        let _ = self.addresses.mark_validated(src);
                        self.authenticated_remote_pubkey = Some(PeerPublicIdentity(pk));
                        self.last_recv_at = Some(now);
                        self.metrics.connect_latency_ms = self
                            .auth_started_at
                            .map(|s| now.saturating_duration_since(s).as_millis() as u64);
                        self.hs_runtime = HandshakeRuntime::Established {
                            transport: Box::new(transport),
                            cached_final_reply: Some(pkt3),
                            last_handshake_echo: Some(noise_bytes.to_vec()),
                        };
                        self.transition_state(InternetConnectionState::Connected);
                    }
                    HandshakeRuntime::Established {
                        transport,
                        cached_final_reply,
                        last_handshake_echo,
                    } => {
                        // Resend msg3 if Host retried msg2 before receiving msg3.
                        if last_handshake_echo.as_deref() == Some(noise_bytes) {
                            if let Some(ref pkt3) = cached_final_reply {
                                let _ = self.io.send_datagram(pkt3, src);
                                self.metrics.packets_sent += 1;
                            }
                        }
                        self.hs_runtime = HandshakeRuntime::Established {
                            transport,
                            cached_final_reply,
                            last_handshake_echo,
                        };
                    }
                    other => {
                        self.hs_runtime = other;
                        self.metrics.filtered_packets += 1;
                    }
                }
            }
            PKT_NET_HS_FIN => {
                if self.config.role != InternetRole::Host {
                    self.metrics.filtered_packets += 1;
                    return;
                }
                let existing = std::mem::replace(&mut self.hs_runtime, HandshakeRuntime::None);
                match existing {
                    HandshakeRuntime::ResponderWaitFin {
                        mut hs, peer_addr, ..
                    } => {
                        if src != peer_addr {
                            self.metrics.filtered_packets += 1;
                            self.hs_runtime = HandshakeRuntime::ResponderWaitFin {
                                hs,
                                peer_addr,
                                msg1_cache: Vec::new(),
                                last_msg2_pkt: Vec::new(),
                            };
                            return;
                        }
                        let mut dummy_out = [0u8; 256];
                        if let Err(e) = hs.read_message(noise_bytes, &mut dummy_out) {
                            self.metrics.auth_failures += 1;
                            self.fail(format!("Noise handshake msg3 auth failed: {e}"));
                            return;
                        }
                        let Some(remote_static) = hs.get_remote_static() else {
                            self.metrics.auth_failures += 1;
                            self.fail("Guest missing static key in Noise msg3".to_string());
                            return;
                        };
                        if remote_static.len() != 32 {
                            self.metrics.auth_failures += 1;
                            self.fail("unexpected Guest static key size".to_string());
                            return;
                        }
                        if let Some(expected) = self.expected_remote_pubkey {
                            if !expected.ct_eq(remote_static) {
                                self.metrics.auth_failures += 1;
                                self.fail(
                                    "Guest static public key does not match out-of-band descriptor"
                                        .to_string(),
                                );
                                return;
                            }
                        }
                        let mut pk = [0u8; 32];
                        pk.copy_from_slice(remote_static);
                        let transport = match hs.into_stateless_transport_mode() {
                            Ok(t) => t,
                            Err(e) => {
                                self.fail(format!("into_stateless_transport_mode failed: {e}"));
                                return;
                            }
                        };
                        self.metrics.packets_received += 1;
                        let _ = self.addresses.mark_validated(src);
                        self.authenticated_remote_pubkey = Some(PeerPublicIdentity(pk));
                        self.last_recv_at = Some(now);
                        self.metrics.connect_latency_ms = self
                            .auth_started_at
                            .map(|s| now.saturating_duration_since(s).as_millis() as u64);
                        self.hs_runtime = HandshakeRuntime::Established {
                            transport: Box::new(transport),
                            cached_final_reply: None,
                            last_handshake_echo: None,
                        };
                        self.transition_state(InternetConnectionState::Connected);
                        self.send_inner_control(INNER_KEEPALIVE, 0, &[]);
                    }
                    other => {
                        self.hs_runtime = other;
                        self.metrics.filtered_packets += 1;
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_encrypted_packet(&mut self, src: SocketAddr, packet: &[u8], now: Instant) {
        if !self.is_authenticated() {
            self.metrics.auth_failures += 1;
            return;
        }
        if self.addresses.validated_endpoint != Some(src) {
            self.metrics.filtered_packets += 1;
            return;
        }
        let mut nonce_bytes = [0u8; 8];
        nonce_bytes.copy_from_slice(&packet[13..21]);
        let nonce = u64::from_le_bytes(nonce_bytes);
        if nonce == 0 {
            self.metrics.replay_rejects += 1;
            return;
        }

        let header_aad: [u8; INTERNET_ENC_HEADER_LEN] = packet[0..INTERNET_ENC_HEADER_LEN]
            .try_into()
            .expect("header slice length fixed");
        let ciphertext = &packet[INTERNET_ENC_HEADER_LEN..];

        let HandshakeRuntime::Established {
            ref mut transport,
            ref mut cached_final_reply,
            ..
        } = self.hs_runtime
        else {
            self.metrics.auth_failures += 1;
            return;
        };

        let mut plaintext = vec![0u8; ciphertext.len()];
        let pt_len = match transport.read_message_with_additional_data(
            nonce,
            &header_aad,
            ciphertext,
            &mut plaintext,
        ) {
            Ok(n) => n,
            Err(_) => {
                self.metrics.decrypt_failures += 1;
                return;
            }
        };

        // Check anti-replay AFTER AEAD verification succeeds.
        if !self.replay_window.check_and_accept(nonce) {
            self.metrics.replay_rejects += 1;
            return;
        }

        // First authenticated traffic clears cached msg3 retransmission bytes.
        *cached_final_reply = None;

        if pt_len < INTERNET_INNER_HEADER_LEN {
            self.metrics.malformed_packets += 1;
            return;
        }
        self.last_recv_at = Some(now);
        if self.state == InternetConnectionState::Interrupted {
            if let Some(started) = self.interrupted_since.take() {
                let ms = now.saturating_duration_since(started).as_millis() as u64;
                self.metrics.last_recovery_duration_ms = Some(ms);
                self.metrics.recovery_duration_total_ms =
                    self.metrics.recovery_duration_total_ms.saturating_add(ms);
            }
            self.transition_state(InternetConnectionState::Connected);
        }
        self.metrics.packets_received += 1;
        self.metrics.encrypted_received += 1;

        let inner_kind = plaintext[0];
        let mut sid_bytes = [0u8; 8];
        sid_bytes.copy_from_slice(&plaintext[1..9]);
        let inner_sid = u64::from_le_bytes(sid_bytes);
        let payload = &plaintext[INTERNET_INNER_HEADER_LEN..pt_len];

        match inner_kind {
            INNER_KEEPALIVE => {}
            INNER_DISCONNECT => {
                let reason = String::from_utf8_lossy(payload).to_string();
                self.metrics.peer_graceful_exit = true;
                self.interrupted_since = None;
                self.hs_runtime = HandshakeRuntime::None;
                self.transition_state(InternetConnectionState::Disconnected(
                    if reason.is_empty() {
                        "peer disconnected gracefully".to_string()
                    } else {
                        format!("peer disconnected: {reason}")
                    },
                ));
            }
            INNER_LOBBY => {
                if self.buffered_lobby.len() < MAX_BUFFERED_INTERNET_LOBBY {
                    self.buffered_lobby
                        .push_back((src, inner_sid, payload.to_vec()));
                } else {
                    self.metrics.buffered_lobby_drops += 1;
                }
            }
            INNER_HANDSHAKE => {
                if self.buffered_handshake.len() < MAX_BUFFERED_INTERNET_LOBBY {
                    self.buffered_handshake
                        .push_back((src, inner_sid, payload.to_vec()));
                } else {
                    self.metrics.buffered_lobby_drops += 1;
                }
            }
            INNER_GGRS => {
                if self.expected_session_id.is_some_and(|exp| exp != inner_sid) {
                    self.metrics.filtered_packets += 1;
                    return;
                }
                match bincode::deserialize::<Message>(payload) {
                    Ok(msg) => {
                        if self.buffered_ggrs.len() < MAX_BUFFERED_INTERNET_GGRS {
                            self.buffered_ggrs.push_back((src, msg));
                        } else {
                            self.metrics.buffered_ggrs_drops += 1;
                        }
                    }
                    Err(_) => {
                        self.metrics.malformed_packets += 1;
                    }
                }
            }
            _ => {
                self.metrics.malformed_packets += 1;
            }
        }
    }
}

impl LobbyControlTransport for SecurePeerTransport {
    fn backend_kind(&self) -> TransportBackendKind {
        TransportBackendKind::InternetSecureUdp
    }

    fn local_endpoint(&self) -> PeerEndpoint {
        match self.build_verified_peer_endpoint() {
            Some(v) => PeerEndpoint::SecurePeer(Box::new(v)),
            None => PeerEndpoint::UdpIpv4(self.local_addr()),
        }
    }

    fn local_socket_addr(&self) -> Option<SocketAddr> {
        Some(self.local_addr())
    }

    fn is_ready_for_lobby(&self) -> bool {
        self.is_authenticated()
    }

    fn peer_exited_gracefully(&self) -> bool {
        self.metrics.peer_graceful_exit
    }

    fn interruption_stats(&self) -> (u32, Option<u64>, u64) {
        (
            self.metrics.interruption_count,
            self.metrics.last_recovery_duration_ms,
            self.metrics.recovery_duration_total_ms,
        )
    }

    fn send_control(
        &mut self,
        kind: u8,
        session_id: u64,
        payload: &[u8],
        to: &PeerEndpoint,
    ) -> Result<usize, LanTransportError> {
        if !self.is_authenticated() {
            return Err(LanTransportError::Rejected(
                "unauthenticated peer cannot send lobby messages".to_string(),
            ));
        }
        if let Some(target_addr) = to.socket_addr() {
            if self.addresses.validated_endpoint != Some(target_addr) {
                return Err(LanTransportError::Rejected(format!(
                    "target {target_addr} does not match authenticated endpoint {:?}",
                    self.addresses.validated_endpoint
                )));
            }
        }
        self.send_encrypted_channel(kind, session_id, payload)
    }

    fn poll_control(&mut self, expected_kind: u8) -> Vec<(PeerEndpoint, u64, Vec<u8>)> {
        let _ = self.poll();
        if !self.is_authenticated() {
            return Vec::new();
        }
        let Some(verified) = self.build_verified_peer_endpoint() else {
            return Vec::new();
        };
        let peer_ep = PeerEndpoint::SecurePeer(Box::new(verified));
        match expected_kind {
            PKT_KIND_LOBBY => self
                .buffered_lobby
                .drain(..)
                .map(|(_src, sid, p)| (peer_ep.clone(), sid, p))
                .collect(),
            PKT_KIND_HANDSHAKE => self
                .buffered_handshake
                .drain(..)
                .map(|(_src, sid, p)| (peer_ep.clone(), sid, p))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn set_gameplay_session_filter(&mut self, session_id: u64, peer: &PeerEndpoint) {
        if let Some(addr) = peer.socket_addr() {
            SecurePeerTransport::set_session_filter(self, session_id, addr);
        }
    }

    fn has_buffered_gameplay(&self) -> bool {
        !self.buffered_ggrs.is_empty()
    }

    fn send_disconnect_notice(&mut self, reason: &str) {
        if self.is_authenticated() {
            self.send_inner_control(INNER_DISCONNECT, 0, reason.as_bytes());
        }
    }

    fn into_gameplay_socket(self: Box<Self>) -> Result<BoxedGameplaySocket, LanTransportError> {
        Ok(BoxedGameplaySocket(self))
    }

    fn send_gameplay_msg(&mut self, msg: &Message, addr: &SocketAddr) {
        NonBlockingSocket::send_to(self, msg, addr);
    }

    fn recv_gameplay_msgs(&mut self) -> Vec<(SocketAddr, Message)> {
        NonBlockingSocket::receive_all_messages(self)
    }
}

impl NonBlockingSocket<SocketAddr> for SecurePeerTransport {
    fn send_to(&mut self, msg: &Message, addr: &SocketAddr) {
        if !self.is_authenticated() || self.addresses.validated_endpoint != Some(*addr) {
            return;
        }
        let Ok(payload) = bincode::serialize(msg) else {
            return;
        };
        let sid = self.expected_session_id.unwrap_or(0);
        let _ = self.send_encrypted_channel(INNER_GGRS, sid, &payload);
    }

    fn receive_all_messages(&mut self) -> Vec<(SocketAddr, Message)> {
        let _ = self.poll();
        if !self.is_connected() {
            return Vec::new();
        }
        self.buffered_ggrs.drain(..).collect()
    }
}
