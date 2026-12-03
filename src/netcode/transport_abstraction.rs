//! Phase 5C Transport Abstractions & NAT Traversal Prep Interfaces.
//!
//! Cleanly separates:
//! - Endpoint addressing (`PeerEndpoint`, `TransportAddressSet`)
//! - Control channel (`LobbyControlTransport` -> `LanUdpSocket` or `SecurePeerTransport`)
//! - Endpoint discovery (`RoomDiscoveryProvider` -> `LanDiscoveryListener` or future 5C-2 lookup)
//! - Gameplay transport handoff (`BoxedGameplaySocket` -> `ggrs::NonBlockingSocket<SocketAddr>`)
//! - Phase 5C-2 NAT traversal interfaces (`IceCandidate`, `StunServerConfig`, `CandidateGatherer`, `IceAgentPrep`)
//!
//! Phase 5C-1 implements direct encrypted P2P over `TransportBackendKind::InternetSecureUdp`.
//! Actual STUN binding, UDP hole punching, UPnP, or relay transport remain disabled until Phase 5C-2.

use crate::netcode::discovery::{DiscoveredRoomEntry, LanDiscoveryListener, DISCOVERY_ROOM_TTL};
use crate::netcode::udp_transport::{LanTransportError, LanUdpSocket};
use ggrs::{Message, NonBlockingSocket};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;

pub const DIRECT_P2P_UNAVAILABLE_MSG: &str =
    "Direct P2P connection unavailable. Relay or virtual LAN fallback may be required.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransportBackendKind {
    LanUdpDirect,
    InMemorySimulated,
    InternetSecureUdp,
    InternetIceUdp,
    InternetP2pPlanned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SelectedTransportPath {
    DirectUdpIpv4,
    DirectUdpIpv6Planned,
    IceHolePunched,
    RelayFallback,
}

impl SelectedTransportPath {
    pub fn label(self) -> &'static str {
        match self {
            Self::DirectUdpIpv4 => "DirectUdpIpv4",
            Self::DirectUdpIpv6Planned => "DirectUdpIpv6Planned",
            Self::IceHolePunched => "IceHolePunched",
            Self::RelayFallback => "RelayFallback",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum IceCandidateKind {
    Host,
    ServerReflexive,
    PeerReflexive,
    Relay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum IceTransportProtocol {
    Udp,
}

/// Phase 5C-2 candidate descriptor carrying RFC 8445 fields and optional base `related_address`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IceCandidate {
    pub foundation: String,
    pub component_id: u8,
    pub protocol: IceTransportProtocol,
    pub priority: u32,
    pub address: SocketAddr,
    pub kind: IceCandidateKind,
    #[serde(default)]
    pub related_address: Option<SocketAddr>,
    #[serde(default)]
    pub generation: u32,
}

/// Configuration for optional STUN server discovery (user-configured; never mandatory).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StunServerConfig {
    pub urls: Vec<String>,
    pub enabled: bool,
    #[serde(default)]
    pub user_consented: bool,
}

impl StunServerConfig {
    pub fn disabled() -> Self {
        Self {
            urls: Vec::new(),
            enabled: false,
            user_consented: false,
        }
    }

    pub fn with_servers(urls: Vec<String>, user_consented: bool) -> Self {
        Self {
            enabled: !urls.is_empty(),
            urls,
            user_consented,
        }
    }

    pub fn validate_5c1_disabled(&self) -> Result<(), String> {
        if self.enabled {
            return Err(
                "STUN/ICE client is not implemented in Phase 5C-1 (use direct endpoint in 5C-1)"
                    .to_string(),
            );
        }
        Ok(())
    }

    pub fn validate_for_gathering(&self) -> Result<(), String> {
        if self.urls.len() > 4 {
            return Err("maximum 4 STUN servers permitted".to_string());
        }
        if self.enabled && !self.urls.is_empty() && !self.user_consented {
            let all_loopback = self
                .urls
                .iter()
                .all(|u| u.contains("127.0.0.1") || u.contains("localhost"));
            if !all_loopback {
                return Err("external STUN server use requires explicit user consent".to_string());
            }
        }
        Ok(())
    }
}

/// Future TURN relay configuration placeholder (no relay server or credentials in Phase 5C-2).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnRelayConfig {
    pub server_url: Option<String>,
    pub enabled: bool,
}

impl TurnRelayConfig {
    pub fn validate_5c2_disabled(&self) -> Result<(), String> {
        if self.enabled || self.server_url.is_some() {
            return Err(DIRECT_P2P_UNAVAILABLE_MSG.to_string());
        }
        Ok(())
    }
}

/// Future Phase 5C-3 TURN / Relay transport preparation interface.
pub trait RelayTransportPrep {
    fn is_relay_available(&self) -> bool {
        false
    }
    fn allocate_relay(&mut self, _cfg: &TurnRelayConfig) -> Result<IceCandidate, String> {
        Err(DIRECT_P2P_UNAVAILABLE_MSG.to_string())
    }
}

/// Authenticated peer endpoint carrying direct/local/remote candidate tracking and public identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedPeerEndpoint {
    pub connection_id: u64,
    pub bind_addr: SocketAddr,
    pub local_endpoint: SocketAddr,
    pub remote_endpoint: SocketAddr,
    pub validated_endpoint: Option<SocketAddr>,
    pub authenticated_peer_pubkey: Option<[u8; 32]>,
    pub selected_path: SelectedTransportPath,
    pub local_candidates: Vec<IceCandidate>,
    pub remote_candidates: Vec<IceCandidate>,
}

/// Distinguishes OS bind address, bound local endpoint, intended remote endpoint,
/// and cryptographically/packet-validated endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransportAddressSet {
    pub bind_addr: SocketAddr,
    pub local_endpoint: SocketAddr,
    pub remote_endpoint: Option<SocketAddr>,
    pub validated_endpoint: Option<SocketAddr>,
}

impl TransportAddressSet {
    pub fn new(bind_addr: SocketAddr, local_endpoint: SocketAddr) -> Self {
        Self {
            bind_addr,
            local_endpoint,
            remote_endpoint: None,
            validated_endpoint: None,
        }
    }

    pub fn validate_remote_candidate(addr: SocketAddr) -> Result<SocketAddr, LanTransportError> {
        if !addr.is_ipv4() {
            return Err(LanTransportError::Ipv6NotSupported(addr));
        }
        if addr.ip().is_unspecified() {
            return Err(LanTransportError::InvalidAddress(format!(
                "remote endpoint cannot be unspecified address {addr}"
            )));
        }
        if addr.port() == 0 {
            return Err(LanTransportError::InvalidAddress(format!(
                "remote endpoint port cannot be 0 ({addr})"
            )));
        }
        Ok(addr)
    }

    pub fn set_remote_endpoint(&mut self, addr: SocketAddr) -> Result<(), LanTransportError> {
        let valid = Self::validate_remote_candidate(addr)?;
        self.remote_endpoint = Some(valid);
        Ok(())
    }

    pub fn mark_validated(&mut self, addr: SocketAddr) -> Result<(), LanTransportError> {
        let valid = Self::validate_remote_candidate(addr)?;
        self.validated_endpoint = Some(valid);
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PeerEndpoint {
    UdpIpv4(SocketAddr),
    SecurePeer(Box<VerifiedPeerEndpoint>),
    PlannedPeerToken(String),
}

impl PeerEndpoint {
    pub fn socket_addr(&self) -> Option<SocketAddr> {
        match self {
            Self::UdpIpv4(a) => Some(*a),
            Self::SecurePeer(v) => Some(v.validated_endpoint.unwrap_or(v.remote_endpoint)),
            Self::PlannedPeerToken(_) => None,
        }
    }
}

/// Sized adapter forwarding `ggrs::NonBlockingSocket<SocketAddr>` from any boxed gameplay transport.
pub struct BoxedGameplaySocket(pub Box<dyn NonBlockingSocket<SocketAddr> + Send + Sync>);

impl NonBlockingSocket<SocketAddr> for BoxedGameplaySocket {
    fn send_to(&mut self, msg: &Message, addr: &SocketAddr) {
        self.0.send_to(msg, addr);
    }

    fn receive_all_messages(&mut self) -> Vec<(SocketAddr, Message)> {
        self.0.receive_all_messages()
    }
}

/// Thread-safe slot holding a `LobbyControlTransport` so an encrypted `SecurePeerTransport`
/// can drive GGRS `P2PSession` during `InMatch` and be safely reclaimed in `MatchResult`
/// without breaking Noise_XX authentication, reusing AEAD nonces, or downgrading to plaintext LAN.
pub type SharedControlTransport =
    std::sync::Arc<std::sync::Mutex<Option<Box<dyn LobbyControlTransport>>>>;

pub struct ReclaimableGameplaySocket(pub SharedControlTransport);

impl NonBlockingSocket<SocketAddr> for ReclaimableGameplaySocket {
    fn send_to(&mut self, msg: &Message, addr: &SocketAddr) {
        if let Ok(mut guard) = self.0.lock() {
            if let Some(ref mut ctrl) = *guard {
                ctrl.send_gameplay_msg(msg, addr);
            }
        }
    }

    fn receive_all_messages(&mut self) -> Vec<(SocketAddr, Message)> {
        if let Ok(mut guard) = self.0.lock() {
            if let Some(ref mut ctrl) = *guard {
                return ctrl.recv_gameplay_msgs();
            }
        }
        Vec::new()
    }
}

pub fn take_reclaimed_transport(
    slot: &SharedControlTransport,
) -> Option<Box<dyn LobbyControlTransport>> {
    slot.lock().ok().and_then(|mut g| g.take())
}

/// Control channel abstraction used by Lobby coordination independently of direct LAN UDP vs encrypted Noise/UDP vs future ICE.
pub trait LobbyControlTransport: Send + Sync {
    fn backend_kind(&self) -> TransportBackendKind;
    fn local_endpoint(&self) -> PeerEndpoint;
    fn local_socket_addr(&self) -> Option<SocketAddr> {
        self.local_endpoint().socket_addr()
    }
    fn is_ready_for_lobby(&self) -> bool {
        true
    }
    fn peer_exited_gracefully(&self) -> bool {
        false
    }
    fn interruption_stats(&self) -> (u32, Option<u64>, u64) {
        (0, None, 0)
    }
    fn send_control(
        &mut self,
        kind: u8,
        session_id: u64,
        payload: &[u8],
        to: &PeerEndpoint,
    ) -> Result<usize, LanTransportError>;
    fn poll_control(&mut self, expected_kind: u8) -> Vec<(PeerEndpoint, u64, Vec<u8>)>;
    fn set_gameplay_session_filter(&mut self, _session_id: u64, _peer: &PeerEndpoint) {}
    fn has_buffered_gameplay(&self) -> bool {
        false
    }
    fn send_disconnect_notice(&mut self, _reason: &str) {}
    fn send_gameplay_msg(&mut self, _msg: &Message, _addr: &SocketAddr) {}
    fn recv_gameplay_msgs(&mut self) -> Vec<(SocketAddr, Message)> {
        Vec::new()
    }
    fn into_gameplay_socket(self: Box<Self>) -> Result<BoxedGameplaySocket, LanTransportError>;
}

pub fn wrap_reclaimable_control_transport(
    ctrl: Box<dyn LobbyControlTransport>,
) -> (BoxedGameplaySocket, SharedControlTransport) {
    let shared = std::sync::Arc::new(std::sync::Mutex::new(Some(ctrl)));
    (
        BoxedGameplaySocket(Box::new(ReclaimableGameplaySocket(shared.clone()))),
        shared,
    )
}

impl LobbyControlTransport for LanUdpSocket {
    fn backend_kind(&self) -> TransportBackendKind {
        TransportBackendKind::LanUdpDirect
    }

    fn local_endpoint(&self) -> PeerEndpoint {
        PeerEndpoint::UdpIpv4(self.local_addr())
    }

    fn send_control(
        &mut self,
        kind: u8,
        session_id: u64,
        payload: &[u8],
        to: &PeerEndpoint,
    ) -> Result<usize, LanTransportError> {
        match to.socket_addr() {
            Some(addr) => self.send_framed(kind, session_id, payload, addr),
            None => Err(LanTransportError::Rejected(
                "non-socket peer endpoint cannot be dialed over raw LanUdpSocket".to_string(),
            )),
        }
    }

    fn poll_control(&mut self, expected_kind: u8) -> Vec<(PeerEndpoint, u64, Vec<u8>)> {
        match expected_kind {
            crate::netcode::udp_transport::PKT_KIND_HANDSHAKE => self
                .poll_handshake_packets()
                .into_iter()
                .map(|(a, sid, p)| (PeerEndpoint::UdpIpv4(a), sid, p))
                .collect(),
            crate::netcode::udp_transport::PKT_KIND_LOBBY => self
                .poll_lobby_packets()
                .into_iter()
                .map(|(a, sid, p)| (PeerEndpoint::UdpIpv4(a), sid, p))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn set_gameplay_session_filter(&mut self, session_id: u64, peer: &PeerEndpoint) {
        if let Some(addr) = peer.socket_addr() {
            LanUdpSocket::set_session_filter(self, session_id, addr);
        }
    }

    fn has_buffered_gameplay(&self) -> bool {
        self.has_buffered_ggrs()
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

/// Endpoint discovery abstraction allowing local UDP broadcast or future Phase 5C-2 signaling lookup.
pub trait RoomDiscoveryProvider {
    fn backend_kind(&self) -> TransportBackendKind;
    fn refresh(&mut self);
    fn poll_entries(&mut self) -> Vec<DiscoveredRoomEntry>;
}

impl RoomDiscoveryProvider for LanDiscoveryListener {
    fn backend_kind(&self) -> TransportBackendKind {
        TransportBackendKind::LanUdpDirect
    }

    fn refresh(&mut self) {
        self.clear();
    }

    fn poll_entries(&mut self) -> Vec<DiscoveredRoomEntry> {
        self.poll_and_prune(DISCOVERY_ROOM_TTL);
        self.rooms.values().cloned().collect()
    }
}

/// Phase 5C-2 prep interface: gathers local/STUN/relay ICE candidates (not implemented in 5C-1).
pub trait CandidateGatherer {
    fn begin_gather(&mut self, stun: &StunServerConfig) -> Result<(), String>;
    fn poll_gathered(&mut self) -> Vec<IceCandidate>;
    fn is_gathering_complete(&self) -> bool;
}

/// Phase 5C-2 prep interface: candidate exchange, connectivity checks, nomination, NAT keepalive, relay hook.
pub trait IceAgentPrep {
    fn add_remote_candidate(&mut self, candidate: IceCandidate) -> Result<(), String>;
    fn poll_connectivity_checks(&mut self);
    fn nominated_path(&self) -> Option<(SelectedTransportPath, SocketAddr)>;
    fn send_nat_keepalive(&mut self);
    fn relay_fallback_available(&self) -> bool {
        false
    }
}
