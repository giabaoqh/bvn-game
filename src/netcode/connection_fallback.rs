//! Phase 5C-4 Free Connection Fallback, Virtual LAN Compatibility, Optional Relay Prep,
//! and Connection Recovery Tracking.
//!
//! Strict zero-server-cost design:
//! - Prioritizes Direct P2P (STUN/ICE) first.
//! - Supports user-configured Virtual LAN adapters (WireGuard/Tailscale/ZeroTier/etc.) via
//!   existing `enumerate_local_ipv4_interfaces()` without auto-installing VPNs, invoking `sudo`,
//!   modifying OS routing/firewall, or downgrading away from `Noise_XX` + `BVNS` AEAD.
//! - Keeps optional TURN relay explicitly disabled & unconfigured (`RELAY_FALLBACK_STATUS_MSG`)
//!   until a verified relay exists, rejecting unauthenticated/hardcoded credentials.
//! - Never auto-switches to external fallback without explicit user choice.

use crate::netcode::ice_session::InternetFailureKind;
use crate::netcode::manual_signaling::{
    ManualGuestConfig, ManualHostConfig, ManualSignalingError, DEFAULT_ICE_ACTIVE_TIMEOUT_MS,
    DEFAULT_INVITE_TTL_SECS, DEFAULT_NOISE_AUTH_TIMEOUT_MS,
};
use crate::netcode::net_diag::{
    enumerate_local_ipv4_interfaces, InterfaceKind, LanInterfaceCandidate,
};
use crate::netcode::transport_abstraction::StunServerConfig;
use crate::netcode::udp_transport::LanTransportError;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

pub const RELAY_FALLBACK_STATUS_MSG: &str = "Relay fallback: not configured";
pub const DIRECT_P2P_UNAVAILABLE_BANNER: &str = "Direct P2P connection unavailable.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ConnectionPathKind {
    DirectIce,
    DirectLocalNetwork,
    VirtualLan,
    RelayOptional,
    Unavailable,
}

impl ConnectionPathKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::DirectIce => "Direct ICE",
            Self::DirectLocalNetwork => "Direct Local Network",
            Self::VirtualLan => "Secure Virtual LAN",
            Self::RelayOptional => "Relay (Not Configured)",
            Self::Unavailable => "Unavailable",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectionFallbackState {
    CheckingDirect,
    DirectFailed,
    FallbackAvailable,
    AwaitingUserChoice,
    CheckingFallback,
    Authenticating,
    Connected,
    Failed(String),
    Cancelled,
}

impl ConnectionFallbackState {
    pub fn label(&self) -> &'static str {
        match self {
            Self::CheckingDirect => "CheckingDirect",
            Self::DirectFailed => "DirectFailed",
            Self::FallbackAvailable => "FallbackAvailable",
            Self::AwaitingUserChoice => "AwaitingUserChoice",
            Self::CheckingFallback => "CheckingFallback",
            Self::Authenticating => "Authenticating",
            Self::Connected => "Connected",
            Self::Failed(_) => "Failed",
            Self::Cancelled => "Cancelled",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectionFailureCategory {
    #[default]
    None,
    TemporaryInterruption,
    PermanentDisconnect,
    ExpiredInvitation,
    AuthenticationFailure,
    IcePathUnavailable,
    PeerApplicationExit,
}

impl ConnectionFailureCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::TemporaryInterruption => "TemporaryInterruption",
            Self::PermanentDisconnect => "PermanentDisconnect",
            Self::ExpiredInvitation => "ExpiredInvitation",
            Self::AuthenticationFailure => "AuthenticationFailure",
            Self::IcePathUnavailable => "IcePathUnavailable",
            Self::PeerApplicationExit => "PeerApplicationExit",
        }
    }

    pub fn from_signaling_error(err: &ManualSignalingError) -> Self {
        match err {
            ManualSignalingError::InviteExpired | ManualSignalingError::NatMappingExpired(_) => {
                Self::ExpiredInvitation
            }
            ManualSignalingError::PeerAuthenticationFailed(_) => Self::AuthenticationFailure,
            ManualSignalingError::DirectP2pUnavailable
            | ManualSignalingError::IceConnectivityFailed(_)
            | ManualSignalingError::StunServerUnavailable(_)
            | ManualSignalingError::CandidateGatheringFailed(_) => Self::IcePathUnavailable,
            ManualSignalingError::Cancelled => Self::PeerApplicationExit,
            ManualSignalingError::InvalidInviteCode(_)
            | ManualSignalingError::InvalidReplyCode(_)
            | ManualSignalingError::IncompatibleVersion(_)
            | ManualSignalingError::ReplyMismatchedOffer(_)
            | ManualSignalingError::AlreadyConsumed(_) => Self::AuthenticationFailure,
        }
    }

    pub fn from_ice_failure(kind: Option<InternetFailureKind>) -> Self {
        match kind {
            Some(InternetFailureKind::AuthenticationFailed) => Self::AuthenticationFailure,
            Some(InternetFailureKind::DirectConnectionUnavailable)
            | Some(InternetFailureKind::ConnectivityChecksFailed)
            | Some(InternetFailureKind::StunServerUnreachable)
            | Some(InternetFailureKind::CandidateGatheringFailed)
            | Some(InternetFailureKind::InvalidDescriptor)
            | None => Self::IcePathUnavailable,
        }
    }
}

/// Detected OS Virtual LAN / WireGuard / Tailscale / ZeroTier adapter (never auto-installed or probed).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirtualAdapterInfo {
    pub name: String,
    pub ip: Ipv4Addr,
    pub kind: InterfaceKind,
    pub provider_hint: String,
}

impl VirtualAdapterInfo {
    pub fn from_candidate(c: &LanInterfaceCandidate) -> Option<Self> {
        if c.kind != InterfaceKind::VirtualOrVpn {
            return None;
        }
        let lower = c.name.to_ascii_lowercase();
        let hint = if lower.contains("tailscale") {
            "Tailscale (WireGuard)"
        } else if lower.contains("zt") || lower.contains("zerotier") {
            "ZeroTier"
        } else if lower.contains("wg") || lower.contains("wireguard") {
            "WireGuard"
        } else if lower.contains("hamachi") {
            "Hamachi"
        } else {
            "Virtual/Tunnel Adapter"
        };
        Some(Self {
            name: c.name.clone(),
            ip: c.ip,
            kind: c.kind,
            provider_hint: hint.to_string(),
        })
    }
}

/// Enumerate user-configured Virtual LAN adapters (passive local inspection only).
pub fn detect_virtual_lan_adapters_from(list: &[LanInterfaceCandidate]) -> Vec<VirtualAdapterInfo> {
    list.iter()
        .filter_map(VirtualAdapterInfo::from_candidate)
        .collect()
}

pub fn detect_virtual_lan_adapters() -> Vec<VirtualAdapterInfo> {
    let all = enumerate_local_ipv4_interfaces();
    detect_virtual_lan_adapters_from(&all)
}

/// Return non-loopback IPv4 interfaces suitable for binding `DirectLocalNetwork` or `VirtualLan`.
pub fn selectable_non_loopback_interfaces() -> Vec<LanInterfaceCandidate> {
    enumerate_local_ipv4_interfaces()
        .into_iter()
        .filter(|i| i.kind != InterfaceKind::Loopback && !i.ip.is_loopback())
        .collect()
}

pub fn no_virtual_adapter_guidance() -> &'static str {
    "No user-configured Virtual LAN adapter detected. BVN Native Online does not auto-install VPNs or run privileged scripts. Configure your own private WireGuard/Virtual LAN externally if needed, or try another local network interface."
}

/// Validate a private or Virtual LAN IPv4 endpoint explicitly permitted by the user.
/// Rejects unspecified (`0.0.0.0`), port `0`, multicast, broadcast, and unconsented loopback.
pub fn validate_fallback_endpoint(
    addr: SocketAddr,
    allow_loopback: bool,
) -> Result<SocketAddr, LanTransportError> {
    let SocketAddr::V4(v4) = addr else {
        return Err(LanTransportError::Ipv6NotSupported(addr));
    };
    let ip = *v4.ip();
    if ip.is_unspecified() {
        return Err(LanTransportError::InvalidAddress(format!(
            "fallback endpoint cannot use unspecified address {addr}"
        )));
    }
    if v4.port() == 0 {
        return Err(LanTransportError::InvalidAddress(format!(
            "fallback endpoint port cannot be 0 ({addr})"
        )));
    }
    if ip.is_multicast() || ip.is_broadcast() {
        return Err(LanTransportError::InvalidAddress(format!(
            "fallback endpoint cannot be multicast/broadcast ({addr})"
        )));
    }
    if ip.is_loopback() && !allow_loopback {
        return Err(LanTransportError::Rejected(format!(
            "loopback fallback endpoint {addr} requires explicit loopback allowance"
        )));
    }
    Ok(addr)
}

/// Check whether an IPv4 address belongs to common Virtual LAN / CGNAT (100.64.0.0/10) or RFC 1918 private space.
pub fn is_private_or_cgnat_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_private() || (o[0] == 100 && (o[1] & 0b1100_0000) == 64)
}

// ---------- Section 8: Optional Relay Preparation (Explicitly Unconfigured @ 0 Server Cost) ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RelayAuthRequirement {
    ForbiddenUnauthenticated,
    ExplicitShortTermOrLongTermCredentialsRequired,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayEndpoint {
    pub server_addr: SocketAddr,
    pub transport_protocol: String,
    pub requires_authentication: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayCandidate {
    pub relayed_addr: SocketAddr,
    pub server_endpoint: RelayEndpoint,
    pub lifetime_secs: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelayOverheadModel {
    pub bvns_packet_overhead_bytes: usize,
    pub turn_channel_data_header_bytes: usize,
    pub total_relayed_overhead_bytes: usize,
    pub estimated_60hz_kbps_per_peer: u32,
}

impl Default for RelayOverheadModel {
    fn default() -> Self {
        // BVNS = 46 bytes; RFC 8656 TURN ChannelData framing = +4 bytes (total 50 bytes before IP/UDP).
        // Typical 60 Hz GGRS input packets (~60-85 bytes plaintext -> ~110-135 bytes on wire) ~65 kbps/peer.
        Self {
            bvns_packet_overhead_bytes: crate::netcode::internet_transport::INTERNET_OVERHEAD_BYTES,
            turn_channel_data_header_bytes: 4,
            total_relayed_overhead_bytes:
                crate::netcode::internet_transport::INTERNET_OVERHEAD_BYTES + 4,
            estimated_60hz_kbps_per_peer: 70,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayTransportConfig {
    pub enabled: bool,
    pub server_url: Option<String>,
    pub username: Option<String>,
    #[serde(skip_serializing)]
    credential_token: Option<String>,
    pub max_allocation_lifetime_secs: u32,
}

impl Default for RelayTransportConfig {
    fn default() -> Self {
        Self::disabled()
    }
}

impl fmt::Debug for RelayTransportConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RelayTransportConfig")
            .field("enabled", &self.enabled)
            .field("server_url", &self.server_url)
            .field("username", &self.username)
            .field(
                "credential_token",
                &self.credential_token.as_ref().map(|_| "[REDACTED]"),
            )
            .field(
                "max_allocation_lifetime_secs",
                &self.max_allocation_lifetime_secs,
            )
            .finish()
    }
}

impl RelayTransportConfig {
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            server_url: None,
            username: None,
            credential_token: None,
            max_allocation_lifetime_secs: 600,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.enabled {
            return Err(RELAY_FALLBACK_STATUS_MSG.to_string());
        }
        let Some(ref url) = self.server_url else {
            return Err("Relay server URL not configured".to_string());
        };
        if url.trim().is_empty() {
            return Err("Relay server URL cannot be empty".to_string());
        }
        // Reject unauthenticated public relays and require explicit credentials.
        let has_user = self
            .username
            .as_deref()
            .is_some_and(|u| !u.trim().is_empty());
        let has_tok = self
            .credential_token
            .as_deref()
            .is_some_and(|t| !t.trim().is_empty());
        if !has_user || !has_tok {
            return Err(
                "Authenticated relay credentials required (unauthenticated public relays forbidden)"
                    .to_string(),
            );
        }
        // Phase 5C-4 ships zero TURN runtime / zero paid server relay.
        Err(RELAY_FALLBACK_STATUS_MSG.to_string())
    }

    pub fn status_label(&self) -> &'static str {
        RELAY_FALLBACK_STATUS_MSG
    }
}

/// Connection recovery and interruption telemetry tracker (never modifies `MatchSimState`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectionRecoveryTracker {
    pub connection_started_at: Option<Instant>,
    pub active_interruption_started: Option<Instant>,
    pub connection_duration_ms: Option<u64>,
    pub interruption_count: u32,
    pub total_recovery_duration_ms: u64,
    pub last_recovery_duration_ms: Option<u64>,
    pub prediction_stalls: u32,
    pub failure_category: ConnectionFailureCategory,
    pub last_disconnect_detail: Option<String>,
}

impl ConnectionRecoveryTracker {
    pub fn mark_connected(&mut self, now: Instant) {
        self.connection_started_at.get_or_insert(now);
        self.failure_category = ConnectionFailureCategory::None;
    }

    pub fn on_interrupted(&mut self, now: Instant) {
        if self.active_interruption_started.is_none() {
            self.active_interruption_started = Some(now);
            self.interruption_count = self.interruption_count.saturating_add(1);
            self.failure_category = ConnectionFailureCategory::TemporaryInterruption;
        }
    }

    pub fn on_resumed(&mut self, now: Instant) {
        if let Some(started) = self.active_interruption_started.take() {
            let ms = now.saturating_duration_since(started).as_millis() as u64;
            self.last_recovery_duration_ms = Some(ms);
            self.total_recovery_duration_ms = self.total_recovery_duration_ms.saturating_add(ms);
        }
        self.failure_category = ConnectionFailureCategory::None;
    }

    pub fn on_permanent_failure(
        &mut self,
        now: Instant,
        category: ConnectionFailureCategory,
        detail: String,
    ) {
        self.active_interruption_started = None;
        if let Some(started) = self.connection_started_at {
            self.connection_duration_ms =
                Some(now.saturating_duration_since(started).as_millis() as u64);
        }
        self.failure_category = category;
        self.last_disconnect_detail = Some(detail);
    }

    pub fn refresh_duration(&mut self, now: Instant) {
        if let Some(started) = self.connection_started_at {
            self.connection_duration_ms =
                Some(now.saturating_duration_since(started).as_millis() as u64);
        }
    }
}

/// Orchestrates Direct ICE -> User-Confirmed Fallback state transitions & Noise transport enforcement.
#[derive(Clone, Debug)]
pub struct ConnectionFallbackManager {
    pub state: ConnectionFallbackState,
    pub attempted_paths: Vec<ConnectionPathKind>,
    pub active_path: ConnectionPathKind,
    pub selected_adapter_name: Option<String>,
    pub selected_interface_type: Option<String>,
    pub selected_bind_ip: Option<Ipv4Addr>,
    pub detected_virtual_adapters: Vec<VirtualAdapterInfo>,
    pub alternate_adapters: Vec<LanInterfaceCandidate>,
    pub relay_config: RelayTransportConfig,
    pub user_confirmed_fallback: bool,
    pub recovery: ConnectionRecoveryTracker,
}

impl Default for ConnectionFallbackManager {
    fn default() -> Self {
        Self {
            state: ConnectionFallbackState::CheckingDirect,
            attempted_paths: vec![ConnectionPathKind::DirectIce],
            active_path: ConnectionPathKind::DirectIce,
            selected_adapter_name: None,
            selected_interface_type: None,
            selected_bind_ip: None,
            detected_virtual_adapters: Vec::new(),
            alternate_adapters: Vec::new(),
            relay_config: RelayTransportConfig::disabled(),
            user_confirmed_fallback: false,
            recovery: ConnectionRecoveryTracker::default(),
        }
    }
}

impl ConnectionFallbackManager {
    pub fn refresh_adapters(&mut self) {
        let all = enumerate_local_ipv4_interfaces();
        self.detected_virtual_adapters = detect_virtual_lan_adapters_from(&all);
        self.alternate_adapters = all
            .into_iter()
            .filter(|i| i.kind != InterfaceKind::Loopback && !i.ip.is_loopback())
            .collect();
    }

    pub fn record_direct_failure(
        &mut self,
        now: Instant,
        category: ConnectionFailureCategory,
        detail: String,
    ) {
        self.refresh_adapters();
        self.recovery.on_permanent_failure(now, category, detail);
        self.state =
            if self.detected_virtual_adapters.is_empty() && self.alternate_adapters.len() <= 1 {
                ConnectionFallbackState::DirectFailed
            } else {
                ConnectionFallbackState::AwaitingUserChoice
            };
    }

    pub fn fallback_availability_summary(&self) -> String {
        let mut parts = Vec::new();
        if !self.alternate_adapters.is_empty() {
            parts.push(format!(
                "{} local adapter(s)",
                self.alternate_adapters.len()
            ));
        }
        if !self.detected_virtual_adapters.is_empty() {
            parts.push(format!(
                "{} virtual LAN adapter(s)",
                self.detected_virtual_adapters.len()
            ));
        } else {
            parts.push("0 virtual LAN adapters".to_string());
        }
        parts.push(RELAY_FALLBACK_STATUS_MSG.to_string());
        parts.join(" | ")
    }

    /// Select a fallback path ONLY after explicit user confirmation (`user_confirmed == true`).
    /// Never enables unconfigured relay fallback and never authorizes unencrypted transport.
    pub fn choose_fallback_path(
        &mut self,
        path: ConnectionPathKind,
        adapter: Option<&LanInterfaceCandidate>,
        user_confirmed: bool,
    ) -> Result<(), String> {
        if !user_confirmed {
            return Err(
                "explicit user confirmation required before switching fallback path".into(),
            );
        }
        match path {
            ConnectionPathKind::DirectIce => {
                self.user_confirmed_fallback = false;
                self.active_path = ConnectionPathKind::DirectIce;
                self.selected_adapter_name = adapter.map(|a| a.name.clone());
                self.selected_interface_type = adapter.map(|a| a.kind.label().to_string());
                self.selected_bind_ip = adapter.map(|a| a.ip);
                self.push_attempted(path);
                self.state = ConnectionFallbackState::CheckingDirect;
                Ok(())
            }
            ConnectionPathKind::DirectLocalNetwork => {
                let Some(cand) = adapter else {
                    return Err("no local network interface selected".into());
                };
                if cand.kind == InterfaceKind::VirtualOrVpn {
                    return Err("selected interface is Virtual/VPN; use Virtual LAN mode".into());
                }
                self.user_confirmed_fallback = true;
                self.active_path = ConnectionPathKind::DirectLocalNetwork;
                self.selected_adapter_name = Some(cand.name.clone());
                self.selected_interface_type = Some(cand.kind.label().to_string());
                self.selected_bind_ip = Some(cand.ip);
                self.push_attempted(path);
                self.state = ConnectionFallbackState::CheckingFallback;
                Ok(())
            }
            ConnectionPathKind::VirtualLan => {
                let Some(cand) = adapter else {
                    return Err(no_virtual_adapter_guidance().into());
                };
                self.user_confirmed_fallback = true;
                self.active_path = ConnectionPathKind::VirtualLan;
                self.selected_adapter_name = Some(cand.name.clone());
                self.selected_interface_type = Some("Virtual LAN (Encrypted Noise_XX)".into());
                self.selected_bind_ip = Some(cand.ip);
                self.push_attempted(path);
                self.state = ConnectionFallbackState::CheckingFallback;
                Ok(())
            }
            ConnectionPathKind::RelayOptional => {
                // Always returns `RELAY_FALLBACK_STATUS_MSG` unless verified zero-cost relay exists.
                self.relay_config.validate()?;
                Err(RELAY_FALLBACK_STATUS_MSG.to_string())
            }
            ConnectionPathKind::Unavailable => Err("fallback path is unavailable".to_string()),
        }
    }

    pub fn cancel_fallback(&mut self) {
        self.user_confirmed_fallback = false;
        self.state = ConnectionFallbackState::Cancelled;
    }

    pub fn mark_authenticating(&mut self) {
        self.state = ConnectionFallbackState::Authenticating;
    }

    pub fn mark_connected(&mut self, now: Instant) {
        self.recovery.mark_connected(now);
        self.state = ConnectionFallbackState::Connected;
    }

    /// Build Host config scoped explicitly to chosen adapter/Virtual LAN while strictly enforcing
    /// Noise mutual auth (disables public STUN unless `DirectIce` with consent).
    pub fn build_host_config(
        &self,
        room_name: String,
        port: u16,
        stun_for_direct: StunServerConfig,
        generation: u32,
        allow_loopback: bool,
    ) -> Result<ManualHostConfig, String> {
        let bind_ip = self.selected_bind_ip.unwrap_or(Ipv4Addr::UNSPECIFIED);
        if bind_ip.is_loopback() && !allow_loopback {
            return Err("loopback bind disallowed for non-local fallback".to_string());
        }
        let bind_addr = SocketAddr::new(IpAddr::V4(bind_ip), port);
        let mut cfg = ManualHostConfig::new(room_name, bind_addr);
        cfg.connection_generation = generation.max(1);
        cfg.invite_ttl_secs = DEFAULT_INVITE_TTL_SECS;
        cfg.ice_active_timeout = Duration::from_millis(DEFAULT_ICE_ACTIVE_TIMEOUT_MS);
        cfg.auth_timeout = Duration::from_millis(DEFAULT_NOISE_AUTH_TIMEOUT_MS);
        cfg.allow_loopback = allow_loopback || bind_ip.is_loopback() || bind_ip.is_unspecified();
        match self.active_path {
            ConnectionPathKind::DirectIce => {
                cfg.stun_config = stun_for_direct;
                cfg.allow_vpn_adapters = false;
            }
            ConnectionPathKind::DirectLocalNetwork => {
                cfg.stun_config = StunServerConfig::disabled();
                cfg.allow_vpn_adapters = false;
            }
            ConnectionPathKind::VirtualLan => {
                // Virtual LAN peers already share virtual L3 addresses; keep zero external STUN leak.
                cfg.stun_config = StunServerConfig::disabled();
                cfg.allow_vpn_adapters = true;
            }
            ConnectionPathKind::RelayOptional | ConnectionPathKind::Unavailable => {
                return Err(RELAY_FALLBACK_STATUS_MSG.to_string());
            }
        }
        Ok(cfg)
    }

    /// Build Guest config scoped explicitly to chosen adapter/Virtual LAN while strictly enforcing
    /// Noise mutual auth.
    pub fn build_guest_config(
        &self,
        port: u16,
        stun_for_direct: StunServerConfig,
        allow_loopback: bool,
    ) -> Result<ManualGuestConfig, String> {
        let bind_ip = self.selected_bind_ip.unwrap_or(Ipv4Addr::UNSPECIFIED);
        if bind_ip.is_loopback() && !allow_loopback {
            return Err("loopback bind disallowed for non-local fallback".to_string());
        }
        let bind_addr = SocketAddr::new(IpAddr::V4(bind_ip), port);
        let mut cfg = ManualGuestConfig::new(bind_addr);
        cfg.allow_loopback = allow_loopback || bind_ip.is_loopback() || bind_ip.is_unspecified();
        match self.active_path {
            ConnectionPathKind::DirectIce => {
                cfg.stun_config = stun_for_direct;
                cfg.allow_vpn_adapters = false;
            }
            ConnectionPathKind::DirectLocalNetwork => {
                cfg.stun_config = StunServerConfig::disabled();
                cfg.allow_vpn_adapters = false;
            }
            ConnectionPathKind::VirtualLan => {
                cfg.stun_config = StunServerConfig::disabled();
                cfg.allow_vpn_adapters = true;
            }
            ConnectionPathKind::RelayOptional | ConnectionPathKind::Unavailable => {
                return Err(RELAY_FALLBACK_STATUS_MSG.to_string());
            }
        }
        Ok(cfg)
    }

    fn push_attempted(&mut self, path: ConnectionPathKind) {
        if !self.attempted_paths.contains(&path) {
            self.attempted_paths.push(path);
        }
    }
}
