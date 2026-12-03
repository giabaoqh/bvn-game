//! Phase 5C-2 STUN + ICE connection establishment orchestrator powered by `is = "0.12.1"`
//! (Sans-IO RFC 8445 ICE) and `stun-types = "2.0.5"` (RFC 8489 STUN).
//!
//! Strictly owns all UDP sockets across gathering, ICE checks, nomination, and final handoff
//! into `SecurePeerTransport` so NAT mappings are preserved and no concurrent reader competes.

use crate::netcode::internet_peer::{
    generate_secure_connection_id, InternetRole, PeerConnectionDescriptor, PeerIdentityKeypair,
    PeerPublicIdentity, ValidatedPeerDescriptor, DEFAULT_DESCRIPTOR_TTL_SECS,
    MAX_DESCRIPTOR_CANDIDATES,
};
use crate::netcode::internet_transport::{
    DatagramIo, InternetConnectionState, InternetTransportConfig, SecurePeerTransport,
    UdpDatagramIo, INTERNET_WIRE_MAGIC, MAX_INTERNET_PACKET_BYTES,
};
use crate::netcode::net_diag::enumerate_local_ipv4_interfaces;
use crate::netcode::stun_client::{
    looks_like_stun_packet, resolve_stun_ipv4_with_timeout, StunBindingGatherer, StunGatherState,
    DEFAULT_STUN_DNS_TIMEOUT_MS, DEFAULT_STUN_RETRY_MS, DEFAULT_STUN_TIMEOUT_MS,
};
use crate::netcode::transport_abstraction::{
    IceCandidate, IceCandidateKind, IceTransportProtocol, SelectedTransportPath, StunServerConfig,
    TransportAddressSet, DIRECT_P2P_UNAVAILABLE_MSG,
};
use crate::netcode::udp_transport::LanTransportError;
use is::stun::{StunMessage, StunPacket};
use is::{Candidate, IceAgent, IceAgentEvent, IceConnectionState, IceCreds, Protocol};
use std::collections::{BTreeSet, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

pub const MAX_LOCAL_CANDIDATES: usize = MAX_DESCRIPTOR_CANDIDATES;
pub const MAX_ICE_CANDIDATE_PAIRS: usize = 32;
pub const MAX_EARLY_BVNS_PACKETS: usize = 32;
pub const DEFAULT_ICE_TIMEOUT_MS: u64 = 6000;
pub const DEFAULT_NAT_KEEPALIVE_INTERVAL_SECS: u64 = 20;
pub const DEFAULT_NAT_MAPPING_MAX_IDLE_SECS: u64 = 90;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NatMappingStatus {
    NotApplicableHostOnly,
    ActiveVerified,
    ExpiredOrRebound(String),
}

impl NatMappingStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::NotApplicableHostOnly => "HostOnly (No STUN Mapping)",
            Self::ActiveVerified => "Verified Active (STUN Keepalive)",
            Self::ExpiredOrRebound(_) => "Expired / Rebound",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InternetFailureKind {
    StunServerUnreachable,
    CandidateGatheringFailed,
    ConnectivityChecksFailed,
    AuthenticationFailed,
    DirectConnectionUnavailable,
    InvalidDescriptor,
}

#[derive(Clone, Debug)]
pub struct IceCoordinatorConfig {
    pub role: InternetRole,
    pub connection_id: u64,
    pub connection_generation: u32,
    pub bind_addr: SocketAddr,
    pub stun_config: StunServerConfig,
    pub allow_loopback: bool,
    pub allow_vpn_adapters: bool,
    pub stun_timeout: Duration,
    pub ice_timeout: Duration,
    pub require_stun_success: bool,
}

impl IceCoordinatorConfig {
    pub fn for_role(role: InternetRole, connection_id: u64, bind_addr: SocketAddr) -> Self {
        Self {
            role,
            connection_id,
            connection_generation: 1,
            bind_addr,
            stun_config: StunServerConfig::disabled(),
            allow_loopback: bind_addr.ip().is_loopback() || bind_addr.ip().is_unspecified(),
            allow_vpn_adapters: true,
            stun_timeout: Duration::from_millis(DEFAULT_STUN_TIMEOUT_MS),
            ice_timeout: Duration::from_millis(DEFAULT_ICE_TIMEOUT_MS),
            require_stun_success: false,
        }
    }
}

struct OwnedUdpSocket {
    local_addr: SocketAddr,
    io: Box<dyn DatagramIo>,
}

/// Non-blocking STUN/ICE coordinator owning sockets from candidate gathering through pair
/// nomination, handing the exact selected socket directly into `SecurePeerTransport`.
pub struct IcePeerCoordinator {
    config: IceCoordinatorConfig,
    local_keys: PeerIdentityKeypair,
    agent: Box<IceAgent>,
    sockets: Vec<OwnedUdpSocket>,
    primary_local_addr: SocketAddr,
    stun_gatherer: StunBindingGatherer,
    local_candidates: Vec<IceCandidate>,
    local_sdp_candidates: Vec<String>,
    remote_identity: Option<PeerPublicIdentity>,
    remote_ice_creds: Option<IceCreds>,
    remote_candidates: Vec<IceCandidate>,
    remote_sdp_candidates: Vec<String>,
    state: InternetConnectionState,
    failure_kind: Option<InternetFailureKind>,
    last_ice_state: IceConnectionState,
    nominated_local: Option<SocketAddr>,
    nominated_remote: Option<SocketAddr>,
    discovered_recv: Vec<SocketAddr>,
    early_bvns: VecDeque<(SocketAddr, Vec<u8>)>,
    checks_started_at: Option<Instant>,
    nat_keepalive_interval: Duration,
    nat_mapping_max_idle: Duration,
    nat_last_verified_at: Option<Instant>,
    nat_keepalive_last_sent: Option<Instant>,
    nat_mapping_status: NatMappingStatus,
    pub malformed_packets_ignored: u64,
    pub stun_packets_handled: u64,
}

impl IcePeerCoordinator {
    /// Bind socket(s) and initialize keypair + ICE credentials ONCE before descriptor export.
    pub fn bind_and_prepare(mut config: IceCoordinatorConfig) -> Result<Self, LanTransportError> {
        if config.connection_id == 0 {
            config.connection_id =
                generate_secure_connection_id().map_err(LanTransportError::Rejected)?;
        }
        config
            .stun_config
            .validate_for_gathering()
            .map_err(LanTransportError::Rejected)?;
        if !config.bind_addr.is_ipv4() {
            return Err(LanTransportError::Ipv6NotSupported(config.bind_addr));
        }

        let mut sockets = Vec::new();
        if !config.bind_addr.ip().is_unspecified() {
            let io = UdpDatagramIo::bind_ipv4(config.bind_addr)?;
            let actual = io.local_addr();
            sockets.push(OwnedUdpSocket {
                local_addr: actual,
                io: Box::new(io),
            });
        } else {
            let mut ifaces = enumerate_local_ipv4_interfaces();
            if !config.allow_vpn_adapters {
                ifaces.retain(|i| i.kind != crate::netcode::net_diag::InterfaceKind::VirtualOrVpn);
            }
            if !config.allow_loopback {
                ifaces.retain(|i| !i.ip.is_loopback());
            }
            let mut seen_ips = BTreeSet::new();
            for cand in ifaces {
                if sockets.len() >= MAX_LOCAL_CANDIDATES || !seen_ips.insert(cand.ip) {
                    continue;
                }
                let port = if sockets.is_empty() {
                    config.bind_addr.port()
                } else {
                    0
                };
                if let Ok(io) = UdpDatagramIo::bind_ipv4(SocketAddr::new(IpAddr::V4(cand.ip), port))
                {
                    let actual = io.local_addr();
                    sockets.push(OwnedUdpSocket {
                        local_addr: actual,
                        io: Box::new(io),
                    });
                }
            }
            if sockets.is_empty() {
                let fallback_ip = if config.allow_loopback {
                    Ipv4Addr::LOCALHOST
                } else {
                    return Err(LanTransportError::BindFailed {
                        addr: config.bind_addr,
                        reason: "no usable local IPv4 interface found".to_string(),
                    });
                };
                let io = UdpDatagramIo::bind_ipv4(SocketAddr::new(
                    IpAddr::V4(fallback_ip),
                    config.bind_addr.port(),
                ))?;
                let actual = io.local_addr();
                sockets.push(OwnedUdpSocket {
                    local_addr: actual,
                    io: Box::new(io),
                });
            }
        }

        let local_keys = PeerIdentityKeypair::generate().map_err(LanTransportError::Rejected)?;
        Self::from_bound_sockets(config, local_keys, sockets)
    }

    /// Deterministic constructor using caller-supplied `DatagramIo` sockets (for unit/NAT tests).
    pub fn with_custom_io(
        config: IceCoordinatorConfig,
        local_keys: PeerIdentityKeypair,
        custom_ios: Vec<Box<dyn DatagramIo>>,
    ) -> Result<Self, LanTransportError> {
        config
            .stun_config
            .validate_for_gathering()
            .map_err(LanTransportError::Rejected)?;
        let mut sockets = Vec::with_capacity(custom_ios.len());
        for io in custom_ios {
            let local_addr = io.local_addr();
            if !local_addr.is_ipv4() {
                return Err(LanTransportError::Ipv6NotSupported(local_addr));
            }
            sockets.push(OwnedUdpSocket { local_addr, io });
        }
        Self::from_bound_sockets(config, local_keys, sockets)
    }

    fn from_bound_sockets(
        config: IceCoordinatorConfig,
        local_keys: PeerIdentityKeypair,
        sockets: Vec<OwnedUdpSocket>,
    ) -> Result<Self, LanTransportError> {
        if sockets.is_empty() {
            return Err(LanTransportError::Rejected(
                "at least one UDP socket is required".to_string(),
            ));
        }
        let primary_local_addr = sockets[0].local_addr;
        let mut agent = Box::new(IceAgent::new(IceCreds::new()));
        agent.set_controlling(config.role == InternetRole::Host);
        agent.set_max_candidate_pairs(MAX_ICE_CANDIDATE_PAIRS);
        // Tie-breaker deterministic asymmetry + nonce bits
        let tie = config.connection_id ^ ((config.connection_generation as u64) << 32);
        agent.set_control_tie_breaker(if config.role == InternetRole::Host {
            tie | 1
        } else {
            tie & !1
        });

        let mut local_candidates = Vec::new();
        let mut local_sdp_candidates = Vec::new();
        for s in sockets.iter().take(MAX_LOCAL_CANDIDATES) {
            if let Ok(c) = Candidate::host(s.local_addr, "udp") {
                local_sdp_candidates.push(c.to_sdp_string());
                local_candidates.push(IceCandidate {
                    foundation: format!("host-{}", s.local_addr.ip()),
                    component_id: 1,
                    protocol: IceTransportProtocol::Udp,
                    priority: c.prio(),
                    address: s.local_addr,
                    kind: IceCandidateKind::Host,
                    related_address: None,
                    generation: config.connection_generation,
                });
                let _ = agent.add_local_candidate(c);
            }
        }

        let mut stun_servers = Vec::new();
        let mut stun_gatherer = StunBindingGatherer::new(
            Duration::from_millis(DEFAULT_STUN_RETRY_MS),
            4,
            config.stun_timeout,
        );
        if config.stun_config.enabled {
            for raw in config.stun_config.urls.iter().take(4) {
                match resolve_stun_ipv4_with_timeout(
                    raw,
                    Duration::from_millis(DEFAULT_STUN_DNS_TIMEOUT_MS),
                ) {
                    Ok(srv) => {
                        stun_servers.push(srv);
                    }
                    Err(e) => {
                        if config.require_stun_success && config.stun_config.urls.len() == 1 {
                            return Err(e);
                        }
                    }
                }
            }
            for s in &sockets {
                for &srv in &stun_servers {
                    let _ = stun_gatherer.add_probe(s.local_addr, srv);
                }
            }
        }

        let initial_state = if config.stun_config.enabled && !stun_servers.is_empty() {
            InternetConnectionState::GatheringCandidates
        } else if config.stun_config.enabled && config.require_stun_success {
            return Err(LanTransportError::Timeout(
                "STUN server unreachable and require_stun_success=true".to_string(),
            ));
        } else {
            InternetConnectionState::WaitingForPeerInfo
        };

        Ok(Self {
            config,
            local_keys,
            agent,
            sockets,
            primary_local_addr,
            stun_gatherer,
            local_candidates,
            local_sdp_candidates,
            remote_identity: None,
            remote_ice_creds: None,
            remote_candidates: Vec::new(),
            remote_sdp_candidates: Vec::new(),
            state: initial_state,
            failure_kind: None,
            last_ice_state: IceConnectionState::New,
            nominated_local: None,
            nominated_remote: None,
            discovered_recv: Vec::new(),
            early_bvns: VecDeque::new(),
            checks_started_at: None,
            nat_keepalive_interval: Duration::from_secs(DEFAULT_NAT_KEEPALIVE_INTERVAL_SECS),
            nat_mapping_max_idle: Duration::from_secs(DEFAULT_NAT_MAPPING_MAX_IDLE_SECS),
            nat_last_verified_at: None,
            nat_keepalive_last_sent: None,
            nat_mapping_status: NatMappingStatus::NotApplicableHostOnly,
            malformed_packets_ignored: 0,
            stun_packets_handled: 0,
        })
    }

    pub fn state(&self) -> &InternetConnectionState {
        &self.state
    }

    pub fn failure_kind(&self) -> Option<InternetFailureKind> {
        self.failure_kind
    }

    pub fn connection_id(&self) -> u64 {
        self.config.connection_id
    }

    pub fn generation(&self) -> u32 {
        self.config.connection_generation
    }

    pub fn local_public_identity(&self) -> PeerPublicIdentity {
        self.local_keys.public_identity()
    }

    pub fn local_candidates(&self) -> &[IceCandidate] {
        &self.local_candidates
    }

    pub fn stun_state(&self) -> &StunGatherState {
        self.stun_gatherer.state()
    }

    pub fn stun_rtt_ms(&self) -> Option<u64> {
        self.stun_gatherer.discovered().first().map(|d| d.rtt_ms)
    }

    pub fn nat_mapping_status(&self) -> &NatMappingStatus {
        &self.nat_mapping_status
    }

    pub fn nat_keepalive_age_secs(&self, now: Instant) -> Option<u64> {
        self.nat_last_verified_at
            .map(|t| now.saturating_duration_since(t).as_secs())
    }

    /// Maintain and verify STUN-discovered NAT mappings while waiting during manual code exchange.
    /// Never alters exported ICE credentials or candidates; returns `Err` if NAT port rebinds or expires.
    pub fn poll_wait_maintenance(&mut self, now: Instant) -> Result<(), String> {
        let Some(primary) = self.stun_gatherer.discovered().first().cloned() else {
            self.nat_mapping_status = NatMappingStatus::NotApplicableHostOnly;
            return Ok(());
        };
        if self.nat_last_verified_at.is_none() {
            self.nat_last_verified_at = Some(now);
            self.nat_keepalive_last_sent = Some(now);
            self.nat_mapping_status = NatMappingStatus::ActiveVerified;
        }
        if let Some((base_local, srv, new_mapped, rx_at)) =
            self.stun_gatherer.take_maintenance_result()
        {
            let expected = self
                .stun_gatherer
                .discovered()
                .iter()
                .find(|d| d.base_local_addr == base_local && d.server_addr == srv)
                .map(|d| d.mapped_addr);
            if Some(new_mapped) == expected {
                self.nat_last_verified_at = Some(rx_at);
                self.nat_mapping_status = NatMappingStatus::ActiveVerified;
            } else {
                let reason = format!(
                    "NAT external mapping changed during exchange ({} -> {}); exported candidates are stale",
                    expected
                        .map(|a| a.to_string())
                        .unwrap_or_else(|| "none".into()),
                    new_mapped
                );
                self.nat_mapping_status = NatMappingStatus::ExpiredOrRebound(reason.clone());
                return Err(reason);
            }
        }
        if let Some(last_ok) = self.nat_last_verified_at {
            if now.saturating_duration_since(last_ok) >= self.nat_mapping_max_idle {
                let reason = format!(
                    "NAT mapping keepalive unconfirmed for {}s; exported STUN candidates may have expired",
                    self.nat_mapping_max_idle.as_secs()
                );
                self.nat_mapping_status = NatMappingStatus::ExpiredOrRebound(reason.clone());
                return Err(reason);
            }
        }
        let need_send = self
            .nat_keepalive_last_sent
            .is_none_or(|t| now.saturating_duration_since(t) >= self.nat_keepalive_interval);
        if need_send {
            if let Ok((base, srv, wire)) = self.stun_gatherer.send_keepalive_probe(
                primary.base_local_addr,
                primary.server_addr,
                now,
            ) {
                if let Some(sock) = self.sockets.iter_mut().find(|s| s.local_addr == base) {
                    let _ = sock.io.send_datagram(&wire, srv);
                }
                self.nat_keepalive_last_sent = Some(now);
            }
        }
        Ok(())
    }

    pub fn ice_state(&self) -> IceConnectionState {
        self.last_ice_state
    }

    pub fn local_ufrag(&self) -> &str {
        &self.agent.local_credentials().ufrag
    }

    pub fn set_ice_timeout(&mut self, timeout: Duration) {
        self.config.ice_timeout = timeout;
    }

    pub fn reset_ice_check_timer(&mut self) {
        self.reset_ice_check_timer_at(Instant::now());
    }

    pub fn reset_ice_check_timer_at(&mut self, now: Instant) {
        self.checks_started_at = Some(now);
    }

    pub fn set_checks_started_at(&mut self, now: Instant) {
        self.checks_started_at = Some(now);
    }

    pub fn has_active_sockets(&self) -> bool {
        !self.sockets.is_empty()
    }

    /// Re-arm `is::IceAgent` preserving the exact bound UDP socket(s), `PeerIdentityKeypair`,
    /// local/remote ICE credentials (`ufrag`/`pass`), and candidates when Peer ICE traffic arrives
    /// after a long manual copy/paste exchange wait (>30s..1800s).
    pub fn rearm_ice_checks_preserving_socket(&mut self, now: Instant) {
        let local_creds = self.agent.local_credentials().clone();
        let mut agent = Box::new(IceAgent::new(local_creds));
        agent.set_controlling(self.config.role == InternetRole::Host);
        agent.set_max_candidate_pairs(MAX_ICE_CANDIDATE_PAIRS);
        let tie = self.config.connection_id ^ ((self.config.connection_generation as u64) << 32);
        agent.set_control_tie_breaker(if self.config.role == InternetRole::Host {
            tie | 1
        } else {
            tie & !1
        });
        for sdp in &self.local_sdp_candidates {
            if let Ok(cand) = Candidate::from_sdp_string(sdp) {
                let _ = agent.add_local_candidate(cand);
            }
        }
        if let Some(ref rc) = self.remote_ice_creds {
            agent.set_remote_credentials(rc.clone());
            for sdp in &self.remote_sdp_candidates {
                if let Ok(mut cand) = Candidate::from_sdp_string(sdp) {
                    cand.set_ufrag(&rc.ufrag);
                    agent.add_remote_candidate(cand);
                }
            }
        }
        self.agent = agent;
        self.agent.handle_timeout(now);
        self.last_ice_state = IceConnectionState::Checking;
        self.checks_started_at = Some(now);
        self.state = InternetConnectionState::CheckingConnectivity;
    }

    pub fn peer_traffic_seen(&self) -> bool {
        let s = self.agent.stats();
        s.bind_request_recv > 0 || s.bind_success_recv > 0
    }

    pub fn candidate_type_labels(&self) -> Vec<String> {
        let mut out = Vec::new();
        for c in &self.local_candidates {
            let lbl = match c.kind {
                IceCandidateKind::Host => "Host",
                IceCandidateKind::ServerReflexive => "ServerReflexive",
                IceCandidateKind::PeerReflexive => "PeerReflexive",
                IceCandidateKind::Relay => "Relay",
            };
            if !out.iter().any(|x| x == lbl) {
                out.push(lbl.to_string());
            }
        }
        out
    }

    pub fn stun_status_label(&self) -> String {
        if !self.config.stun_config.enabled {
            "HostOnly".to_string()
        } else {
            format!(
                "{} (urls={})",
                self.stun_gatherer.state().label(),
                self.config.stun_config.urls.len()
            )
        }
    }

    pub fn agent_debug_summary(&self) -> String {
        let s = self.agent.stats();
        format!(
            "ice={:?},sent={},rx_req={},rx_ok={},nom_ev={},loc={},rem={}",
            self.agent.state(),
            s.bind_request_sent,
            s.bind_request_recv,
            s.bind_success_recv,
            s.nomination_send_count,
            self.local_candidates.len(),
            self.remote_candidates.len()
        )
    }

    pub fn is_gathering_finished(&self) -> bool {
        !matches!(self.state, InternetConnectionState::GatheringCandidates)
    }

    pub fn nominated_pair(&self) -> Option<(SocketAddr, SocketAddr)> {
        match (self.nominated_local, self.nominated_remote) {
            (Some(l), Some(r)) => Some((l, r)),
            _ => None,
        }
    }

    pub fn selected_path(&self) -> SelectedTransportPath {
        if let Some(remote_addr) = self.nominated_remote {
            let remote_is_punched = self.remote_candidates.iter().any(|c| {
                c.address == remote_addr
                    && matches!(
                        c.kind,
                        IceCandidateKind::ServerReflexive | IceCandidateKind::PeerReflexive
                    )
            });
            let local_is_srflx = self.local_candidates.iter().any(|c| {
                c.related_address == self.nominated_local
                    && c.kind == IceCandidateKind::ServerReflexive
            });
            if remote_is_punched || local_is_srflx {
                return SelectedTransportPath::IceHolePunched;
            }
        }
        SelectedTransportPath::DirectUdpIpv4
    }

    pub fn local_socket_addrs(&self) -> Vec<SocketAddr> {
        self.sockets.iter().map(|s| s.local_addr).collect()
    }

    /// Export manual out-of-band `BVN5C2:` descriptor WITHOUT closing sockets or rotating keys.
    pub fn export_local_descriptor(
        &self,
        ttl_secs: Option<u64>,
    ) -> Result<PeerConnectionDescriptor, String> {
        let primary_addr = self
            .local_candidates
            .iter()
            .find(|c| c.kind == IceCandidateKind::ServerReflexive)
            .map(|c| c.address)
            .unwrap_or(self.primary_local_addr);

        let creds = self.agent.local_credentials();
        PeerConnectionDescriptor::build_ice(
            self.config.connection_id,
            self.config.connection_generation,
            self.config.role,
            primary_addr,
            self.local_keys.public_identity(),
            Some(ttl_secs.unwrap_or(DEFAULT_DESCRIPTOR_TTL_SECS)),
            creds.ufrag.clone(),
            creds.pass.clone(),
            self.local_candidates.clone(),
            self.local_sdp_candidates.clone(),
        )
    }

    /// Import user-verified remote `BVN5C2:` descriptor, pin remote identity + ICE credentials,
    /// add candidates, and begin connectivity checks cleanly on existing sockets.
    pub fn import_remote_descriptor(
        &mut self,
        desc: &PeerConnectionDescriptor,
        expected_role: Option<InternetRole>,
        now_unix_s: u64,
    ) -> Result<ValidatedPeerDescriptor, String> {
        self.import_remote_descriptor_at(desc, expected_role, now_unix_s, Instant::now())
    }

    pub fn import_remote_descriptor_at(
        &mut self,
        desc: &PeerConnectionDescriptor,
        expected_role: Option<InternetRole>,
        now_unix_s: u64,
        now: Instant,
    ) -> Result<ValidatedPeerDescriptor, String> {
        let validated = desc.validate_for_ice_connect(
            expected_role,
            Some(self.config.connection_generation),
            now_unix_s,
        )?;
        if validated.connection_id != self.config.connection_id {
            return Err(format!(
                "connection_id mismatch: remote {} != local {}",
                validated.connection_id, self.config.connection_id
            ));
        }

        let ufrag = validated
            .ice_ufrag
            .clone()
            .ok_or_else(|| "missing remote ice_ufrag".to_string())?;
        let pass = validated
            .ice_pwd
            .clone()
            .ok_or_else(|| "missing remote ice_pwd".to_string())?;
        let remote_creds = IceCreds {
            ufrag: ufrag.clone(),
            pass,
        };
        self.agent.set_remote_credentials(remote_creds.clone());
        self.remote_ice_creds = Some(remote_creds);
        self.remote_identity = Some(validated.public_identity);

        let mut stored_sdp = Vec::new();
        let mut added = 0usize;
        for sdp in &validated.sdp_candidates {
            if added >= MAX_DESCRIPTOR_CANDIDATES {
                break;
            }
            if let Ok(mut cand) = Candidate::from_sdp_string(sdp) {
                if TransportAddressSet::validate_remote_candidate(cand.addr()).is_ok() {
                    cand.set_ufrag(&ufrag);
                    self.agent.add_remote_candidate(cand);
                    stored_sdp.push(sdp.clone());
                    added += 1;
                }
            }
        }
        // Fallback if remote only filled `ice_candidates` structs
        if added == 0 {
            for ic in validated
                .ice_candidates
                .iter()
                .take(MAX_DESCRIPTOR_CANDIDATES)
            {
                let is_cand = match ic.kind {
                    IceCandidateKind::Host => Candidate::host(ic.address, "udp"),
                    IceCandidateKind::ServerReflexive => Candidate::server_reflexive(
                        ic.address,
                        ic.related_address.unwrap_or(ic.address),
                        "udp",
                    ),
                    _ => Candidate::host(ic.address, "udp"),
                };
                if let Ok(mut cand) = is_cand {
                    stored_sdp.push(cand.to_sdp_string());
                    cand.set_ufrag(&ufrag);
                    self.agent.add_remote_candidate(cand);
                    added += 1;
                }
            }
        }
        if added == 0 {
            self.failure_kind = Some(InternetFailureKind::InvalidDescriptor);
            self.state = InternetConnectionState::Failed("no valid remote ICE candidates".into());
            return Err("no valid remote ICE candidates".to_string());
        }

        self.remote_sdp_candidates = stored_sdp;
        self.remote_candidates = validated.ice_candidates.clone();
        self.checks_started_at = Some(now);
        self.state = InternetConnectionState::CheckingConnectivity;
        Ok(validated)
    }

    pub fn cancel(&mut self) {
        self.stun_gatherer.cancel();
        self.state = InternetConnectionState::Disconnected("cancelled by user".to_string());
    }

    /// Drive non-blocking STUN gathering, ICE timers, incoming packet demultiplexing, and events.
    pub fn poll(&mut self, now: Instant) -> &InternetConnectionState {
        if matches!(
            self.state,
            InternetConnectionState::Failed(_) | InternetConnectionState::Disconnected(_)
        ) {
            return &self.state;
        }

        // 1. Outgoing STUN gather requests
        if matches!(self.state, InternetConnectionState::GatheringCandidates) {
            let out = self.stun_gatherer.poll_outgoing(now);
            for (from_local, dst, wire) in out {
                if let Some(sock) = self.sockets.iter_mut().find(|s| s.local_addr == from_local) {
                    let _ = sock.io.send_datagram(&wire, dst);
                }
            }
        }

        // 2. Drive ICE connectivity checks if remote credentials arrived
        if matches!(
            self.state,
            InternetConnectionState::CheckingConnectivity | InternetConnectionState::NominatingPair
        ) {
            if self.agent.poll_timeout().is_some_and(|t| now >= t)
                || self.agent.poll_timeout().is_none()
            {
                self.agent.handle_timeout(now);
            }
            self.flush_agent_transmits();
        }

        // 3. Single reader across owned sockets: demux STUN gather, ICE checks, and early BVNS packets
        let mut rx_buf = [0u8; MAX_INTERNET_PACKET_BYTES + 64];
        let mut incoming_stun_for_ice: Vec<(SocketAddr, SocketAddr, Vec<u8>)> = Vec::new();
        let mut fatal_socket_err: Option<String> = None;
        for sock in &mut self.sockets {
            loop {
                match sock.io.recv_datagram(&mut rx_buf) {
                    Ok(Some((n, src))) => {
                        if n > MAX_INTERNET_PACKET_BYTES
                            || !src.is_ipv4()
                            || src.ip().is_unspecified()
                            || src.port() == 0
                        {
                            self.malformed_packets_ignored += 1;
                            continue;
                        }
                        let pkt_bytes = &rx_buf[..n];
                        if looks_like_stun_packet(pkt_bytes) {
                            if self.stun_gatherer.handle_incoming(
                                sock.local_addr,
                                src,
                                pkt_bytes,
                                now,
                            ) {
                                self.stun_packets_handled += 1;
                                continue;
                            }
                            incoming_stun_for_ice.push((sock.local_addr, src, pkt_bytes.to_vec()));
                        } else if n >= 4 && pkt_bytes[0..4] == INTERNET_WIRE_MAGIC {
                            if self.early_bvns.len() < MAX_EARLY_BVNS_PACKETS {
                                self.early_bvns.push_back((src, pkt_bytes.to_vec()));
                            }
                        } else {
                            self.malformed_packets_ignored += 1;
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        fatal_socket_err = Some(format!(
                            "local socket {} unavailable (adapter may have been removed): {e}",
                            sock.local_addr
                        ));
                        break;
                    }
                }
            }
        }
        if let Some(reason) = fatal_socket_err {
            self.failure_kind = Some(InternetFailureKind::ConnectivityChecksFailed);
            self.state = InternetConnectionState::Failed(reason);
            return &self.state;
        }

        // Apply any newly discovered STUN srflx candidates cleanly to IceAgent
        self.sync_discovered_stun_candidates();

        // If ICE checks stalled during a long human copy/paste delay (>30s) before peer
        // traffic arrived, re-arm `IceAgent` cleanly on the SAME socket & ICE credentials.
        if !incoming_stun_for_ice.is_empty()
            && !self.peer_traffic_seen()
            && matches!(self.last_ice_state, IceConnectionState::Disconnected)
        {
            self.rearm_ice_checks_preserving_socket(now);
        }

        // Feed STUN connectivity check traffic to `is::IceAgent`
        for (dst_local, src, raw) in incoming_stun_for_ice {
            if let Ok(message) = StunMessage::parse(&raw) {
                let pkt = StunPacket {
                    proto: Protocol::Udp,
                    source: src,
                    destination: dst_local,
                    message,
                };
                if self.agent.handle_packet(now, pkt) {
                    self.stun_packets_handled += 1;
                }
            } else {
                self.malformed_packets_ignored += 1;
            }
        }

        if matches!(
            self.state,
            InternetConnectionState::CheckingConnectivity | InternetConnectionState::NominatingPair
        ) {
            self.flush_agent_transmits();
            while let Some(ev) = self.agent.poll_event() {
                match ev {
                    IceAgentEvent::IceConnectionStateChange(st) => {
                        self.last_ice_state = st;
                    }
                    IceAgentEvent::DiscoveredRecv { source, .. } => {
                        if !self.discovered_recv.contains(&source) {
                            self.discovered_recv.push(source);
                        }
                    }
                    IceAgentEvent::NominatedSend {
                        source,
                        destination,
                        ..
                    } if TransportAddressSet::validate_remote_candidate(destination).is_ok() => {
                        self.nominated_local = Some(source);
                        self.nominated_remote = Some(destination);
                        self.state = InternetConnectionState::NominatingPair;
                    }
                    _ => {}
                }
            }
            if self.nominated_local.is_some()
                && self.nominated_remote.is_some()
                && self.last_ice_state.is_connected()
            {
                self.state = InternetConnectionState::NominatingPair;
            }
        }

        // 4. Timeouts
        if matches!(self.state, InternetConnectionState::GatheringCandidates) {
            match self.stun_gatherer.state().clone() {
                StunGatherState::Completed => {
                    self.state = InternetConnectionState::WaitingForPeerInfo;
                }
                StunGatherState::TimedOut | StunGatherState::Failed(_) => {
                    if self.config.require_stun_success || self.local_candidates.is_empty() {
                        self.failure_kind = Some(InternetFailureKind::StunServerUnreachable);
                        self.state = InternetConnectionState::Failed(
                            "STUN server unreachable (candidate gathering failed)".to_string(),
                        );
                    } else {
                        // Fall back gracefully to local Host candidates if STUN unreachable
                        self.state = InternetConnectionState::WaitingForPeerInfo;
                    }
                }
                _ => {}
            }
        } else if matches!(self.state, InternetConnectionState::CheckingConnectivity) {
            if let Some(started) = self.checks_started_at {
                if now.saturating_duration_since(started) >= self.config.ice_timeout {
                    self.failure_kind = Some(InternetFailureKind::DirectConnectionUnavailable);
                    self.state = InternetConnectionState::Failed(DIRECT_P2P_UNAVAILABLE_MSG.into());
                }
            }
        }

        &self.state
    }

    fn sync_discovered_stun_candidates(&mut self) {
        let mut new_cands = Vec::new();
        for disc in self.stun_gatherer.discovered() {
            let already = self.local_candidates.iter().any(|c| {
                c.kind == IceCandidateKind::ServerReflexive
                    && c.address == disc.mapped_addr
                    && c.related_address == Some(disc.base_local_addr)
            });
            if !already && self.local_candidates.len() + new_cands.len() < MAX_LOCAL_CANDIDATES {
                if let Ok(cand) =
                    Candidate::server_reflexive(disc.mapped_addr, disc.base_local_addr, "udp")
                {
                    let sdp = cand.to_sdp_string();
                    let ic = IceCandidate {
                        foundation: format!("srflx-{}", disc.mapped_addr.ip()),
                        component_id: 1,
                        protocol: IceTransportProtocol::Udp,
                        priority: cand.prio(),
                        address: disc.mapped_addr,
                        kind: IceCandidateKind::ServerReflexive,
                        related_address: Some(disc.base_local_addr),
                        generation: self.config.connection_generation,
                    };
                    new_cands.push((cand, ic, sdp));
                }
            }
        }
        for (cand, ic, sdp) in new_cands {
            let _ = self.agent.add_local_candidate(cand);
            self.local_candidates.push(ic);
            self.local_sdp_candidates.push(sdp);
        }
    }

    fn flush_agent_transmits(&mut self) {
        while let Some(tx) = self.agent.poll_transmit() {
            let idx = self
                .sockets
                .iter()
                .position(|s| s.local_addr == tx.source)
                .unwrap_or(0);
            if let Some(sock) = self.sockets.get_mut(idx) {
                let _ = sock.io.send_datagram(&tx.contents, tx.destination);
            }
        }
    }

    pub fn is_nomination_ready(&self) -> bool {
        self.nominated_local.is_some()
            && self.nominated_remote.is_some()
            && self.remote_identity.is_some()
            && matches!(self.state, InternetConnectionState::NominatingPair)
    }

    /// Consume the ICE coordinator, taking ownership of the EXACT UDP socket bound to the
    /// nominated local candidate (plus early buffered `BVNS` packets and ongoing `IceAgent` consent hook),
    /// and construct `SecurePeerTransport` enforcing strict mutual Noise_XX authentication.
    pub fn into_secure_transport(
        mut self,
        noise_timeout: Duration,
    ) -> Result<SecurePeerTransport, LanTransportError> {
        let Some(nominated_local) = self.nominated_local else {
            return Err(LanTransportError::Rejected(
                DIRECT_P2P_UNAVAILABLE_MSG.to_string(),
            ));
        };
        let Some(nominated_remote) = self.nominated_remote else {
            return Err(LanTransportError::Rejected(
                DIRECT_P2P_UNAVAILABLE_MSG.to_string(),
            ));
        };
        let Some(remote_pk) = self.remote_identity else {
            return Err(LanTransportError::Rejected(
                "cannot elevate to Noise transport without pinned remote public identity"
                    .to_string(),
            ));
        };

        let selected_path = self.selected_path();
        let sock_pos = self
            .sockets
            .iter()
            .position(|s| s.local_addr == nominated_local)
            .unwrap_or(0);
        let selected_sock = self.sockets.swap_remove(sock_pos);

        let mut cfg =
            InternetTransportConfig::for_ice_mutual(self.config.role, self.config.connection_id);
        cfg.connection_timeout = noise_timeout;

        let mut secure = SecurePeerTransport::with_io(
            selected_sock.io,
            self.config.bind_addr,
            cfg,
            self.local_keys,
        )?;
        secure.configure_remote_peer(Some(nominated_remote), Some(remote_pk))?;
        secure.attach_ice_context(Some(self.agent), self.early_bvns, selected_path);
        Ok(secure)
    }
}
