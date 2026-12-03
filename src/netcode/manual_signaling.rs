//! Phase 5C-3 Manual Signaling, Versioned Connection Codes (`BVN-INVITE1:` / `BVN-REPLY1:`),
//! Non-Blocking State Machine, Lifecycle Preservation, and Security Validation.
//!
//! Zero server cost: players copy/paste Invite and Reply codes out-of-band without signaling
//! servers, external databases, or relay infrastructure. All credentials and keys live strictly in
//! memory for the active connection attempt and are scrubbed/dropped on expiry or cancellation.

use crate::netcode::connection_fallback::{ConnectionFailureCategory, RELAY_FALLBACK_STATUS_MSG};
use crate::netcode::ice_session::{IceCoordinatorConfig, IcePeerCoordinator, InternetFailureKind};
use crate::netcode::internet_peer::{
    current_unix_timestamp_secs, generate_secure_connection_id, InternetRole,
    PeerConnectionDescriptor, ValidatedPeerDescriptor, ICE_CONN_PROTOCOL_VERSION,
    MAX_DESCRIPTOR_CANDIDATES, MAX_DESCRIPTOR_TTL_SECS,
};
use crate::netcode::internet_transport::{InternetConnectionState, SecurePeerTransport};
use crate::netcode::net_diag::InternetIceDiagnostics;
use crate::netcode::stun_client::StunGatherState;
use crate::netcode::transport_abstraction::{SelectedTransportPath, StunServerConfig};
use crate::netcode::udp_transport::LanTransportError;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

pub const MANUAL_SIGNALING_FORMAT_VERSION: u16 = 1;
pub const INVITE_CODE_PREFIX: &str = "BVN-INVITE1:";
pub const REPLY_CODE_PREFIX: &str = "BVN-REPLY1:";
pub const MAX_SIGNALING_CODE_CHARS: usize = 6144;
pub const MAX_DECODED_PAYLOAD_BYTES: usize = 4096;
pub const DEFAULT_INVITE_TTL_SECS: u64 = 1800;
pub const DEFAULT_ICE_ACTIVE_TIMEOUT_MS: u64 = 12_000;
/// Manual out-of-band code exchange wait matches `DEFAULT_INVITE_TTL_SECS` (30 min, finite),
/// strictly decoupled from `DEFAULT_ICE_ACTIVE_TIMEOUT_MS` (12s active hole-punching window).
pub const DEFAULT_MANUAL_EXCHANGE_WAIT_SECS: u64 = DEFAULT_INVITE_TTL_SECS;
pub const DEFAULT_GUEST_EXCHANGE_WAIT_MS: u64 = DEFAULT_MANUAL_EXCHANGE_WAIT_SECS * 1000;
pub const DEFAULT_NOISE_AUTH_TIMEOUT_MS: u64 = 8_000;
pub const MAX_ROOM_NAME_LEN: usize = 48;

pub const DIRECT_P2P_USER_FAILURE_MSG: &str =
    "Direct P2P connection unavailable. Your network may require a relay or virtual LAN fallback.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignalingMessageKind {
    Offer,
    Answer,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionCodeEnvelope {
    pub format_version: u16,
    pub kind: SignalingMessageKind,
    pub offer_id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_name: Option<String>,
    pub descriptor: PeerConnectionDescriptor,
}

impl fmt::Debug for ConnectionCodeEnvelope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConnectionCodeEnvelope")
            .field("format_version", &self.format_version)
            .field("kind", &self.kind)
            .field("offer_id", &self.offer_id)
            .field("room_name", &self.room_name)
            .field("descriptor", &self.descriptor)
            .finish()
    }
}

#[derive(Clone)]
pub struct InviteOffer {
    pub raw_code: String,
    pub envelope: ConnectionCodeEnvelope,
    pub validated: ValidatedPeerDescriptor,
}

impl fmt::Debug for InviteOffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InviteOffer")
            .field("code_len", &self.raw_code.len())
            .field("envelope", &self.envelope)
            .field(
                "peer_fp",
                &self.validated.public_identity.short_fingerprint(),
            )
            .finish()
    }
}

#[derive(Clone)]
pub struct InviteAnswer {
    pub raw_code: String,
    pub envelope: ConnectionCodeEnvelope,
    pub validated: ValidatedPeerDescriptor,
}

impl fmt::Debug for InviteAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InviteAnswer")
            .field("code_len", &self.raw_code.len())
            .field("envelope", &self.envelope)
            .field(
                "peer_fp",
                &self.validated.public_identity.short_fingerprint(),
            )
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManualSignalingError {
    InvalidInviteCode(String),
    InvalidReplyCode(String),
    InviteExpired,
    NatMappingExpired(String),
    IncompatibleVersion(String),
    ReplyMismatchedOffer(String),
    CandidateGatheringFailed(String),
    StunServerUnavailable(String),
    IceConnectivityFailed(String),
    PeerAuthenticationFailed(String),
    DirectP2pUnavailable,
    Cancelled,
    AlreadyConsumed(String),
}

impl ManualSignalingError {
    pub fn user_message(&self) -> String {
        match self {
            Self::InvalidInviteCode(r) => format!("Invalid Invite Code: {r}"),
            Self::InvalidReplyCode(r) => format!("Invalid Reply Code: {r}"),
            Self::InviteExpired => {
                "Invite expired. Generate a fresh Invite Code to start a new attempt.".to_string()
            }
            Self::NatMappingExpired(r) => format!(
                "Network address mapping expired or changed ({r}). Create a new Invitation."
            ),
            Self::IncompatibleVersion(r) => format!("Incompatible version: {r}"),
            Self::ReplyMismatchedOffer(r) => {
                format!("Reply belongs to another invitation or stale attempt: {r}")
            }
            Self::CandidateGatheringFailed(r) => format!("Candidate gathering failed: {r}"),
            Self::StunServerUnavailable(r) => format!("STUN server unavailable: {r}"),
            Self::IceConnectivityFailed(r) => format!("ICE connectivity failed: {r}"),
            Self::PeerAuthenticationFailed(r) => format!("Peer authentication failed: {r}"),
            Self::DirectP2pUnavailable => DIRECT_P2P_USER_FAILURE_MSG.to_string(),
            Self::Cancelled => "Connection attempt cancelled.".to_string(),
            Self::AlreadyConsumed(r) => format!("Reply Code already processed: {r}"),
        }
    }
}

impl fmt::Display for ManualSignalingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.user_message())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManualSignalingState {
    Idle,
    GatheringCandidates,
    InviteReady,
    WaitingForReply,
    ProcessingInvite,
    ReplyReady,
    CheckingConnectivity,
    Authenticating,
    Connected,
    Expired,
    Cancelled,
    Failed(ManualSignalingError),
}

impl ManualSignalingState {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::GatheringCandidates => "GatheringCandidates",
            Self::InviteReady => "InviteReady",
            Self::WaitingForReply => "WaitingForReply",
            Self::ProcessingInvite => "ProcessingInvite",
            Self::ReplyReady => "ReplyReady",
            Self::CheckingConnectivity => "CheckingConnectivity",
            Self::Authenticating => "Authenticating",
            Self::Connected => "Connected",
            Self::Expired => "Expired",
            Self::Cancelled => "Cancelled",
            Self::Failed(_) => "Failed",
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Expired | Self::Cancelled | Self::Failed(_) | Self::Connected
        )
    }
}

#[derive(Clone, Debug)]
pub struct ManualHostConfig {
    pub room_name: String,
    pub bind_addr: SocketAddr,
    pub stun_config: StunServerConfig,
    pub invite_ttl_secs: u64,
    pub connection_generation: u32,
    pub stun_timeout: Duration,
    pub ice_active_timeout: Duration,
    pub auth_timeout: Duration,
    pub require_stun_success: bool,
    pub allow_loopback: bool,
    pub allow_vpn_adapters: bool,
}

impl ManualHostConfig {
    pub fn new(room_name: String, bind_addr: SocketAddr) -> Self {
        Self {
            room_name,
            bind_addr,
            stun_config: StunServerConfig::disabled(),
            invite_ttl_secs: DEFAULT_INVITE_TTL_SECS,
            connection_generation: 1,
            stun_timeout: Duration::from_millis(2000),
            ice_active_timeout: Duration::from_millis(DEFAULT_ICE_ACTIVE_TIMEOUT_MS),
            auth_timeout: Duration::from_millis(DEFAULT_NOISE_AUTH_TIMEOUT_MS),
            require_stun_success: false,
            allow_loopback: bind_addr.ip().is_loopback() || bind_addr.ip().is_unspecified(),
            allow_vpn_adapters: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ManualGuestConfig {
    pub bind_addr: SocketAddr,
    pub stun_config: StunServerConfig,
    pub stun_timeout: Duration,
    pub exchange_wait_timeout: Duration,
    pub ice_active_timeout: Duration,
    pub auth_timeout: Duration,
    pub require_stun_success: bool,
    pub allow_loopback: bool,
    pub allow_vpn_adapters: bool,
}

impl ManualGuestConfig {
    pub fn new(bind_addr: SocketAddr) -> Self {
        Self {
            bind_addr,
            stun_config: StunServerConfig::disabled(),
            stun_timeout: Duration::from_millis(2000),
            exchange_wait_timeout: Duration::from_millis(DEFAULT_GUEST_EXCHANGE_WAIT_MS),
            ice_active_timeout: Duration::from_millis(DEFAULT_ICE_ACTIVE_TIMEOUT_MS),
            auth_timeout: Duration::from_millis(DEFAULT_NOISE_AUTH_TIMEOUT_MS),
            require_stun_success: false,
            allow_loopback: bind_addr.ip().is_loopback() || bind_addr.ip().is_unspecified(),
            allow_vpn_adapters: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectedInternetPeerInfo {
    pub role: InternetRole,
    pub room_name: String,
    pub connection_id: u64,
    pub connection_generation: u32,
    pub offer_id: u64,
    pub peer_addr: SocketAddr,
    pub nominated_pair: Option<(SocketAddr, SocketAddr)>,
    pub selected_path: SelectedTransportPath,
    pub peer_fingerprint: String,
    pub stun_rtt_ms: Option<u64>,
    pub gathering_duration_ms: Option<u64>,
    pub connection_establishment_ms: Option<u64>,
    pub candidate_count: usize,
    pub candidate_types: Vec<String>,
    pub stun_status: String,
    pub is_loopback_session: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignalingTimingBreakdown {
    pub code_ttl_secs: u64,
    pub code_remaining_secs: Option<u64>,
    pub exchange_wait_window_secs: u64,
    pub nat_mapping_status: String,
    pub nat_keepalive_age_secs: Option<u64>,
    pub ice_active_timeout_ms: u64,
}

/// Non-blocking single-context manual signaling + ICE + Noise connection manager.
pub struct ManualSignalingSession {
    role: InternetRole,
    state: ManualSignalingState,
    offer_id: u64,
    connection_id: u64,
    connection_generation: u32,
    room_name: String,
    expires_unix_s: Option<u64>,
    invite_ttl_secs: u64,
    ice_active_timeout: Duration,
    guest_exchange_wait_timeout: Duration,
    auth_timeout: Duration,
    gathering_started_at: Option<Instant>,
    gathering_duration_ms: Option<u64>,
    connect_started_at: Option<Instant>,
    connection_establishment_ms: Option<u64>,
    ice_coordinator: Option<IcePeerCoordinator>,
    secure_transport: Option<SecurePeerTransport>,
    local_invite_code: Option<String>,
    local_reply_code: Option<String>,
    remote_invite: Option<InviteOffer>,
    remote_peer_fingerprint: Option<String>,
    nominated_pair: Option<(SocketAddr, SocketAddr)>,
    selected_path: Option<SelectedTransportPath>,
    candidate_count: usize,
    candidate_types: Vec<String>,
    stun_status: String,
    stun_rtt_ms: Option<u64>,
    gathering_state_label: String,
    pair_check_status_label: String,
    noise_auth_status_label: String,
    reply_imported: bool,
    guest_checks_started: bool,
    guest_tightened_to_active_timeout: bool,
    consumed_reply_hashes: HashSet<u64>,
    last_error: Option<ManualSignalingError>,
}

impl fmt::Debug for ManualSignalingSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ManualSignalingSession")
            .field("role", &self.role)
            .field("state", &self.state)
            .field("offer_id", &self.offer_id)
            .field("connection_id", &self.connection_id)
            .field("connection_generation", &self.connection_generation)
            .field("room_name", &self.room_name)
            .field(
                "local_invite_code",
                &self.local_invite_code.as_ref().map(|_| "[REDACTED]"),
            )
            .field(
                "local_reply_code",
                &self.local_reply_code.as_ref().map(|_| "[REDACTED]"),
            )
            .field("remote_peer_fingerprint", &self.remote_peer_fingerprint)
            .finish()
    }
}

impl ManualSignalingSession {
    /// Host step 1: validate STUN consent/config, bind UDP socket ONCE, generate identity/offer,
    /// and begin gathering candidates (`GatheringCandidates` or direct `InviteReady`).
    pub fn host_start_invite(cfg: ManualHostConfig) -> Result<Self, ManualSignalingError> {
        let now_s = current_unix_timestamp_secs();
        Self::host_start_invite_at(cfg, now_s)
    }

    pub fn host_start_invite_at(
        cfg: ManualHostConfig,
        now_unix_s: u64,
    ) -> Result<Self, ManualSignalingError> {
        cfg.stun_config
            .validate_for_gathering()
            .map_err(ManualSignalingError::StunServerUnavailable)?;
        let room = sanitize_room_name(&cfg.room_name);
        let ttl = cfg
            .invite_ttl_secs
            .clamp(1, crate::netcode::internet_peer::MAX_DESCRIPTOR_TTL_SECS);
        let cid = generate_secure_connection_id()
            .map_err(ManualSignalingError::CandidateGatheringFailed)?;
        let offer_id = generate_secure_connection_id()
            .map_err(ManualSignalingError::CandidateGatheringFailed)?;
        let gen = cfg.connection_generation.max(1);

        let mut ice_cfg = IceCoordinatorConfig::for_role(InternetRole::Host, cid, cfg.bind_addr);
        ice_cfg.connection_generation = gen;
        ice_cfg.stun_config = cfg.stun_config.clone();
        ice_cfg.stun_timeout = cfg.stun_timeout;
        ice_cfg.ice_timeout = cfg.ice_active_timeout;
        ice_cfg.require_stun_success = cfg.require_stun_success;
        ice_cfg.allow_loopback = cfg.allow_loopback;
        ice_cfg.allow_vpn_adapters = cfg.allow_vpn_adapters;

        let coord = IcePeerCoordinator::bind_and_prepare(ice_cfg)
            .map_err(|e| map_ice_init_err(e, cfg.stun_config.enabled))?;
        let gathering_started_at = Some(Instant::now());
        let stun_status = coord.stun_status_label();
        let candidate_count = coord.local_candidates().len();
        let candidate_types = coord.candidate_type_labels();

        let mut sess = Self {
            role: InternetRole::Host,
            state: ManualSignalingState::GatheringCandidates,
            offer_id,
            connection_id: cid,
            connection_generation: gen,
            room_name: room,
            expires_unix_s: Some(now_unix_s.saturating_add(ttl)),
            invite_ttl_secs: ttl,
            ice_active_timeout: cfg.ice_active_timeout,
            guest_exchange_wait_timeout: Duration::from_millis(DEFAULT_GUEST_EXCHANGE_WAIT_MS),
            auth_timeout: cfg.auth_timeout,
            gathering_started_at,
            gathering_duration_ms: None,
            connect_started_at: None,
            connection_establishment_ms: None,
            ice_coordinator: Some(coord),
            secure_transport: None,
            local_invite_code: None,
            local_reply_code: None,
            remote_invite: None,
            remote_peer_fingerprint: None,
            nominated_pair: None,
            selected_path: None,
            candidate_count,
            candidate_types,
            stun_status,
            stun_rtt_ms: None,
            gathering_state_label: "Gathering".to_string(),
            pair_check_status_label: "Pending".to_string(),
            noise_auth_status_label: "Pending".to_string(),
            reply_imported: false,
            guest_checks_started: false,
            guest_tightened_to_active_timeout: false,
            consumed_reply_hashes: HashSet::new(),
            last_error: None,
        };

        if sess
            .ice_coordinator
            .as_ref()
            .is_some_and(IcePeerCoordinator::is_gathering_finished)
        {
            sess.finalize_host_invite(Instant::now(), now_unix_s);
        }
        Ok(sess)
    }

    /// Guest step 1: validate Invite Code (`BVN-INVITE1:`), pin Host identity + connection context,
    /// bind UDP socket ONCE, and start gathering candidates before producing `BVN-REPLY1:`.
    pub fn guest_from_invite_code(
        raw_invite: &str,
        cfg: ManualGuestConfig,
        now_unix_s: u64,
    ) -> Result<Self, ManualSignalingError> {
        Self::guest_from_invite_code_at(raw_invite, cfg, Instant::now(), now_unix_s)
    }

    pub fn guest_from_invite_code_at(
        raw_invite: &str,
        cfg: ManualGuestConfig,
        now: Instant,
        now_unix_s: u64,
    ) -> Result<Self, ManualSignalingError> {
        let offer = decode_invite_code(raw_invite, now_unix_s)?;
        cfg.stun_config
            .validate_for_gathering()
            .map_err(ManualSignalingError::StunServerUnavailable)?;

        let mut ice_cfg = IceCoordinatorConfig::for_role(
            InternetRole::Guest,
            offer.validated.connection_id,
            cfg.bind_addr,
        );
        ice_cfg.connection_generation = offer.validated.connection_generation;
        ice_cfg.stun_config = cfg.stun_config.clone();
        ice_cfg.stun_timeout = cfg.stun_timeout;
        ice_cfg.ice_timeout = cfg.exchange_wait_timeout;
        ice_cfg.require_stun_success = cfg.require_stun_success;
        ice_cfg.allow_loopback = cfg.allow_loopback;
        ice_cfg.allow_vpn_adapters = cfg.allow_vpn_adapters;

        let coord = IcePeerCoordinator::bind_and_prepare(ice_cfg)
            .map_err(|e| map_ice_init_err(e, cfg.stun_config.enabled))?;
        let stun_status = coord.stun_status_label();
        let candidate_count = coord.local_candidates().len();
        let candidate_types = coord.candidate_type_labels();
        let room_name = offer
            .envelope
            .room_name
            .clone()
            .unwrap_or_else(|| "Internet Room".to_string());
        let host_fp = offer.validated.public_identity.short_fingerprint();
        let exp = offer.validated.expires_unix_s;
        let cid = offer.validated.connection_id;
        let gen = offer.validated.connection_generation;
        let offer_id = offer.envelope.offer_id;

        let mut sess = Self {
            role: InternetRole::Guest,
            state: ManualSignalingState::GatheringCandidates,
            offer_id,
            connection_id: cid,
            connection_generation: gen,
            room_name,
            expires_unix_s: exp,
            invite_ttl_secs: DEFAULT_INVITE_TTL_SECS,
            ice_active_timeout: cfg.ice_active_timeout,
            guest_exchange_wait_timeout: cfg.exchange_wait_timeout,
            auth_timeout: cfg.auth_timeout,
            gathering_started_at: Some(Instant::now()),
            gathering_duration_ms: None,
            connect_started_at: None,
            connection_establishment_ms: None,
            ice_coordinator: Some(coord),
            secure_transport: None,
            local_invite_code: None,
            local_reply_code: None,
            remote_invite: Some(offer),
            remote_peer_fingerprint: Some(host_fp),
            nominated_pair: None,
            selected_path: None,
            candidate_count,
            candidate_types,
            stun_status,
            stun_rtt_ms: None,
            gathering_state_label: "Gathering".to_string(),
            pair_check_status_label: "Pending".to_string(),
            noise_auth_status_label: "Pending".to_string(),
            reply_imported: false,
            guest_checks_started: false,
            guest_tightened_to_active_timeout: false,
            consumed_reply_hashes: HashSet::new(),
            last_error: None,
        };

        if sess
            .ice_coordinator
            .as_ref()
            .is_some_and(IcePeerCoordinator::is_gathering_finished)
        {
            sess.finalize_guest_reply(now, now_unix_s);
        }
        Ok(sess)
    }

    /// Host transitions `InviteReady` -> `WaitingForReply` explicitly when code has been exported/copied.
    pub fn mark_waiting_for_reply(&mut self) {
        if matches!(self.state, ManualSignalingState::InviteReady) {
            self.state = ManualSignalingState::WaitingForReply;
        }
    }

    /// Host step 2: validate Reply Code (`BVN-REPLY1:`), verify binding to active offer & generation,
    /// reject duplicates/stale/cancelled sessions, pin Guest key, import candidates onto the SAME socket,
    /// and enter `CheckingConnectivity`.
    pub fn host_import_reply_code(
        &mut self,
        raw_reply: &str,
        now_unix_s: u64,
    ) -> Result<(), ManualSignalingError> {
        self.host_import_reply_code_at(raw_reply, Instant::now(), now_unix_s)
    }

    pub fn host_import_reply_code_at(
        &mut self,
        raw_reply: &str,
        now: Instant,
        now_unix_s: u64,
    ) -> Result<(), ManualSignalingError> {
        if self.role != InternetRole::Host {
            return Err(ManualSignalingError::InvalidReplyCode(
                "only Host can import a Reply Code".to_string(),
            ));
        }
        match &self.state {
            ManualSignalingState::Cancelled => return Err(ManualSignalingError::Cancelled),
            ManualSignalingState::Expired => return Err(ManualSignalingError::InviteExpired),
            ManualSignalingState::Failed(e) => return Err(e.clone()),
            ManualSignalingState::InviteReady | ManualSignalingState::WaitingForReply => {}
            other => {
                return Err(ManualSignalingError::AlreadyConsumed(format!(
                    "unexpected state {} for Reply import",
                    other.label()
                )));
            }
        }
        if self.is_expired_at(now_unix_s) {
            self.expire_cleanup();
            return Err(ManualSignalingError::InviteExpired);
        }
        if self.reply_imported {
            return Err(ManualSignalingError::AlreadyConsumed(
                "a Reply Code has already been accepted for this Invite".to_string(),
            ));
        }
        let normalized_reply = normalize_connection_code_paste(raw_reply);
        let reply_hash = fnv1a_str_hash(&normalized_reply);
        if self.consumed_reply_hashes.contains(&reply_hash) {
            return Err(ManualSignalingError::AlreadyConsumed(
                "duplicate Reply Code rejected".to_string(),
            ));
        }

        let answer = decode_reply_code(
            &normalized_reply,
            Some(self.connection_generation),
            now_unix_s,
        )?;
        if answer.envelope.offer_id != self.offer_id {
            return Err(ManualSignalingError::ReplyMismatchedOffer(format!(
                "offer_id mismatch (got {}, expected {})",
                answer.envelope.offer_id, self.offer_id
            )));
        }
        if answer.validated.connection_id != self.connection_id {
            return Err(ManualSignalingError::ReplyMismatchedOffer(format!(
                "connection_id mismatch (got {}, expected {})",
                answer.validated.connection_id, self.connection_id
            )));
        }
        if let Some(ref coord) = self.ice_coordinator {
            if answer.validated.public_identity == coord.local_public_identity() {
                return Err(ManualSignalingError::InvalidReplyCode(
                    "Reply Code carries the Host's own public identity".to_string(),
                ));
            }
        }

        let coord = self
            .ice_coordinator
            .as_mut()
            .ok_or(ManualSignalingError::Cancelled)?;
        coord.set_ice_timeout(self.ice_active_timeout);
        coord
            .import_remote_descriptor_at(
                &answer.envelope.descriptor,
                Some(InternetRole::Guest),
                now_unix_s,
                now,
            )
            .map_err(ManualSignalingError::IceConnectivityFailed)?;

        self.consumed_reply_hashes.insert(reply_hash);
        self.reply_imported = true;
        self.remote_peer_fingerprint = Some(answer.validated.public_identity.short_fingerprint());
        self.connect_started_at = Some(now);
        self.pair_check_status_label = "Checking".to_string();
        self.state = ManualSignalingState::CheckingConnectivity;
        Ok(())
    }

    /// Guest optional explicit transition from `ReplyReady` to `CheckingConnectivity` once ready to wait.
    pub fn guest_begin_waiting_for_host(
        &mut self,
        now_unix_s: u64,
    ) -> Result<(), ManualSignalingError> {
        if self.role != InternetRole::Guest {
            return Ok(());
        }
        if self.is_expired_at(now_unix_s) {
            self.expire_cleanup();
            return Err(ManualSignalingError::InviteExpired);
        }
        if matches!(self.state, ManualSignalingState::ReplyReady) {
            self.state = ManualSignalingState::CheckingConnectivity;
        }
        Ok(())
    }

    /// Non-blocking tick advancing STUN gathering, ICE checks, socket handoff, Noise_XX, and expiry.
    pub fn poll(&mut self, now: Instant, now_unix_s: u64) -> &ManualSignalingState {
        if self.state.is_terminal() {
            return &self.state;
        }

        // Only expire pre-connected signaling states; once Connected or actively Authenticating,
        // TTL of the initial Invite text no longer kills an established cryptographic session.
        if matches!(
            self.state,
            ManualSignalingState::GatheringCandidates
                | ManualSignalingState::InviteReady
                | ManualSignalingState::WaitingForReply
                | ManualSignalingState::ProcessingInvite
                | ManualSignalingState::ReplyReady
        ) && self.is_expired_at(now_unix_s)
        {
            self.expire_cleanup();
            return &self.state;
        }

        match self.state {
            ManualSignalingState::GatheringCandidates => {
                if let Some(ref mut coord) = self.ice_coordinator {
                    let st = coord.poll(now).clone();
                    self.gathering_state_label = coord.stun_state().label().to_string();
                    self.stun_status = coord.stun_status_label();
                    self.stun_rtt_ms = coord.stun_rtt_ms();
                    self.candidate_count = coord.local_candidates().len();
                    self.candidate_types = coord.candidate_type_labels();
                    if let InternetConnectionState::Failed(reason) = st {
                        let err = if coord.failure_kind()
                            == Some(InternetFailureKind::StunServerUnreachable)
                        {
                            ManualSignalingError::StunServerUnavailable(reason)
                        } else {
                            ManualSignalingError::CandidateGatheringFailed(reason)
                        };
                        self.fail_and_cleanup(err);
                        return &self.state;
                    }
                    if coord.is_gathering_finished() {
                        match self.role {
                            InternetRole::Host => self.finalize_host_invite(now, now_unix_s),
                            InternetRole::Guest => self.finalize_guest_reply(now, now_unix_s),
                        }
                    }
                }
            }
            ManualSignalingState::InviteReady | ManualSignalingState::WaitingForReply => {
                // Keep socket alive, buffer stray packets, and verify STUN NAT mapping without starting ICE check timeout.
                let mut nat_err: Option<String> = None;
                if let Some(ref mut coord) = self.ice_coordinator {
                    let _ = coord.poll(now);
                    if let Err(reason) = coord.poll_wait_maintenance(now) {
                        nat_err = Some(reason);
                    }
                }
                if let Some(reason) = nat_err {
                    self.fail_and_cleanup(ManualSignalingError::NatMappingExpired(reason));
                    return &self.state;
                }
            }
            ManualSignalingState::ReplyReady | ManualSignalingState::CheckingConnectivity => {
                // Check Guest exchange timeout vs active check timeout cleanly.
                if self.role == InternetRole::Guest && !self.guest_checks_started {
                    self.finalize_guest_reply(now, now_unix_s);
                    return &self.state;
                }
                let mut handoff_ready = false;
                let mut ice_failure: Option<ManualSignalingError> = None;
                if let Some(ref mut coord) = self.ice_coordinator {
                    if self.role == InternetRole::Guest && !coord.peer_traffic_seen() {
                        if let Err(reason) = coord.poll_wait_maintenance(now) {
                            ice_failure = Some(ManualSignalingError::NatMappingExpired(reason));
                        }
                    }
                    if ice_failure.is_none()
                        && self.role == InternetRole::Guest
                        && !self.guest_tightened_to_active_timeout
                        && coord.peer_traffic_seen()
                    {
                        self.guest_tightened_to_active_timeout = true;
                        coord.set_ice_timeout(self.ice_active_timeout);
                        coord.reset_ice_check_timer_at(now);
                        if self.connect_started_at.is_none() {
                            self.connect_started_at = Some(now);
                        }
                        self.state = ManualSignalingState::CheckingConnectivity;
                        self.pair_check_status_label = "Checking".to_string();
                    }
                    if ice_failure.is_none() {
                        let st = coord.poll(now).clone();
                        self.stun_rtt_ms = coord.stun_rtt_ms();
                        self.candidate_count = coord.local_candidates().len();
                        self.candidate_types = coord.candidate_type_labels();
                        if coord.is_nomination_ready() {
                            handoff_ready = true;
                        } else if let InternetConnectionState::Failed(reason) = st {
                            ice_failure = Some(match coord.failure_kind() {
                                Some(InternetFailureKind::DirectConnectionUnavailable) => {
                                    ManualSignalingError::DirectP2pUnavailable
                                }
                                _ => ManualSignalingError::IceConnectivityFailed(reason),
                            });
                        }
                    }
                }
                if let Some(err) = ice_failure {
                    self.fail_and_cleanup(err);
                    return &self.state;
                }
                if handoff_ready {
                    let coord = self
                        .ice_coordinator
                        .take()
                        .expect("ICE coordinator present");
                    self.nominated_pair = coord.nominated_pair();
                    self.selected_path = Some(coord.selected_path());
                    self.pair_check_status_label =
                        format!("Nominated ({})", coord.selected_path().label());
                    self.noise_auth_status_label = "Authenticating".to_string();
                    match coord.into_secure_transport(self.auth_timeout) {
                        Ok(mut sec) => {
                            sec.reset_handshake_clock_at(now);
                            self.secure_transport = Some(sec);
                            self.state = ManualSignalingState::Authenticating;
                        }
                        Err(e) => {
                            self.fail_and_cleanup(ManualSignalingError::IceConnectivityFailed(
                                e.to_string(),
                            ));
                        }
                    }
                }
            }
            ManualSignalingState::Authenticating => {
                let mut auth_ok = false;
                let mut auth_err: Option<String> = None;
                if let Some(ref mut sec) = self.secure_transport {
                    match sec.poll_at(now).clone() {
                        InternetConnectionState::Connected => auth_ok = true,
                        InternetConnectionState::Failed(reason)
                        | InternetConnectionState::Disconnected(reason) => auth_err = Some(reason),
                        _ => {}
                    }
                }
                if let Some(reason) = auth_err {
                    self.noise_auth_status_label = "Failed".to_string();
                    self.fail_and_cleanup(ManualSignalingError::PeerAuthenticationFailed(reason));
                } else if auth_ok {
                    self.noise_auth_status_label = "Authenticated".to_string();
                    self.connection_establishment_ms = self
                        .connect_started_at
                        .map(|t| now.saturating_duration_since(t).as_millis() as u64);
                    self.state = ManualSignalingState::Connected;
                }
            }
            ManualSignalingState::Idle
            | ManualSignalingState::ProcessingInvite
            | ManualSignalingState::Connected
            | ManualSignalingState::Expired
            | ManualSignalingState::Cancelled
            | ManualSignalingState::Failed(_) => {}
        }
        &self.state
    }

    pub fn cancel(&mut self) {
        if let Some(mut coord) = self.ice_coordinator.take() {
            coord.cancel();
        }
        if let Some(mut sec) = self.secure_transport.take() {
            sec.cancel();
        }
        self.local_invite_code = None;
        self.local_reply_code = None;
        self.remote_invite = None;
        if !self.state.is_terminal() {
            self.state = ManualSignalingState::Cancelled;
            self.last_error = Some(ManualSignalingError::Cancelled);
        }
    }

    /// Consume the authenticated `SecurePeerTransport` (exact ICE-nominated UDP socket + Noise_XX)
    /// for handoff into `LanLobbyRuntime`.
    pub fn take_connected_transport(
        &mut self,
    ) -> Result<(SecurePeerTransport, ConnectedInternetPeerInfo), ManualSignalingError> {
        if !matches!(self.state, ManualSignalingState::Connected) {
            return Err(ManualSignalingError::IceConnectivityFailed(format!(
                "cannot hand off transport from state {}",
                self.state.label()
            )));
        }
        let sec = self.secure_transport.take().ok_or_else(|| {
            ManualSignalingError::IceConnectivityFailed(
                "authenticated transport already taken".to_string(),
            )
        })?;
        let peer_addr = sec.peer_addr().ok_or_else(|| {
            ManualSignalingError::IceConnectivityFailed("missing peer endpoint".to_string())
        })?;
        let selected_path = sec.selected_path();
        let is_loopback = sec.local_addr().ip().is_loopback() || peer_addr.ip().is_loopback();
        let peer_fp = self
            .remote_peer_fingerprint
            .clone()
            .or_else(|| {
                sec.authenticated_remote_identity()
                    .map(|id| id.short_fingerprint())
            })
            .unwrap_or_else(|| "verified".to_string());
        let info = ConnectedInternetPeerInfo {
            role: self.role,
            room_name: self.room_name.clone(),
            connection_id: self.connection_id,
            connection_generation: self.connection_generation,
            offer_id: self.offer_id,
            peer_addr,
            nominated_pair: self.nominated_pair,
            selected_path,
            peer_fingerprint: peer_fp,
            stun_rtt_ms: self.stun_rtt_ms,
            gathering_duration_ms: self.gathering_duration_ms,
            connection_establishment_ms: self.connection_establishment_ms,
            candidate_count: self.candidate_count,
            candidate_types: self.candidate_types.clone(),
            stun_status: self.stun_status.clone(),
            is_loopback_session: is_loopback,
        };
        Ok((sec, info))
    }

    pub fn state(&self) -> &ManualSignalingState {
        &self.state
    }

    pub fn role(&self) -> InternetRole {
        self.role
    }

    pub fn offer_id(&self) -> u64 {
        self.offer_id
    }

    pub fn connection_id(&self) -> u64 {
        self.connection_id
    }

    pub fn connection_generation(&self) -> u32 {
        self.connection_generation
    }

    pub fn next_generation(&self) -> u32 {
        self.connection_generation.saturating_add(1)
    }

    pub fn room_name(&self) -> &str {
        &self.room_name
    }

    pub fn invite_code(&self) -> Option<&str> {
        self.local_invite_code.as_deref()
    }

    pub fn reply_code(&self) -> Option<&str> {
        self.local_reply_code.as_deref()
    }

    pub fn expires_unix_s(&self) -> Option<u64> {
        self.expires_unix_s
    }

    pub fn remaining_ttl_secs(&self, now_unix_s: u64) -> Option<u64> {
        self.expires_unix_s
            .map(|exp| exp.saturating_sub(now_unix_s))
    }

    pub fn remote_peer_fingerprint(&self) -> Option<&str> {
        self.remote_peer_fingerprint.as_deref()
    }

    pub fn local_peer_fingerprint(&self) -> Option<String> {
        self.ice_coordinator
            .as_ref()
            .map(|c| c.local_public_identity().short_fingerprint())
            .or_else(|| {
                self.secure_transport
                    .as_ref()
                    .map(|s| s.local_public_identity().short_fingerprint())
            })
    }

    pub fn local_socket_addrs(&self) -> Vec<SocketAddr> {
        if let Some(ref c) = self.ice_coordinator {
            c.local_socket_addrs()
        } else if let Some(ref s) = self.secure_transport {
            vec![s.local_addr()]
        } else {
            Vec::new()
        }
    }

    pub fn local_ufrag_snapshot(&self) -> Option<String> {
        self.ice_coordinator
            .as_ref()
            .map(|c| c.local_ufrag().to_string())
    }

    pub fn local_public_key_hex(&self) -> Option<String> {
        self.ice_coordinator
            .as_ref()
            .map(|c| c.local_public_identity().to_hex())
            .or_else(|| {
                self.secure_transport
                    .as_ref()
                    .map(|s| s.local_public_identity().to_hex())
            })
    }

    pub fn candidate_count(&self) -> usize {
        self.candidate_count
    }

    pub fn stun_rtt_ms(&self) -> Option<u64> {
        self.stun_rtt_ms
    }

    pub fn gathering_duration_ms(&self) -> Option<u64> {
        self.gathering_duration_ms
    }

    pub fn last_error(&self) -> Option<&ManualSignalingError> {
        self.last_error.as_ref()
    }

    pub fn timing_breakdown(&self, now: Instant, now_unix_s: u64) -> SignalingTimingBreakdown {
        let nat_mapping_status = self
            .ice_coordinator
            .as_ref()
            .map(|c| c.nat_mapping_status().label().to_string())
            .unwrap_or_else(|| "Inactive".to_string());
        let nat_keepalive_age_secs = self
            .ice_coordinator
            .as_ref()
            .and_then(|c| c.nat_keepalive_age_secs(now));
        SignalingTimingBreakdown {
            code_ttl_secs: self.invite_ttl_secs,
            code_remaining_secs: self.remaining_ttl_secs(now_unix_s),
            exchange_wait_window_secs: self.guest_exchange_wait_timeout.as_secs(),
            nat_mapping_status,
            nat_keepalive_age_secs,
            ice_active_timeout_ms: self.ice_active_timeout.as_millis() as u64,
        }
    }

    /// Produce sanitized, secret-free diagnostics snapshot for Section 15 JSON/TXT reports.
    pub fn diagnostics_snapshot(&self, now_unix_s: u64) -> InternetIceDiagnostics {
        let exp_status = match (self.expires_unix_s, &self.state) {
            (_, ManualSignalingState::Expired) => "Expired".to_string(),
            (Some(exp), _) if now_unix_s > exp => "Expired".to_string(),
            (Some(exp), _) => format!("Active ({}s left)", exp.saturating_sub(now_unix_s)),
            (None, _) => "NoExpiry".to_string(),
        };
        let is_loopback = self
            .local_socket_addrs()
            .iter()
            .any(|a| a.ip().is_loopback())
            && self
                .nominated_pair
                .map(|(_, r)| r.ip().is_loopback())
                .unwrap_or(true);
        let failure_cat = self
            .last_error
            .as_ref()
            .map(ConnectionFailureCategory::from_signaling_error)
            .unwrap_or(ConnectionFailureCategory::None);
        let iface_type = self
            .local_socket_addrs()
            .first()
            .map(|addr| {
                if addr.ip().is_loopback() {
                    "Loopback".to_string()
                } else {
                    format!("IPv4 ({})", addr.ip())
                }
            })
            .unwrap_or_else(|| "Unbound".to_string());
        InternetIceDiagnostics {
            signaling_state: self.state.label().to_string(),
            connection_generation: self.connection_generation,
            invite_expiration_status: exp_status,
            gathering_duration_ms: self.gathering_duration_ms,
            candidate_count: self.candidate_count,
            network_scope: if is_loopback {
                "Localhost / Loopback Test".to_string()
            } else {
                "Non-loopback Peer (LAN/Internet)".to_string()
            },
            gathering_state: self.gathering_state_label.clone(),
            stun_status: self.stun_status.clone(),
            candidate_types: self.candidate_types.clone(),
            pair_check_status: self.pair_check_status_label.clone(),
            ice_role: match self.role {
                InternetRole::Host => "Controlling (Host)".to_string(),
                InternetRole::Guest => "Controlled (Guest)".to_string(),
            },
            selected_transport_path: self
                .selected_path
                .map(|p| format!("{p:?}"))
                .unwrap_or_else(|| "Pending".to_string()),
            connection_establishment_ms: self.connection_establishment_ms,
            direct_connection_available: !matches!(
                self.last_error,
                Some(ManualSignalingError::DirectP2pUnavailable)
            ),
            noise_auth_status: self.noise_auth_status_label.clone(),
            stun_rtt_ms: self.stun_rtt_ms,
            packet_loss_pct_x100: None,
            prediction_stalls: 0,
            attempted_paths: vec![self
                .selected_path
                .map(|p| p.label().to_string())
                .unwrap_or_else(|| "DirectIce".to_string())],
            interface_type: iface_type,
            fallback_availability: RELAY_FALLBACK_STATUS_MSG.to_string(),
            failure_category: failure_cat.label().to_string(),
            connection_duration_ms: self.connection_establishment_ms,
            interruption_count: 0,
            recovery_duration_ms: None,
        }
    }

    fn is_expired_at(&self, now_unix_s: u64) -> bool {
        self.expires_unix_s.is_some_and(|exp| now_unix_s > exp)
    }

    fn expire_cleanup(&mut self) {
        if let Some(mut coord) = self.ice_coordinator.take() {
            coord.cancel();
        }
        if let Some(mut sec) = self.secure_transport.take() {
            sec.cancel();
        }
        self.local_invite_code = None;
        self.local_reply_code = None;
        self.remote_invite = None;
        self.state = ManualSignalingState::Expired;
        self.last_error = Some(ManualSignalingError::InviteExpired);
    }

    fn fail_and_cleanup(&mut self, err: ManualSignalingError) {
        if let Some(mut coord) = self.ice_coordinator.take() {
            coord.cancel();
        }
        if let Some(mut sec) = self.secure_transport.take() {
            sec.cancel();
        }
        self.last_error = Some(err.clone());
        self.state = ManualSignalingState::Failed(err);
    }

    fn finalize_host_invite(&mut self, now: Instant, now_unix_s: u64) {
        let Some(ref coord) = self.ice_coordinator else {
            return;
        };
        if let Some(t) = self.gathering_started_at {
            self.gathering_duration_ms = Some(now.saturating_duration_since(t).as_millis() as u64);
        }
        self.gathering_state_label = if coord.stun_state() == &StunGatherState::Idle {
            "HostOnly".to_string()
        } else {
            coord.stun_state().label().to_string()
        };
        self.stun_status = coord.stun_status_label();
        self.stun_rtt_ms = coord.stun_rtt_ms();
        self.candidate_count = coord.local_candidates().len();
        self.candidate_types = coord.candidate_type_labels();

        let rem_ttl = self
            .expires_unix_s
            .map(|e| e.saturating_sub(now_unix_s))
            .unwrap_or(self.invite_ttl_secs)
            .clamp(1, MAX_DESCRIPTOR_TTL_SECS);
        let mut desc = match coord.export_local_descriptor(Some(rem_ttl)) {
            Ok(d) => d,
            Err(e) => {
                self.fail_and_cleanup(ManualSignalingError::CandidateGatheringFailed(e));
                return;
            }
        };
        desc.expires_unix_s = Some(now_unix_s.saturating_add(rem_ttl));
        let env = ConnectionCodeEnvelope {
            format_version: MANUAL_SIGNALING_FORMAT_VERSION,
            kind: SignalingMessageKind::Offer,
            offer_id: self.offer_id,
            room_name: Some(self.room_name.clone()),
            descriptor: desc,
        };
        match encode_connection_code(INVITE_CODE_PREFIX, &env) {
            Ok(code) => {
                self.local_invite_code = Some(code);
                self.state = ManualSignalingState::InviteReady;
            }
            Err(e) => {
                self.fail_and_cleanup(ManualSignalingError::CandidateGatheringFailed(e));
            }
        }
    }

    fn finalize_guest_reply(&mut self, now: Instant, now_unix_s: u64) {
        let Some(offer) = self.remote_invite.take() else {
            return;
        };
        let Some(ref mut coord) = self.ice_coordinator else {
            return;
        };
        if let Some(t) = self.gathering_started_at {
            self.gathering_duration_ms = Some(now.saturating_duration_since(t).as_millis() as u64);
        }
        self.gathering_state_label = if coord.stun_state() == &StunGatherState::Idle {
            "HostOnly".to_string()
        } else {
            coord.stun_state().label().to_string()
        };
        self.stun_status = coord.stun_status_label();
        self.stun_rtt_ms = coord.stun_rtt_ms();
        self.candidate_count = coord.local_candidates().len();
        self.candidate_types = coord.candidate_type_labels();
        self.state = ManualSignalingState::ProcessingInvite;

        let rem_ttl = offer
            .validated
            .expires_unix_s
            .map(|e| e.saturating_sub(now_unix_s))
            .unwrap_or(DEFAULT_INVITE_TTL_SECS)
            .clamp(1, MAX_DESCRIPTOR_TTL_SECS);
        let mut desc = match coord.export_local_descriptor(Some(rem_ttl)) {
            Ok(d) => d,
            Err(e) => {
                self.fail_and_cleanup(ManualSignalingError::CandidateGatheringFailed(e));
                return;
            }
        };
        desc.expires_unix_s = Some(now_unix_s.saturating_add(rem_ttl));
        let env = ConnectionCodeEnvelope {
            format_version: MANUAL_SIGNALING_FORMAT_VERSION,
            kind: SignalingMessageKind::Answer,
            offer_id: self.offer_id,
            room_name: Some(self.room_name.clone()),
            descriptor: desc,
        };
        let code = match encode_connection_code(REPLY_CODE_PREFIX, &env) {
            Ok(c) => c,
            Err(e) => {
                self.fail_and_cleanup(ManualSignalingError::CandidateGatheringFailed(e));
                return;
            }
        };

        // Import Host candidates onto the SAME socket without changing credentials/socket!
        // Bound pre-traffic manual exchange wait by remaining Invite TTL and configured cap;
        // once peer ICE traffic arrives, tighten strictly to `ice_active_timeout` (12s default).
        let effective_exchange_wait = self
            .guest_exchange_wait_timeout
            .min(Duration::from_secs(rem_ttl));
        coord.set_ice_timeout(effective_exchange_wait);
        if let Err(e) = coord.import_remote_descriptor_at(
            &offer.envelope.descriptor,
            Some(InternetRole::Host),
            now_unix_s,
            now,
        ) {
            self.fail_and_cleanup(ManualSignalingError::IceConnectivityFailed(e));
            return;
        }
        self.guest_checks_started = true;
        self.connect_started_at = None;
        self.local_reply_code = Some(code);
        self.pair_check_status_label = "WaitingForHostChecks".to_string();
        self.state = ManualSignalingState::ReplyReady;
    }
}

fn map_ice_init_err(e: LanTransportError, stun_enabled: bool) -> ManualSignalingError {
    match e {
        LanTransportError::Timeout(msg) => {
            if stun_enabled {
                ManualSignalingError::StunServerUnavailable(msg)
            } else {
                ManualSignalingError::CandidateGatheringFailed(msg)
            }
        }
        LanTransportError::Rejected(msg) | LanTransportError::InvalidAddress(msg) => {
            if stun_enabled {
                ManualSignalingError::StunServerUnavailable(msg)
            } else {
                ManualSignalingError::CandidateGatheringFailed(msg)
            }
        }
        other => ManualSignalingError::CandidateGatheringFailed(other.to_string()),
    }
}

fn sanitize_room_name(raw: &str) -> String {
    let trimmed: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_ROOM_NAME_LEN)
        .collect();
    if trimmed.is_empty() {
        "Internet P2P Room".to_string()
    } else {
        trimmed
    }
}

fn fnv1a_str_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn encode_connection_code(
    prefix: &str,
    env: &ConnectionCodeEnvelope,
) -> Result<String, String> {
    let json = serde_json::to_vec(env).map_err(|e| format!("signaling JSON encode: {e}"))?;
    if json.len() > MAX_DECODED_PAYLOAD_BYTES {
        return Err(format!(
            "signaling payload {} bytes exceeds cap {}",
            json.len(),
            MAX_DECODED_PAYLOAD_BYTES
        ));
    }
    let encoded = format!("{prefix}{}", base64url_encode(&json));
    if encoded.len() > MAX_SIGNALING_CODE_CHARS {
        return Err(format!(
            "connection code {} chars exceeds cap {}",
            encoded.len(),
            MAX_SIGNALING_CODE_CHARS
        ));
    }
    Ok(encoded)
}

pub fn decode_invite_code(raw: &str, now_unix_s: u64) -> Result<InviteOffer, ManualSignalingError> {
    let (env, validated, trimmed) = decode_code_common(
        raw,
        INVITE_CODE_PREFIX,
        SignalingMessageKind::Offer,
        InternetRole::Host,
        None,
        now_unix_s,
    )
    .map_err(|e| map_decode_err(e, true))?;
    Ok(InviteOffer {
        raw_code: trimmed,
        envelope: env,
        validated,
    })
}

pub fn decode_reply_code(
    raw: &str,
    expected_generation: Option<u32>,
    now_unix_s: u64,
) -> Result<InviteAnswer, ManualSignalingError> {
    let (env, validated, trimmed) = decode_code_common(
        raw,
        REPLY_CODE_PREFIX,
        SignalingMessageKind::Answer,
        InternetRole::Guest,
        expected_generation,
        now_unix_s,
    )
    .map_err(|e| map_decode_err(e, false))?;
    Ok(InviteAnswer {
        raw_code: trimmed,
        envelope: env,
        validated,
    })
}

#[derive(Debug)]
enum RawDecodeFailure {
    Format(String),
    Expired,
    Incompatible(String),
    StaleGen(String),
}

fn map_decode_err(err: RawDecodeFailure, is_invite: bool) -> ManualSignalingError {
    match err {
        RawDecodeFailure::Expired => ManualSignalingError::InviteExpired,
        RawDecodeFailure::Incompatible(msg) => ManualSignalingError::IncompatibleVersion(msg),
        RawDecodeFailure::StaleGen(msg) => ManualSignalingError::ReplyMismatchedOffer(msg),
        RawDecodeFailure::Format(msg) => {
            if is_invite {
                ManualSignalingError::InvalidInviteCode(msg)
            } else {
                ManualSignalingError::InvalidReplyCode(msg)
            }
        }
    }
}

/// Normalize outer whitespace and line wraps (`\r`, `\n`) from chat/terminal multiline copy/paste
/// WITHOUT altering or auto-fixing any characters inside the encoded payload itself.
pub fn normalize_connection_code_paste(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|&c| c != '\r' && c != '\n')
        .collect()
}

fn decode_code_common(
    raw: &str,
    expected_prefix: &str,
    expected_kind: SignalingMessageKind,
    expected_role: InternetRole,
    expected_generation: Option<u32>,
    now_unix_s: u64,
) -> Result<(ConnectionCodeEnvelope, ValidatedPeerDescriptor, String), RawDecodeFailure> {
    let normalized = normalize_connection_code_paste(raw);
    let trimmed = normalized.as_str();
    if trimmed.is_empty() {
        return Err(RawDecodeFailure::Format("connection code is empty".into()));
    }
    if trimmed.len() > MAX_SIGNALING_CODE_CHARS {
        return Err(RawDecodeFailure::Format(format!(
            "code length {} exceeds max {MAX_SIGNALING_CODE_CHARS}",
            trimmed.len()
        )));
    }
    let Some(b64) = trimmed.strip_prefix(expected_prefix) else {
        return Err(RawDecodeFailure::Format(format!(
            "expected prefix '{expected_prefix}'"
        )));
    };
    let payload =
        base64url_decode(b64, MAX_DECODED_PAYLOAD_BYTES).map_err(RawDecodeFailure::Format)?;
    let env: ConnectionCodeEnvelope = serde_json::from_slice(&payload)
        .map_err(|e| RawDecodeFailure::Format(format!("malformed payload JSON: {e}")))?;

    if env.format_version != MANUAL_SIGNALING_FORMAT_VERSION {
        return Err(RawDecodeFailure::Incompatible(format!(
            "signaling format v{} (expected v{})",
            env.format_version, MANUAL_SIGNALING_FORMAT_VERSION
        )));
    }
    if env.kind != expected_kind {
        return Err(RawDecodeFailure::Format(
            "unexpected signaling message kind".into(),
        ));
    }
    if env.offer_id == 0 {
        return Err(RawDecodeFailure::Format("offer_id cannot be 0".into()));
    }
    if env.descriptor.protocol_version != ICE_CONN_PROTOCOL_VERSION {
        return Err(RawDecodeFailure::Incompatible(format!(
            "protocol_version {} (expected {})",
            env.descriptor.protocol_version, ICE_CONN_PROTOCOL_VERSION
        )));
    }
    if env.descriptor.ice_candidates.len() > MAX_DESCRIPTOR_CANDIDATES
        || env.descriptor.sdp_candidates.len() > MAX_DESCRIPTOR_CANDIDATES
    {
        return Err(RawDecodeFailure::Format(format!(
            "candidate count exceeds {MAX_DESCRIPTOR_CANDIDATES}"
        )));
    }

    match env.descriptor.validate_for_ice_connect(
        Some(expected_role),
        expected_generation,
        now_unix_s,
    ) {
        Ok(val) => Ok((env, val, trimmed.to_string())),
        Err(msg) => {
            if msg.contains("expired") {
                Err(RawDecodeFailure::Expired)
            } else if msg.contains("incompatible") || msg.contains("unsupported") {
                Err(RawDecodeFailure::Incompatible(msg))
            } else if msg.contains("generation") {
                Err(RawDecodeFailure::StaleGen(msg))
            } else {
                Err(RawDecodeFailure::Format(msg))
            }
        }
    }
}

/// Strict pure-Rust RFC 4648 URL-safe Base64 encoder (unpadded).
pub fn base64url_encode(input: &[u8]) -> String {
    const ALPHA: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0;
    while i + 3 <= input.len() {
        let b0 = input[i] as u32;
        let b1 = input[i + 1] as u32;
        let b2 = input[i + 2] as u32;
        let v = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHA[((v >> 18) & 0x3f) as usize] as char);
        out.push(ALPHA[((v >> 12) & 0x3f) as usize] as char);
        out.push(ALPHA[((v >> 6) & 0x3f) as usize] as char);
        out.push(ALPHA[(v & 0x3f) as usize] as char);
        i += 3;
    }
    let rem = input.len() - i;
    if rem == 1 {
        let v = (input[i] as u32) << 4;
        out.push(ALPHA[((v >> 6) & 0x3f) as usize] as char);
        out.push(ALPHA[(v & 0x3f) as usize] as char);
    } else if rem == 2 {
        let v = ((input[i] as u32) << 10) | ((input[i + 1] as u32) << 2);
        out.push(ALPHA[((v >> 12) & 0x3f) as usize] as char);
        out.push(ALPHA[((v >> 6) & 0x3f) as usize] as char);
        out.push(ALPHA[(v & 0x3f) as usize] as char);
    }
    out
}

/// Strict pure-Rust RFC 4648 URL-safe Base64 decoder enforcing size cap BEFORE decoding.
pub fn base64url_decode(input: &str, max_decoded_bytes: usize) -> Result<Vec<u8>, String> {
    let bytes = input.as_bytes();
    if bytes.is_empty() || bytes.len() % 4 == 1 {
        return Err("invalid base64url length".to_string());
    }
    let exact_len = (bytes.len() / 4) * 3
        + match bytes.len() % 4 {
            0 => 0,
            2 => 1,
            3 => 2,
            _ => unreachable!(),
        };
    if exact_len > max_decoded_bytes {
        return Err(format!(
            "decoded size {exact_len} bytes exceeds cap {max_decoded_bytes}"
        ));
    }
    let decode_val = |c: u8| -> Result<u8, String> {
        match c {
            b'A'..=b'Z' => Ok(c - b'A'),
            b'a'..=b'z' => Ok(c - b'a' + 26),
            b'0'..=b'9' => Ok(c - b'0' + 52),
            b'-' => Ok(62),
            b'_' => Ok(63),
            _ => Err(format!("invalid character 0x{c:02x} in base64url code")),
        }
    };
    let mut out = Vec::with_capacity(exact_len);
    let mut i = 0;
    while i + 4 <= bytes.len() {
        let v = ((decode_val(bytes[i])? as u32) << 18)
            | ((decode_val(bytes[i + 1])? as u32) << 12)
            | ((decode_val(bytes[i + 2])? as u32) << 6)
            | (decode_val(bytes[i + 3])? as u32);
        out.push((v >> 16) as u8);
        out.push((v >> 8) as u8);
        out.push(v as u8);
        i += 4;
    }
    match bytes.len() - i {
        0 => {}
        2 => {
            let a = decode_val(bytes[i])? as u32;
            let b = decode_val(bytes[i + 1])? as u32;
            if (b & 0x0f) != 0 {
                return Err("non-canonical trailing base64url bits".to_string());
            }
            out.push(((a << 2) | (b >> 4)) as u8);
        }
        3 => {
            let a = decode_val(bytes[i])? as u32;
            let b = decode_val(bytes[i + 1])? as u32;
            let c = decode_val(bytes[i + 2])? as u32;
            if (c & 0x03) != 0 {
                return Err("non-canonical trailing base64url bits".to_string());
            }
            out.push(((a << 2) | (b >> 4)) as u8);
            out.push((((b & 0x0f) << 4) | (c >> 2)) as u8);
        }
        _ => unreachable!(),
    }
    Ok(out)
}
