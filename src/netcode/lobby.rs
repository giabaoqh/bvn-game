//! Real UDP LAN Room Lobby protocol (`PKT_KIND_LOBBY = 0x03`).
//!
//! Coordinates pre-match room membership, version/compatibility checks,
//! synchronized Character/Assist/Stage selection (including deterministic Random
//! resolution), Ready state management with invalidation on changes, atomic
//! `MatchConfig` + `asset_fingerprint` agreement, socket handoff into GGRS
//! `P2PSession`, and mutual post-match Rematch / Return-to-Room consensus.

use crate::assist::AssistRegistry;
use crate::character::{CharacterMetadataSummary, CharacterRegistry};
use crate::config::{
    compute_config_fingerprint_with_closures, resolve_random_character_id, GameModeKind,
    MatchConfig, RoundRulesConfig,
};
use crate::netcode::config::RollbackTuningConfig;
use crate::netcode::handshake::{
    LanAgreedSession, LanHandshakeSpec, BUILD_COMPAT_ID, INPUT_PROTOCOL_VERSION,
};
use crate::netcode::lan_session::LanPlayerRole;
use crate::netcode::transport_abstraction::{
    BoxedGameplaySocket, LobbyControlTransport, PeerEndpoint,
};
use crate::netcode::udp_transport::{LanTransportError, LanUdpSocket, PKT_KIND_LOBBY};
use crate::simulation::MATCH_STATE_VERSION;
use crate::stage::StageRegistry;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

pub const LOBBY_PROTOCOL_VERSION: u16 = 1;
const RETRY_INTERVAL: Duration = Duration::from_millis(120);
const HEARTBEAT_INTERVAL: Duration = Duration::from_millis(500);
const MAX_RESOLVED_HISTORY: usize = 32;

/// Bounded O(1) 64-bit sliding sequence deduplication window supporting out-of-order packets
/// without unbounded heap allocation during long sessions.
#[derive(Clone, Debug, Default)]
pub struct RemoteSeqWindow {
    pub highest: u64,
    mask: u64,
}

impl RemoteSeqWindow {
    pub fn reset(&mut self) {
        self.highest = 0;
        self.mask = 0;
    }

    /// Returns `true` if `seq` has not been seen yet (and marks it seen).
    /// Rejects `seq == 0`, exact duplicates, and packets older than 64 behind `highest`.
    pub fn insert(&mut self, seq: u64) -> bool {
        if seq == 0 {
            return false;
        }
        if self.highest == 0 {
            self.highest = seq;
            self.mask = 1;
            return true;
        }
        if seq > self.highest {
            let shift = seq - self.highest;
            self.mask = if shift >= 64 {
                1
            } else {
                (self.mask << shift) | 1
            };
            self.highest = seq;
            return true;
        }
        let delta = self.highest - seq;
        if delta >= 64 {
            return false;
        }
        let bit = 1u64 << delta;
        if (self.mask & bit) != 0 {
            return false;
        }
        self.mask |= bit;
        true
    }
}

/// Authoritative synchronized lobby state replicated from Host to Guest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbySyncState {
    pub room_id: u64,
    pub room_name: String,
    pub host_label: String,
    pub guest_label: Option<String>,
    pub selection_revision: u64,
    pub p1_character_id: String,
    pub p1_is_random: bool,
    pub p1_assist_id: Option<String>,
    pub p2_character_id: String,
    pub p2_is_random: bool,
    pub p2_assist_id: Option<String>,
    pub stage_id: String,
    pub stage_is_random: bool,
    pub round_time_secs: i32,
    pub wins_to_win: u8,
    pub hp_scale_pct: u16,
    pub host_ready: bool,
    pub guest_ready: bool,
    pub guest_connected: bool,
    pub guest_compatible: bool,
    pub input_delay: usize,
    pub max_prediction_window: usize,
    pub match_seed: u64,
    pub next_session_seq: u64,
}

impl LobbySyncState {
    #[allow(clippy::too_many_arguments)]
    pub fn default_room(
        room_id: u64,
        room_name: String,
        input_delay: usize,
        max_prediction_window: usize,
        p1_default: String,
        p2_default: String,
        stage_default: String,
        p1_assist: Option<String>,
        p2_assist: Option<String>,
    ) -> Self {
        Self {
            room_id,
            room_name,
            host_label: "Player 1 (Host)".to_string(),
            guest_label: None,
            selection_revision: 1,
            p1_character_id: p1_default,
            p1_is_random: false,
            p1_assist_id: p1_assist,
            p2_character_id: p2_default,
            p2_is_random: false,
            p2_assist_id: p2_assist,
            stage_id: stage_default,
            stage_is_random: false,
            round_time_secs: RoundRulesConfig::default().round_time_secs,
            wins_to_win: RoundRulesConfig::default().wins_to_win,
            hp_scale_pct: RoundRulesConfig::default().hp_scale_pct,
            host_ready: false,
            guest_ready: false,
            guest_connected: false,
            guest_compatible: false,
            input_delay,
            max_prediction_window,
            match_seed: room_id ^ 0x9E37_79B9_7F4A_7C15,
            next_session_seq: 1,
        }
    }

    pub fn invalidate_ready(&mut self) {
        self.selection_revision = self.selection_revision.saturating_add(1);
        self.host_ready = false;
        self.guest_ready = false;
    }

    pub fn both_ready(&self) -> bool {
        self.guest_connected && self.guest_compatible && self.host_ready && self.guest_ready
    }

    /// Build a deterministic `MatchConfig` + `asset_fingerprint` for the current synchronized room state.
    pub fn build_match_config(
        &self,
        summaries: &[CharacterMetadataSummary],
    ) -> Option<MatchConfig> {
        let p1_meta = summaries.iter().find(|s| s.id == self.p1_character_id)?;
        let p2_meta = summaries.iter().find(|s| s.id == self.p2_character_id)?;
        let rules = RoundRulesConfig {
            wins_to_win: self.wins_to_win.max(1),
            round_time_secs: self.round_time_secs,
            hp_scale_pct: self.hp_scale_pct.max(10),
        };
        let fp = compute_config_fingerprint_with_closures(
            p1_meta,
            p2_meta,
            summaries,
            &self.stage_id,
            self.p1_assist_id.as_deref(),
            self.p2_assist_id.as_deref(),
            &rules,
        );
        Some(MatchConfig {
            schema_version: MATCH_STATE_VERSION,
            mode: GameModeKind::LocalMultiplayer,
            p1_character_id: self.p1_character_id.clone(),
            p2_character_id: self.p2_character_id.clone(),
            p1_assist_id: self.p1_assist_id.clone(),
            p2_assist_id: self.p2_assist_id.clone(),
            stage_id: self.stage_id.clone(),
            round_rules: rules,
            seed: self.match_seed,
            asset_fingerprint: fp,
        })
    }

    pub fn allocate_session_id(&mut self) -> u64 {
        let seq = self.next_session_seq;
        self.next_session_seq = self.next_session_seq.saturating_add(1);
        // Mix room_id and monotonic sequence so every match / rematch gets a unique non-zero ID.
        let mixed = self
            .room_id
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(seq.wrapping_mul(0xBF58_476D_1CE4_E5B9));
        if mixed == 0 {
            1
        } else {
            mixed
        }
    }
}

/// Guest selection request (concrete ID or deterministic random seed request).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuestPickChoice {
    Concrete(String),
    Random { comic_filter: Option<u8>, seed: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuestAssistChoice {
    Concrete(Option<String>),
    Random { seed: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PostMatchChoice {
    Rematch,
    ReturnToRoom,
    LeaveRoom,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyEnvelope {
    pub lobby_protocol_version: u16,
    pub build_compat: String,
    pub sim_version: u32,
    pub input_protocol_version: u16,
    pub room_id: u64,
    pub seq: u64,
    pub ack_seq: u64,
    pub revision: u64,
    pub message: LobbyMessage,
}

impl LobbyEnvelope {
    pub fn validate_compatibility(&self) -> Result<(), String> {
        if self.lobby_protocol_version != LOBBY_PROTOCOL_VERSION {
            return Err(format!(
                "Lobby protocol version {} != local {}",
                self.lobby_protocol_version, LOBBY_PROTOCOL_VERSION
            ));
        }
        if self.build_compat != BUILD_COMPAT_ID {
            return Err(format!(
                "Build compatibility '{}' != local '{}'",
                self.build_compat, BUILD_COMPAT_ID
            ));
        }
        if self.sim_version != MATCH_STATE_VERSION {
            return Err(format!(
                "Simulation version {} != local {}",
                self.sim_version, MATCH_STATE_VERSION
            ));
        }
        if self.input_protocol_version != INPUT_PROTOCOL_VERSION {
            return Err(format!(
                "Input protocol version {} != local {}",
                self.input_protocol_version, INPUT_PROTOCOL_VERSION
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LobbyMessage {
    JoinRequest {
        player_label: String,
        preferred_p2_character: Option<String>,
    },
    JoinAccepted {
        state: LobbySyncState,
    },
    JoinRejected {
        reason: String,
    },
    LobbyState {
        state: LobbySyncState,
    },
    GuestSelection {
        character: GuestPickChoice,
        assist: GuestAssistChoice,
    },
    ReadyState {
        ready: bool,
        for_revision: u64,
    },
    MatchConfigOffer {
        session_id: u64,
        for_revision: u64,
        match_config: MatchConfig,
        asset_fingerprint: u64,
        input_delay: usize,
        max_prediction_window: usize,
    },
    MatchConfigAccept {
        session_id: u64,
        for_revision: u64,
        asset_fingerprint: u64,
    },
    MatchConfigRejected {
        session_id: u64,
        reason: String,
    },
    StartMatch {
        session_id: u64,
        for_revision: u64,
        match_config: MatchConfig,
        input_delay: usize,
        max_prediction_window: usize,
    },
    StartMatchAck {
        session_id: u64,
    },
    LeaveRoom {
        reason: String,
    },
    Heartbeat {
        sent_ms: u64,
    },
    HeartbeatAck {
        echo_ms: u64,
    },
    RematchVote {
        old_session_id: u64,
        choice: PostMatchChoice,
    },
    PostMatchResolution {
        old_session_id: u64,
        new_session_id: Option<u64>,
        resolution: PostMatchChoice,
        sync_state: LobbySyncState,
    },
}

/// Event emitted to Bevy UI/runtime by `LanLobbySession`.
#[derive(Clone, Debug)]
pub enum LobbyEvent {
    GuestJoined(SocketAddr),
    GuestLeft(String),
    Rejected(String),
    MatchReadyToStart {
        agreed: LanAgreedSession,
        tuning: RollbackTuningConfig,
    },
    RematchVoteUpdated,
    RematchAgreed {
        agreed: LanAgreedSession,
        tuning: RollbackTuningConfig,
    },
    ReturnedToRoom(String),
    PeerDisconnected(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyPhase {
    ConnectingJoin,
    InLobby,
    NegotiatingStart { session_id: u64, for_revision: u64 },
    StartingMatch { session_id: u64 },
    InMatch { session_id: u64 },
    PostMatch { session_id: u64 },
    Closed,
}

/// Non-blocking UDP lobby coordinator owning `LanUdpSocket` between room entry and match launch.
pub struct LanLobbyRuntime {
    pub role: LanPlayerRole,
    pub room_id: u64,
    pub advertise_discovery: bool,
    pub socket: Option<LanUdpSocket>,
    pub custom_transport: Option<Box<dyn LobbyControlTransport>>,
    pub transport_label: String,
    pub peer_addr: Option<SocketAddr>,
    pub state: LobbySyncState,
    pub phase: LobbyPhase,
    pub status_banner: String,
    pub last_error: Option<String>,
    pub rtt_ms: Option<u32>,
    pub connection_timeout: Duration,
    pub created_at: Instant,
    last_packet_at: Instant,
    last_heartbeat_at: Instant,
    last_state_send_at: Instant,
    next_seq: u64,
    last_remote_seq: u64,
    seen_remote_seqs: RemoteSeqWindow,
    last_remote_ack: u64,
    pending_offer: Option<(LanHandshakeSpec, Instant)>,
    pending_start: Option<(LanHandshakeSpec, Instant)>,
    pending_guest_ready: Option<(bool, u64, Instant)>,
    pending_guest_selection: Option<(GuestPickChoice, GuestAssistChoice, u64, Instant)>,
    pending_guest_start_confirm: Option<(LanAgreedSession, RollbackTuningConfig, bool, Instant)>,
    pending_rematch_resolution: Option<(LobbyMessage, LanHandshakeSpec, Instant)>,
    last_returned_resolution: Option<(u64, LobbySyncState)>,
    pub post_match_session_id: Option<u64>,
    pub local_post_vote: Option<PostMatchChoice>,
    pub remote_post_vote: Option<PostMatchChoice>,
    resolved_rematch_sessions: VecDeque<u64>,
}

impl LanLobbyRuntime {
    fn record_resolved_rematch(&mut self, sid: u64) {
        if !self.resolved_rematch_sessions.contains(&sid) {
            if self.resolved_rematch_sessions.len() >= MAX_RESOLVED_HISTORY {
                self.resolved_rematch_sessions.pop_front();
            }
            self.resolved_rematch_sessions.push_back(sid);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn host_new(
        socket: LanUdpSocket,
        room_id: u64,
        room_name: String,
        input_delay: usize,
        max_prediction_window: usize,
        advertise_discovery: bool,
        connection_timeout: Duration,
        p1_default: String,
        p2_default: String,
        stage_default: String,
        p1_assist: Option<String>,
        p2_assist: Option<String>,
    ) -> Self {
        let now = Instant::now();
        let bind_addr = socket.local_addr();
        let state = LobbySyncState::default_room(
            room_id,
            room_name,
            input_delay,
            max_prediction_window,
            p1_default,
            p2_default,
            stage_default,
            p1_assist,
            p2_assist,
        );
        Self {
            role: LanPlayerRole::Host,
            room_id,
            advertise_discovery,
            socket: Some(socket),
            custom_transport: None,
            transport_label: "LAN Direct".to_string(),
            peer_addr: None,
            state,
            phase: LobbyPhase::InLobby,
            status_banner: format!("Room listening on {bind_addr} — Waiting for Guest..."),
            last_error: None,
            rtt_ms: None,
            connection_timeout,
            created_at: now,
            last_packet_at: now,
            last_heartbeat_at: now,
            last_state_send_at: now,
            next_seq: 1,
            last_remote_seq: 0,
            seen_remote_seqs: RemoteSeqWindow::default(),
            last_remote_ack: 0,
            pending_offer: None,
            pending_start: None,
            pending_guest_ready: None,
            pending_guest_selection: None,
            pending_guest_start_confirm: None,
            pending_rematch_resolution: None,
            last_returned_resolution: None,
            post_match_session_id: None,
            local_post_vote: None,
            remote_post_vote: None,
            resolved_rematch_sessions: VecDeque::new(),
        }
    }

    pub fn guest_connecting(
        socket: LanUdpSocket,
        host_addr: SocketAddr,
        connection_timeout: Duration,
    ) -> Self {
        let now = Instant::now();
        let state = LobbySyncState::default_room(
            0,
            "Connecting...".to_string(),
            2,
            8,
            "ichigo".to_string(),
            "naruto".to_string(),
            "shuangji".to_string(),
            Some("kon".to_string()),
            Some("uryuu".to_string()),
        );
        let mut rt = Self {
            role: LanPlayerRole::Guest,
            room_id: 0,
            advertise_discovery: false,
            socket: Some(socket),
            custom_transport: None,
            transport_label: "LAN Direct".to_string(),
            peer_addr: Some(host_addr),
            state,
            phase: LobbyPhase::ConnectingJoin,
            status_banner: format!("Sending Join Request to {host_addr}..."),
            last_error: None,
            rtt_ms: None,
            connection_timeout,
            created_at: now,
            last_packet_at: now,
            last_heartbeat_at: now,
            last_state_send_at: now,
            next_seq: 1,
            last_remote_seq: 0,
            seen_remote_seqs: RemoteSeqWindow::default(),
            last_remote_ack: 0,
            pending_offer: None,
            pending_start: None,
            pending_guest_ready: None,
            pending_guest_selection: None,
            pending_guest_start_confirm: None,
            pending_rematch_resolution: None,
            last_returned_resolution: None,
            post_match_session_id: None,
            local_post_vote: None,
            remote_post_vote: None,
            resolved_rematch_sessions: VecDeque::new(),
        };
        rt.send_join_request();
        rt
    }

    pub fn elapsed_since_created(&self) -> Duration {
        Instant::now().saturating_duration_since(self.created_at)
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.created_at.elapsed().as_millis() as u64
    }

    pub fn socket_local_addr(&self) -> Option<SocketAddr> {
        self.custom_transport
            .as_ref()
            .and_then(|t| t.local_socket_addr())
            .or_else(|| self.socket.as_ref().map(|s| s.local_addr()))
    }

    pub fn has_active_transport(&self) -> bool {
        self.custom_transport.is_some() || self.socket.is_some()
    }

    pub fn is_transport_authenticated(&self) -> bool {
        if let Some(ref custom) = self.custom_transport {
            custom.is_ready_for_lobby()
        } else {
            self.socket.is_some()
        }
    }

    pub fn is_encrypted_transport(&self) -> bool {
        self.custom_transport.is_some()
    }

    pub fn set_transport_label(&mut self, label: impl Into<String>) {
        self.transport_label = label.into();
    }

    pub fn take_control_transport(&mut self) -> Option<Box<dyn LobbyControlTransport>> {
        self.custom_transport.take()
    }

    /// Take ownership of the active transport wrapped in `SharedControlTransport` so it can be
    /// reclaimed after GGRS `P2PSession` exits cleanly (enabling encrypted Internet Rematch
    /// without dropping Noise_XX keys or reusing nonces).
    pub fn take_reclaimable_gameplay_socket(
        &mut self,
    ) -> Result<
        (
            BoxedGameplaySocket,
            crate::netcode::transport_abstraction::SharedControlTransport,
        ),
        String,
    > {
        let Some(custom) = self.custom_transport.take() else {
            return Err("no reclaimable custom control transport present".to_string());
        };
        if !custom.is_ready_for_lobby() {
            return Err("cannot transition unauthenticated transport into GGRS".to_string());
        }
        Ok(crate::netcode::transport_abstraction::wrap_reclaimable_control_transport(custom))
    }

    /// Take ownership of either the authenticated `custom_transport` or LAN `socket`
    /// and convert it into a `BoxedGameplaySocket` for `build_p2p_session_with_socket`.
    pub fn take_gameplay_socket(&mut self) -> Result<BoxedGameplaySocket, String> {
        if let Some(custom) = self.custom_transport.take() {
            if !custom.is_ready_for_lobby() {
                return Err("cannot transition unauthenticated transport into GGRS".to_string());
            }
            custom.into_gameplay_socket().map_err(|e| e.to_string())
        } else if let Some(sock) = self.socket.take() {
            Ok(BoxedGameplaySocket(Box::new(sock)))
        } else {
            Err("no transport socket available for gameplay handoff".to_string())
        }
    }

    /// Host lobby over an already authenticated `LobbyControlTransport` (e.g. `SecurePeerTransport`).
    #[allow(clippy::too_many_arguments)]
    pub fn host_new_with_transport(
        transport: Box<dyn LobbyControlTransport>,
        room_id: u64,
        room_name: String,
        input_delay: usize,
        max_prediction_window: usize,
        connection_timeout: Duration,
        p1_default: String,
        p2_default: String,
        stage_default: String,
        p1_assist: Option<String>,
        p2_assist: Option<String>,
    ) -> Result<Self, String> {
        if !transport.is_ready_for_lobby() {
            return Err("host lobby requires authenticated peer connection first".to_string());
        }
        let now = Instant::now();
        let bind_label = transport
            .local_socket_addr()
            .map(|a| a.to_string())
            .unwrap_or_else(|| "secure-peer".to_string());
        let state = LobbySyncState::default_room(
            room_id,
            room_name,
            input_delay,
            max_prediction_window,
            p1_default,
            p2_default,
            stage_default,
            p1_assist,
            p2_assist,
        );
        Ok(Self {
            role: LanPlayerRole::Host,
            room_id,
            advertise_discovery: false,
            socket: None,
            custom_transport: Some(transport),
            transport_label: "Internet Direct P2P (Noise_XX + ICE)".to_string(),
            peer_addr: None,
            state,
            phase: LobbyPhase::InLobby,
            status_banner: format!("Secure room listening on {bind_label} — Waiting for Guest..."),
            last_error: None,
            rtt_ms: None,
            connection_timeout,
            created_at: now,
            last_packet_at: now,
            last_heartbeat_at: now,
            last_state_send_at: now,
            next_seq: 1,
            last_remote_seq: 0,
            seen_remote_seqs: RemoteSeqWindow::default(),
            last_remote_ack: 0,
            pending_offer: None,
            pending_start: None,
            pending_guest_ready: None,
            pending_guest_selection: None,
            pending_guest_start_confirm: None,
            pending_rematch_resolution: None,
            last_returned_resolution: None,
            post_match_session_id: None,
            local_post_vote: None,
            remote_post_vote: None,
            resolved_rematch_sessions: VecDeque::new(),
        })
    }

    /// Guest lobby over an already authenticated `LobbyControlTransport` (e.g. `SecurePeerTransport`).
    pub fn guest_connecting_with_transport(
        transport: Box<dyn LobbyControlTransport>,
        host_addr: SocketAddr,
        connection_timeout: Duration,
    ) -> Result<Self, String> {
        if !transport.is_ready_for_lobby() {
            return Err("guest lobby requires authenticated peer connection first".to_string());
        }
        let now = Instant::now();
        let state = LobbySyncState::default_room(
            0,
            "Connecting...".to_string(),
            2,
            8,
            "ichigo".to_string(),
            "naruto".to_string(),
            "shuangji".to_string(),
            Some("kon".to_string()),
            Some("uryuu".to_string()),
        );
        let mut rt = Self {
            role: LanPlayerRole::Guest,
            room_id: 0,
            advertise_discovery: false,
            socket: None,
            custom_transport: Some(transport),
            transport_label: "Internet Direct P2P (Noise_XX + ICE)".to_string(),
            peer_addr: Some(host_addr),
            state,
            phase: LobbyPhase::ConnectingJoin,
            status_banner: format!("Sending encrypted Join Request to {host_addr}..."),
            last_error: None,
            rtt_ms: None,
            connection_timeout,
            created_at: now,
            last_packet_at: now,
            last_heartbeat_at: now,
            last_state_send_at: now,
            next_seq: 1,
            last_remote_seq: 0,
            seen_remote_seqs: RemoteSeqWindow::default(),
            last_remote_ack: 0,
            pending_offer: None,
            pending_start: None,
            pending_guest_ready: None,
            pending_guest_selection: None,
            pending_guest_start_confirm: None,
            pending_rematch_resolution: None,
            last_returned_resolution: None,
            post_match_session_id: None,
            local_post_vote: None,
            remote_post_vote: None,
            resolved_rematch_sessions: VecDeque::new(),
        };
        rt.send_join_request();
        Ok(rt)
    }

    fn set_active_session_filter(&mut self, session_id: u64, src: SocketAddr) {
        if let Some(ref mut custom) = self.custom_transport {
            custom.set_gameplay_session_filter(session_id, &PeerEndpoint::UdpIpv4(src));
        } else if let Some(ref mut sock) = self.socket {
            sock.set_session_filter(session_id, src);
        }
    }

    fn has_buffered_ggrs_packets(&self) -> bool {
        if let Some(ref custom) = self.custom_transport {
            custom.has_buffered_gameplay()
        } else {
            self.socket.as_ref().is_some_and(|s| s.has_buffered_ggrs())
        }
    }

    pub fn player_count(&self) -> u8 {
        if self.state.guest_connected {
            2
        } else {
            1
        }
    }

    pub fn tuning(&self) -> RollbackTuningConfig {
        RollbackTuningConfig::default()
            .with_input_delay(self.state.input_delay)
            .with_max_prediction_window(self.state.max_prediction_window)
    }

    fn send_envelope(
        &mut self,
        to: SocketAddr,
        msg: LobbyMessage,
    ) -> Result<(), LanTransportError> {
        if !self.has_active_transport() {
            return Ok(());
        }
        let env = LobbyEnvelope {
            lobby_protocol_version: LOBBY_PROTOCOL_VERSION,
            build_compat: BUILD_COMPAT_ID.to_string(),
            sim_version: MATCH_STATE_VERSION,
            input_protocol_version: INPUT_PROTOCOL_VERSION,
            room_id: self.room_id,
            seq: self.next_seq,
            ack_seq: self.last_remote_seq,
            revision: self.state.selection_revision,
            message: msg,
        };
        self.next_seq += 1;
        let payload = bincode::serialize(&env)
            .map_err(|e| LanTransportError::SendFailed(format!("lobby encode: {e}")))?;
        if let Some(ref mut custom) = self.custom_transport {
            if !custom.is_ready_for_lobby() {
                return Err(LanTransportError::Rejected(
                    "unauthenticated peer cannot send lobby packets".to_string(),
                ));
            }
            custom.send_control(
                PKT_KIND_LOBBY,
                self.room_id,
                &payload,
                &PeerEndpoint::UdpIpv4(to),
            )?;
        } else if let Some(ref mut sock) = self.socket {
            sock.send_framed(PKT_KIND_LOBBY, self.room_id, &payload, to)?;
        }
        Ok(())
    }

    fn send_join_request(&mut self) {
        if let Some(host_addr) = self.peer_addr {
            let _ = self.send_envelope(
                host_addr,
                LobbyMessage::JoinRequest {
                    player_label: "Player 2 (Guest)".to_string(),
                    preferred_p2_character: None,
                },
            );
            self.last_state_send_at = Instant::now();
        }
    }

    pub fn send_leave_notice(&mut self, reason: &str) {
        if let Some(peer) = self.peer_addr {
            let _ = self.send_envelope(
                peer,
                LobbyMessage::LeaveRoom {
                    reason: reason.to_string(),
                },
            );
        }
        self.phase = LobbyPhase::Closed;
    }

    pub fn broadcast_lobby_state(&mut self) {
        if self.role == LanPlayerRole::Host {
            if let Some(peer) = self.peer_addr {
                let st = self.state.clone();
                let _ = self.send_envelope(peer, LobbyMessage::LobbyState { state: st });
                self.last_state_send_at = Instant::now();
            }
        }
    }

    /// Host mutates P1 character (either concrete or deterministic Random) and invalidates Ready flags.
    pub fn host_set_p1_character(
        &mut self,
        slot_id: &str,
        comic_filter: Option<u8>,
        is_random: bool,
        summaries: &[CharacterMetadataSummary],
    ) {
        if self.role != LanPlayerRole::Host || !matches!(self.phase, LobbyPhase::InLobby) {
            return;
        }
        let resolved = if is_random {
            self.state.match_seed = self.state.match_seed.wrapping_add(1);
            resolve_random_character_id(summaries, comic_filter, self.state.match_seed)
                .unwrap_or_else(|| self.state.p1_character_id.clone())
        } else {
            slot_id.to_string()
        };
        self.state.p1_character_id = resolved;
        self.state.p1_is_random = is_random;
        self.state.invalidate_ready();
        self.pending_offer = None;
        self.pending_start = None;
        self.broadcast_lobby_state();
    }

    pub fn host_set_p1_assist(&mut self, assist_id: Option<String>) {
        if self.role != LanPlayerRole::Host || !matches!(self.phase, LobbyPhase::InLobby) {
            return;
        }
        self.state.p1_assist_id = assist_id;
        self.state.invalidate_ready();
        self.pending_offer = None;
        self.pending_start = None;
        self.broadcast_lobby_state();
    }

    pub fn host_set_stage(&mut self, stage_id: String, is_random: bool) {
        if self.role != LanPlayerRole::Host || !matches!(self.phase, LobbyPhase::InLobby) {
            return;
        }
        self.state.stage_id = stage_id;
        self.state.stage_is_random = is_random;
        self.state.invalidate_ready();
        self.pending_offer = None;
        self.pending_start = None;
        self.broadcast_lobby_state();
    }

    pub fn host_cycle_round_rules(&mut self, time_secs: i32, wins_to_win: u8, hp_scale_pct: u16) {
        if self.role != LanPlayerRole::Host || !matches!(self.phase, LobbyPhase::InLobby) {
            return;
        }
        self.state.round_time_secs = time_secs;
        self.state.wins_to_win = wins_to_win.clamp(1, 3);
        self.state.hp_scale_pct = hp_scale_pct.clamp(50, 200);
        self.state.invalidate_ready();
        self.pending_offer = None;
        self.pending_start = None;
        self.broadcast_lobby_state();
    }

    /// Guest picks P2 character/assist and transmits `GuestSelection` to Host with retry until acknowledged.
    pub fn guest_select_p2(&mut self, character: GuestPickChoice, assist: GuestAssistChoice) {
        if self.role != LanPlayerRole::Guest || !matches!(self.phase, LobbyPhase::InLobby) {
            return;
        }
        let now = Instant::now();
        let base_rev = self.state.selection_revision;
        self.pending_guest_selection = Some((character.clone(), assist.clone(), base_rev, now));
        self.pending_guest_ready = None;
        if let Some(host_addr) = self.peer_addr {
            let _ = self.send_envelope(
                host_addr,
                LobbyMessage::GuestSelection { character, assist },
            );
        }
    }

    /// Toggle Ready for the local player (`Host` -> `host_ready`, `Guest` -> sends `ReadyState` with retry until reflected in `LobbyState`).
    pub fn toggle_ready(&mut self) {
        if !matches!(self.phase, LobbyPhase::InLobby) {
            return;
        }
        match self.role {
            LanPlayerRole::Host => {
                self.state.host_ready = !self.state.host_ready;
                self.broadcast_lobby_state();
            }
            LanPlayerRole::Guest => {
                let next_ready = !self.state.guest_ready;
                let rev = self.state.selection_revision;
                self.state.guest_ready = next_ready;
                self.pending_guest_ready = Some((next_ready, rev, Instant::now()));
                if let Some(host_addr) = self.peer_addr {
                    let _ = self.send_envelope(
                        host_addr,
                        LobbyMessage::ReadyState {
                            ready: next_ready,
                            for_revision: rev,
                        },
                    );
                }
            }
        }
    }

    /// Host initiates `MatchConfigOffer` -> `MatchConfigAccept` -> `StartMatch` ONCE when both peers are ready.
    pub fn host_initiate_start(
        &mut self,
        summaries: &[CharacterMetadataSummary],
    ) -> Result<(), String> {
        self.host_initiate_start_with_stages(summaries, &StageRegistry::default())
    }

    /// Host initiates `MatchConfigOffer` resolving `stage_is_random` cleanly via `stages`.
    pub fn host_initiate_start_with_stages(
        &mut self,
        summaries: &[CharacterMetadataSummary],
        stages: &StageRegistry,
    ) -> Result<(), String> {
        if self.role != LanPlayerRole::Host {
            return Err("Only Host can start the LAN match".to_string());
        }
        if !matches!(self.phase, LobbyPhase::InLobby) {
            return Err("Start Match already in progress".to_string());
        }
        if !self.state.guest_connected {
            return Err("Waiting for Guest to join room".to_string());
        }
        if !self.state.both_ready() {
            return Err("Both Host and Guest must be READY before starting".to_string());
        }
        let Some(peer) = self.peer_addr else {
            return Err("No Guest endpoint".to_string());
        };
        let session_id = self.state.allocate_session_id();
        if self.state.stage_is_random {
            let resolved = stages
                .resolve_random_stage_id(self.state.match_seed ^ session_id)
                .ok_or_else(|| "No playable stages available for Random Stage".to_string())?;
            self.state.stage_id = resolved;
        }
        let match_cfg = self
            .state
            .build_match_config(summaries)
            .ok_or_else(|| "Selected character bundle missing from registry".to_string())?;
        let tuning = self.tuning();
        let spec = LanHandshakeSpec::new(
            match_cfg.clone(),
            &tuning,
            match_cfg.asset_fingerprint,
            session_id,
        );
        let for_rev = self.state.selection_revision;

        self.phase = LobbyPhase::NegotiatingStart {
            session_id,
            for_revision: for_rev,
        };
        self.pending_offer = Some((spec, Instant::now()));
        self.status_banner = "Syncing MatchConfig with Guest...".to_string();
        let _ = self.send_envelope(
            peer,
            LobbyMessage::MatchConfigOffer {
                session_id,
                for_revision: for_rev,
                match_config: match_cfg.clone(),
                asset_fingerprint: match_cfg.asset_fingerprint,
                input_delay: tuning.input_delay,
                max_prediction_window: tuning.max_prediction_window,
            },
        );
        Ok(())
    }

    /// Cast post-match vote (`Rematch` / `ReturnToRoom` / `LeaveRoom`). Host initiates `PostMatchResolution` only on mutual Rematch consensus!
    pub fn submit_post_match_vote(&mut self, old_session_id: u64, choice: PostMatchChoice) {
        self.post_match_session_id = Some(old_session_id);
        self.local_post_vote = Some(choice);
        if let Some(peer) = self.peer_addr {
            let _ = self.send_envelope(
                peer,
                LobbyMessage::RematchVote {
                    old_session_id,
                    choice,
                },
            );
        }
    }

    /// Notify lobby that match ended cleanly and post-match negotiation begins for `session_id`.
    pub fn enter_post_match(&mut self, session_id: u64, sock: LanUdpSocket) {
        self.socket = Some(sock);
        self.phase = LobbyPhase::PostMatch { session_id };
        self.post_match_session_id = Some(session_id);
        self.local_post_vote = None;
        self.remote_post_vote = None;
        self.pending_offer = None;
        self.pending_start = None;
        self.pending_guest_start_confirm = None;
        self.pending_rematch_resolution = None;
        self.last_packet_at = Instant::now();
    }

    /// Reconstruct `LanLobbyRuntime` in `PostMatch` preserving encrypted `LobbyControlTransport`
    /// (`SecurePeerTransport`) so Noise_XX mutual auth and monotonic AEAD nonces remain unbroken.
    #[allow(clippy::too_many_arguments)]
    pub fn resume_post_match_with_transport(
        role: LanPlayerRole,
        room_id: u64,
        peer_addr: SocketAddr,
        sync_state: LobbySyncState,
        connection_timeout: Duration,
        old_session_id: u64,
        transport: Box<dyn LobbyControlTransport>,
        transport_label: String,
    ) -> Result<Self, String> {
        if !transport.is_ready_for_lobby() {
            return Err(
                "cannot resume encrypted post-match lobby: peer transport not ready".into(),
            );
        }
        let now = Instant::now();
        Ok(Self {
            role,
            room_id,
            advertise_discovery: false,
            socket: None,
            custom_transport: Some(transport),
            transport_label,
            peer_addr: Some(peer_addr),
            state: sync_state,
            phase: LobbyPhase::PostMatch {
                session_id: old_session_id,
            },
            status_banner: "Match complete (Encrypted) — choose Rematch, Return to Room, or Leave."
                .into(),
            last_error: None,
            rtt_ms: None,
            connection_timeout,
            created_at: now,
            last_packet_at: now,
            last_heartbeat_at: now,
            last_state_send_at: now,
            next_seq: 1,
            last_remote_seq: 0,
            seen_remote_seqs: RemoteSeqWindow::default(),
            last_remote_ack: 0,
            pending_offer: None,
            pending_start: None,
            pending_guest_ready: None,
            pending_guest_selection: None,
            pending_guest_start_confirm: None,
            pending_rematch_resolution: None,
            last_returned_resolution: None,
            post_match_session_id: Some(old_session_id),
            local_post_vote: None,
            remote_post_vote: None,
            resolved_rematch_sessions: VecDeque::new(),
        })
    }

    /// Reconstruct `LanLobbyRuntime` in `PostMatch` from preserved room metadata + rebound socket.
    #[allow(clippy::too_many_arguments)]
    pub fn resume_post_match(
        role: LanPlayerRole,
        room_id: u64,
        peer_addr: SocketAddr,
        sync_state: LobbySyncState,
        advertise_discovery: bool,
        connection_timeout: Duration,
        old_session_id: u64,
        sock: LanUdpSocket,
    ) -> Self {
        let now = Instant::now();
        Self {
            role,
            room_id,
            advertise_discovery,
            socket: Some(sock),
            custom_transport: None,
            transport_label: "LAN Direct".to_string(),
            peer_addr: Some(peer_addr),
            state: sync_state,
            phase: LobbyPhase::PostMatch {
                session_id: old_session_id,
            },
            status_banner: "Match complete — choose Rematch, Return to Room, or Leave.".into(),
            last_error: None,
            rtt_ms: None,
            connection_timeout,
            created_at: now,
            last_packet_at: now,
            last_heartbeat_at: now,
            last_state_send_at: now,
            next_seq: 1,
            last_remote_seq: 0,
            seen_remote_seqs: RemoteSeqWindow::default(),
            last_remote_ack: 0,
            pending_offer: None,
            pending_start: None,
            pending_guest_ready: None,
            pending_guest_selection: None,
            pending_guest_start_confirm: None,
            pending_rematch_resolution: None,
            last_returned_resolution: None,
            post_match_session_id: Some(old_session_id),
            local_post_vote: None,
            remote_post_vote: None,
            resolved_rematch_sessions: VecDeque::new(),
        }
    }

    /// Poll non-blocking UDP lobby messages, drive retries/heartbeats, and emit events.
    pub fn poll(
        &mut self,
        summaries: &[CharacterMetadataSummary],
        chars: &CharacterRegistry,
        stages: &StageRegistry,
        assists: &AssistRegistry,
    ) -> Vec<LobbyEvent> {
        let mut events = Vec::new();
        let now = Instant::now();

        if matches!(self.phase, LobbyPhase::Closed) {
            return events;
        }

        // Retransmits while waiting in ConnectingJoin, NegotiatingStart, StartingMatch, or PostMatch
        self.drive_periodic_sends(now);

        // Connection timeout while Guest is dialing
        if matches!(self.phase, LobbyPhase::ConnectingJoin)
            && now.saturating_duration_since(self.created_at) >= self.connection_timeout
        {
            self.last_error = Some(format!(
                "Timed out connecting to Host {} after {:.1}s",
                self.peer_addr
                    .map(|p| p.to_string())
                    .unwrap_or_else(|| "unknown".into()),
                self.connection_timeout.as_secs_f32()
            ));
            self.phase = LobbyPhase::Closed;
            events.push(LobbyEvent::Rejected(
                self.last_error.clone().unwrap_or_default(),
            ));
            return events;
        }

        // Peer inactivity disconnect check once Guest is connected
        if self.state.guest_connected
            && !matches!(self.phase, LobbyPhase::InMatch { .. } | LobbyPhase::Closed)
            && now.saturating_duration_since(self.last_packet_at) >= self.connection_timeout
        {
            let msg = format!(
                "Lost connection to peer ({:.1}s timeout)",
                self.connection_timeout.as_secs_f32()
            );
            self.last_error = Some(msg.clone());
            self.state.guest_connected = false;
            self.state.guest_ready = false;
            if self.role == LanPlayerRole::Host {
                self.peer_addr = None;
                self.phase = LobbyPhase::InLobby;
                self.state.guest_label = None;
                self.status_banner =
                    format!("Guest disconnected ({msg}). Waiting for new player...");
            } else {
                self.phase = LobbyPhase::Closed;
            }
            events.push(LobbyEvent::PeerDisconnected(msg));
            return events;
        }

        let incoming: Vec<(SocketAddr, u64, Vec<u8>)> =
            if let Some(ref mut custom) = self.custom_transport {
                if !custom.is_ready_for_lobby() {
                    return events;
                }
                custom
                    .poll_control(PKT_KIND_LOBBY)
                    .into_iter()
                    .filter_map(|(ep, sid, payload)| ep.socket_addr().map(|a| (a, sid, payload)))
                    .collect()
            } else if let Some(ref mut sock) = self.socket {
                sock.poll_lobby_packets()
            } else {
                return events;
            };

        for (src, pkt_room_id, raw) in incoming {
            let Ok(env) = bincode::deserialize::<LobbyEnvelope>(&raw) else {
                continue;
            };
            self.handle_envelope(
                src,
                pkt_room_id,
                env,
                now,
                summaries,
                chars,
                stages,
                assists,
                &mut events,
            );
        }

        // Host checks whether mutual Rematch agreement was reached!
        if self.role == LanPlayerRole::Host {
            if let LobbyPhase::PostMatch { session_id } = self.phase {
                self.check_host_post_match_consensus(session_id, summaries, stages, &mut events);
            }
        }

        // Guest awaiting Host confirmation of StartMatchAck / PostMatchResolution:
        // If an early PKT_KIND_GGRS packet already arrived from Host, Host is confirmed in P2PSession!
        if self.role == LanPlayerRole::Guest {
            if let LobbyPhase::StartingMatch { session_id } = self.phase {
                if self.has_buffered_ggrs_packets() {
                    if let Some((agreed, tuning, is_rematch, _)) =
                        self.pending_guest_start_confirm.take()
                    {
                        self.phase = LobbyPhase::InMatch { session_id };
                        events.push(if is_rematch {
                            LobbyEvent::RematchAgreed { agreed, tuning }
                        } else {
                            LobbyEvent::MatchReadyToStart { agreed, tuning }
                        });
                    }
                }
            }
        }

        events
    }

    fn drive_periodic_sends(&mut self, now: Instant) {
        match self.phase {
            LobbyPhase::ConnectingJoin => {
                if now.saturating_duration_since(self.last_state_send_at) >= RETRY_INTERVAL {
                    self.send_join_request();
                }
            }
            LobbyPhase::InLobby => {
                if self.role == LanPlayerRole::Host
                    && self.peer_addr.is_some()
                    && now.saturating_duration_since(self.last_state_send_at)
                        >= Duration::from_millis(400)
                {
                    self.broadcast_lobby_state();
                }
                if self.role == LanPlayerRole::Guest {
                    if let Some((ref char_pick, ref assist_pick, base_rev, last_sent)) =
                        self.pending_guest_selection.clone()
                    {
                        if self.state.selection_revision <= base_rev
                            && now.saturating_duration_since(last_sent) >= RETRY_INTERVAL
                        {
                            if let Some(peer) = self.peer_addr {
                                let _ = self.send_envelope(
                                    peer,
                                    LobbyMessage::GuestSelection {
                                        character: char_pick.clone(),
                                        assist: assist_pick.clone(),
                                    },
                                );
                            }
                            if let Some((_, _, _, ref mut ts)) = self.pending_guest_selection {
                                *ts = now;
                            }
                        } else if self.state.selection_revision > base_rev {
                            self.pending_guest_selection = None;
                        }
                    }
                    if let Some((desired_ready, target_rev, last_sent)) = self.pending_guest_ready {
                        if target_rev != self.state.selection_revision {
                            self.pending_guest_ready = None;
                        } else if now.saturating_duration_since(last_sent) >= RETRY_INTERVAL {
                            if let Some(peer) = self.peer_addr {
                                let _ = self.send_envelope(
                                    peer,
                                    LobbyMessage::ReadyState {
                                        ready: desired_ready,
                                        for_revision: target_rev,
                                    },
                                );
                            }
                            if let Some((_, _, ref mut ts)) = self.pending_guest_ready {
                                *ts = now;
                            }
                        }
                    }
                }
                if self.peer_addr.is_some()
                    && now.saturating_duration_since(self.last_heartbeat_at) >= HEARTBEAT_INTERVAL
                {
                    if let Some(peer) = self.peer_addr {
                        let _ = self.send_envelope(
                            peer,
                            LobbyMessage::Heartbeat {
                                sent_ms: self.elapsed_ms(),
                            },
                        );
                        self.last_heartbeat_at = now;
                    }
                }
            }
            LobbyPhase::NegotiatingStart { for_revision, .. } => {
                if let Some((spec, last_sent)) = self.pending_offer.clone() {
                    if now.saturating_duration_since(last_sent) >= RETRY_INTERVAL {
                        if let Some(peer) = self.peer_addr {
                            let _ = self.send_envelope(
                                peer,
                                LobbyMessage::MatchConfigOffer {
                                    session_id: spec.session_id,
                                    for_revision,
                                    match_config: spec.match_config.clone(),
                                    asset_fingerprint: spec.asset_fingerprint,
                                    input_delay: spec.input_delay,
                                    max_prediction_window: spec.max_prediction_window,
                                },
                            );
                        }
                        if let Some((_, ref mut ts)) = self.pending_offer {
                            *ts = now;
                        }
                    }
                }
            }
            LobbyPhase::StartingMatch { session_id } => {
                if self.role == LanPlayerRole::Host {
                    if let Some((ref res_msg, _, last_sent)) =
                        self.pending_rematch_resolution.clone()
                    {
                        if now.saturating_duration_since(last_sent) >= RETRY_INTERVAL {
                            if let Some(peer) = self.peer_addr {
                                let _ = self.send_envelope(peer, res_msg.clone());
                            }
                            if let Some((_, _, ref mut ts)) = self.pending_rematch_resolution {
                                *ts = now;
                            }
                        }
                    } else if let Some((spec, last_sent)) = self.pending_start.clone() {
                        if now.saturating_duration_since(last_sent) >= RETRY_INTERVAL {
                            if let Some(peer) = self.peer_addr {
                                let _ = self.send_envelope(
                                    peer,
                                    LobbyMessage::StartMatch {
                                        session_id: spec.session_id,
                                        for_revision: self.state.selection_revision,
                                        match_config: spec.match_config.clone(),
                                        input_delay: spec.input_delay,
                                        max_prediction_window: spec.max_prediction_window,
                                    },
                                );
                            }
                            if let Some((_, ref mut ts)) = self.pending_start {
                                *ts = now;
                            }
                        }
                    }
                } else if let Some((_, _, _, last_sent)) = self.pending_guest_start_confirm {
                    if now.saturating_duration_since(last_sent) >= RETRY_INTERVAL {
                        if let Some(peer) = self.peer_addr {
                            let _ = self
                                .send_envelope(peer, LobbyMessage::StartMatchAck { session_id });
                        }
                        if let Some((_, _, _, ref mut ts)) = self.pending_guest_start_confirm {
                            *ts = now;
                        }
                    }
                }
            }
            LobbyPhase::PostMatch { session_id } => {
                if let (Some(peer), Some(choice)) = (self.peer_addr, self.local_post_vote) {
                    if now.saturating_duration_since(self.last_heartbeat_at) >= RETRY_INTERVAL {
                        let _ = self.send_envelope(
                            peer,
                            LobbyMessage::RematchVote {
                                old_session_id: session_id,
                                choice,
                            },
                        );
                        self.last_heartbeat_at = now;
                    }
                }
            }
            LobbyPhase::InMatch { .. } | LobbyPhase::Closed => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_envelope(
        &mut self,
        src: SocketAddr,
        pkt_room_id: u64,
        env: LobbyEnvelope,
        now: Instant,
        summaries: &[CharacterMetadataSummary],
        chars: &CharacterRegistry,
        stages: &StageRegistry,
        assists: &AssistRegistry,
        events: &mut Vec<LobbyEvent>,
    ) {
        // Validate room scoping for active room peers
        if self.role == LanPlayerRole::Host {
            if pkt_room_id != 0 && pkt_room_id != self.room_id {
                return;
            }
            if let Some(bound_peer) = self.peer_addr {
                if src != bound_peer && !matches!(env.message, LobbyMessage::JoinRequest { .. }) {
                    return;
                }
            }
        } else if let Some(host_addr) = self.peer_addr {
            if src != host_addr {
                return;
            }
            if !matches!(self.phase, LobbyPhase::ConnectingJoin)
                && env.room_id != self.room_id
                && self.room_id != 0
            {
                return;
            }
        }

        // Reject incompatible protocol/build/sim versions explicitly
        if let Err(compat_err) = env.validate_compatibility() {
            if self.role == LanPlayerRole::Host
                && matches!(env.message, LobbyMessage::JoinRequest { .. })
            {
                let _ = self.send_envelope(
                    src,
                    LobbyMessage::JoinRejected {
                        reason: format!("Version mismatch: {compat_err}"),
                    },
                );
            } else if self.role == LanPlayerRole::Guest {
                self.last_error = Some(compat_err.clone());
                self.phase = LobbyPhase::Closed;
                events.push(LobbyEvent::Rejected(compat_err));
            }
            return;
        }

        // Duplicate sequence filter (except JoinRequest reconnect from same peer)
        if !matches!(env.message, LobbyMessage::JoinRequest { .. })
            && !self.seen_remote_seqs.insert(env.seq)
        {
            return;
        }
        if env.seq > self.last_remote_seq {
            self.last_remote_seq = env.seq;
        }
        if env.ack_seq > self.last_remote_ack {
            self.last_remote_ack = env.ack_seq;
        }
        self.last_packet_at = now;

        match env.message {
            LobbyMessage::JoinRequest { player_label, .. } => {
                if self.role != LanPlayerRole::Host {
                    return;
                }
                if let Some(existing) = self.peer_addr {
                    if existing != src && self.state.guest_connected {
                        let _ = self.send_envelope(
                            src,
                            LobbyMessage::JoinRejected {
                                reason: "Room is full (2/2 players)".to_string(),
                            },
                        );
                        return;
                    }
                }
                let first_join = self.peer_addr != Some(src) || !self.state.guest_connected;
                self.peer_addr = Some(src);
                self.state.guest_connected = true;
                self.state.guest_compatible = true;
                self.state.guest_label = Some(player_label);
                if first_join {
                    self.state.host_ready = false;
                    self.state.guest_ready = false;
                    self.seen_remote_seqs.reset();
                    self.seen_remote_seqs.insert(env.seq);
                    self.last_remote_seq = env.seq;
                }
                self.status_banner = format!("Guest connected from {src}");
                let state = self.state.clone();
                let _ = self.send_envelope(src, LobbyMessage::JoinAccepted { state });
                if first_join {
                    events.push(LobbyEvent::GuestJoined(src));
                }
            }
            LobbyMessage::JoinAccepted { state } => {
                if self.role != LanPlayerRole::Guest {
                    return;
                }
                self.room_id = state.room_id;
                self.state = state;
                self.phase = LobbyPhase::InLobby;
                self.last_error = None;
                self.status_banner = format!("Connected to room '{}'", self.state.room_name);
                events.push(LobbyEvent::GuestJoined(src));
            }
            LobbyMessage::JoinRejected { reason } => {
                if self.role != LanPlayerRole::Guest {
                    return;
                }
                self.last_error = Some(reason.clone());
                self.phase = LobbyPhase::Closed;
                events.push(LobbyEvent::Rejected(reason));
            }
            LobbyMessage::LobbyState { state } => {
                if self.role != LanPlayerRole::Guest {
                    return;
                }
                // Reject stale revisions; accept equal revision only if ready flags or guest connection info updated
                if state.selection_revision < self.state.selection_revision {
                    return;
                }
                if state.selection_revision > self.state.selection_revision
                    || matches!(self.phase, LobbyPhase::ConnectingJoin)
                {
                    let prev_rev = self.state.selection_revision;
                    self.room_id = state.room_id;
                    self.state = state;
                    self.phase = LobbyPhase::InLobby;
                    if self.state.selection_revision > prev_rev {
                        self.pending_guest_selection = None;
                        if self
                            .pending_guest_ready
                            .is_some_and(|(_, r, _)| r != self.state.selection_revision)
                        {
                            self.pending_guest_ready = None;
                        }
                    }
                } else {
                    if self.pending_guest_ready.is_some_and(|(desired, rev, _)| {
                        rev == self.state.selection_revision && state.guest_ready == desired
                    }) {
                        self.pending_guest_ready = None;
                    }
                    // Preserve optimistic local Ready display only while awaiting Host reflection on same revision
                    let guest_ready_disp = if let Some((desired, rev, _)) = self.pending_guest_ready
                    {
                        if rev == self.state.selection_revision && state.guest_ready != desired {
                            desired
                        } else {
                            state.guest_ready
                        }
                    } else {
                        state.guest_ready
                    };
                    self.state.host_ready = state.host_ready;
                    self.state.guest_ready = guest_ready_disp;
                    self.state.guest_connected = state.guest_connected;
                    self.state.guest_compatible = state.guest_compatible;
                    self.state.host_label = state.host_label;
                    self.state.guest_label = state.guest_label;
                    self.state.round_time_secs = state.round_time_secs;
                    self.state.wins_to_win = state.wins_to_win;
                    self.state.hp_scale_pct = state.hp_scale_pct;
                }
            }
            LobbyMessage::GuestSelection { character, assist } => {
                if self.role != LanPlayerRole::Host || !matches!(self.phase, LobbyPhase::InLobby) {
                    return;
                }
                match character {
                    GuestPickChoice::Concrete(cid) => {
                        if summaries.iter().any(|s| s.id == cid) {
                            self.state.p2_character_id = cid;
                            self.state.p2_is_random = false;
                        }
                    }
                    GuestPickChoice::Random { comic_filter, seed } => {
                        if let Some(cid) =
                            resolve_random_character_id(summaries, comic_filter, seed)
                        {
                            self.state.p2_character_id = cid;
                            self.state.p2_is_random = true;
                        }
                    }
                }
                match assist {
                    GuestAssistChoice::Concrete(opt_aid) => {
                        self.state.p2_assist_id = opt_aid;
                    }
                    GuestAssistChoice::Random { seed } => {
                        if !assists.assists.is_empty() {
                            let idx = (seed % assists.assists.len() as u64) as usize;
                            self.state.p2_assist_id = Some(assists.assists[idx].assist.id.clone());
                        }
                    }
                }
                self.state.invalidate_ready();
                self.pending_offer = None;
                self.pending_start = None;
                self.broadcast_lobby_state();
            }
            LobbyMessage::ReadyState {
                ready,
                for_revision,
            } => {
                if self.role != LanPlayerRole::Host || !matches!(self.phase, LobbyPhase::InLobby) {
                    return;
                }
                // Stale Ready for an outdated selection revision is rejected!
                if for_revision != self.state.selection_revision {
                    self.broadcast_lobby_state();
                    return;
                }
                self.state.guest_ready = ready;
                self.broadcast_lobby_state();
            }
            LobbyMessage::MatchConfigOffer {
                session_id,
                for_revision,
                match_config,
                asset_fingerprint,
                input_delay,
                max_prediction_window,
            } => {
                if self.role != LanPlayerRole::Guest {
                    return;
                }
                if for_revision < self.state.selection_revision {
                    return;
                }
                let mut local_eval_state = self.state.clone();
                if local_eval_state.stage_is_random
                    && stages.get_by_id(&match_config.stage_id).is_some()
                {
                    local_eval_state.stage_id = match_config.stage_id.clone();
                }
                let local_fp = local_eval_state
                    .build_match_config(summaries)
                    .map(|c| c.asset_fingerprint)
                    .unwrap_or(0);
                let tuning = RollbackTuningConfig::default()
                    .with_input_delay(input_delay)
                    .with_max_prediction_window(max_prediction_window);
                let spec = LanHandshakeSpec::new(
                    match_config.clone(),
                    &tuning,
                    asset_fingerprint,
                    session_id,
                );
                match spec
                    .validate_against_local(local_fp, chars, stages, assists)
                    .and_then(|_| tuning.validate().map(|_| ()))
                {
                    Ok(()) => {
                        let _ = self.send_envelope(
                            src,
                            LobbyMessage::MatchConfigAccept {
                                session_id,
                                for_revision,
                                asset_fingerprint,
                            },
                        );
                    }
                    Err(reason) => {
                        let _ = self.send_envelope(
                            src,
                            LobbyMessage::MatchConfigRejected {
                                session_id,
                                reason: reason.clone(),
                            },
                        );
                        self.last_error = Some(reason);
                    }
                }
            }
            LobbyMessage::MatchConfigAccept {
                session_id,
                for_revision,
                asset_fingerprint,
            } => {
                if self.role != LanPlayerRole::Host {
                    return;
                }
                if let LobbyPhase::NegotiatingStart {
                    session_id: expected_sid,
                    for_revision: expected_rev,
                } = self.phase
                {
                    if session_id != expected_sid || for_revision != expected_rev {
                        return;
                    }
                    if let Some((spec, _)) = self.pending_offer.take() {
                        if spec.asset_fingerprint != asset_fingerprint {
                            return;
                        }
                        self.phase = LobbyPhase::StartingMatch { session_id };
                        self.pending_start = Some((spec.clone(), now));
                        self.status_banner = "Match agreed! Launching...".to_string();
                        let _ = self.send_envelope(
                            src,
                            LobbyMessage::StartMatch {
                                session_id,
                                for_revision,
                                match_config: spec.match_config.clone(),
                                input_delay: spec.input_delay,
                                max_prediction_window: spec.max_prediction_window,
                            },
                        );
                    }
                }
            }
            LobbyMessage::MatchConfigRejected { session_id, reason } => {
                if self.role == LanPlayerRole::Host
                    && matches!(self.phase, LobbyPhase::NegotiatingStart { session_id: s, .. } if s == session_id)
                {
                    self.phase = LobbyPhase::InLobby;
                    self.pending_offer = None;
                    self.state.host_ready = false;
                    self.state.guest_ready = false;
                    self.last_error = Some(format!("Guest rejected MatchConfig: {reason}"));
                    self.broadcast_lobby_state();
                }
            }
            LobbyMessage::StartMatch {
                session_id,
                for_revision: _,
                match_config,
                input_delay,
                max_prediction_window,
            } => {
                if self.role != LanPlayerRole::Guest {
                    return;
                }
                // Idempotent resend of StartMatchAck if already in StartingMatch or InMatch
                if matches!(
                    self.phase,
                    LobbyPhase::StartingMatch { session_id: s } | LobbyPhase::InMatch { session_id: s } if s == session_id
                ) {
                    let _ = self.send_envelope(src, LobbyMessage::StartMatchAck { session_id });
                    return;
                }
                if !matches!(
                    self.phase,
                    LobbyPhase::InLobby | LobbyPhase::PostMatch { .. }
                ) {
                    return;
                }
                let tuning = RollbackTuningConfig::default()
                    .with_input_delay(input_delay)
                    .with_max_prediction_window(max_prediction_window);
                let spec = LanHandshakeSpec::new(
                    match_config.clone(),
                    &tuning,
                    match_config.asset_fingerprint,
                    session_id,
                );
                self.set_active_session_filter(session_id, src);
                let _ = self.send_envelope(src, LobbyMessage::StartMatchAck { session_id });
                // Wait in StartingMatch until Host confirms receipt (Host StartMatchAck echo or early GGRS packet)
                self.phase = LobbyPhase::StartingMatch { session_id };
                self.pending_guest_start_confirm = Some((
                    LanAgreedSession {
                        session_id,
                        peer_addr: src,
                        spec,
                    },
                    tuning,
                    false,
                    now,
                ));
                self.status_banner = "Confirming match launch with Host...".to_string();
            }
            LobbyMessage::StartMatchAck { session_id } => {
                if self.role == LanPlayerRole::Host {
                    if let LobbyPhase::StartingMatch {
                        session_id: expected_sid,
                    } = self.phase
                    {
                        if session_id != expected_sid {
                            return;
                        }
                        // Echo StartMatchAck back to Guest before Host leaves RoomLobby
                        let _ = self.send_envelope(src, LobbyMessage::StartMatchAck { session_id });
                        if let Some((_, spec, _)) = self.pending_rematch_resolution.take() {
                            self.set_active_session_filter(session_id, src);
                            self.phase = LobbyPhase::InMatch { session_id };
                            let tuning = RollbackTuningConfig::default()
                                .with_input_delay(spec.input_delay)
                                .with_max_prediction_window(spec.max_prediction_window);
                            events.push(LobbyEvent::RematchAgreed {
                                agreed: LanAgreedSession {
                                    session_id,
                                    peer_addr: src,
                                    spec,
                                },
                                tuning,
                            });
                        } else if let Some((spec, _)) = self.pending_start.take() {
                            self.set_active_session_filter(session_id, src);
                            self.phase = LobbyPhase::InMatch { session_id };
                            let tuning = RollbackTuningConfig::default()
                                .with_input_delay(spec.input_delay)
                                .with_max_prediction_window(spec.max_prediction_window);
                            events.push(LobbyEvent::MatchReadyToStart {
                                agreed: LanAgreedSession {
                                    session_id,
                                    peer_addr: src,
                                    spec,
                                },
                                tuning,
                            });
                        }
                    } else if matches!(self.phase, LobbyPhase::InMatch { session_id: s } if s == session_id)
                    {
                        let _ = self.send_envelope(src, LobbyMessage::StartMatchAck { session_id });
                    }
                } else if let LobbyPhase::StartingMatch {
                    session_id: expected_sid,
                } = self.phase
                {
                    if session_id == expected_sid {
                        if let Some((agreed, tuning, is_rematch, _)) =
                            self.pending_guest_start_confirm.take()
                        {
                            self.phase = LobbyPhase::InMatch { session_id };
                            events.push(if is_rematch {
                                LobbyEvent::RematchAgreed { agreed, tuning }
                            } else {
                                LobbyEvent::MatchReadyToStart { agreed, tuning }
                            });
                        }
                    }
                }
            }
            LobbyMessage::LeaveRoom { reason } => {
                self.state.guest_connected = false;
                self.state.guest_ready = false;
                if self.role == LanPlayerRole::Host {
                    self.peer_addr = None;
                    self.state.guest_label = None;
                    self.phase = LobbyPhase::InLobby;
                    self.status_banner = format!("Guest left room ({reason})");
                    events.push(LobbyEvent::GuestLeft(reason));
                } else {
                    self.last_error = Some(format!("Host closed room: {reason}"));
                    self.phase = LobbyPhase::Closed;
                    events.push(LobbyEvent::PeerDisconnected(reason));
                }
            }
            LobbyMessage::Heartbeat { sent_ms } => {
                let _ = self.send_envelope(src, LobbyMessage::HeartbeatAck { echo_ms: sent_ms });
            }
            LobbyMessage::HeartbeatAck { echo_ms } => {
                let now_ms = self.elapsed_ms();
                if now_ms >= echo_ms {
                    self.rtt_ms = Some((now_ms - echo_ms) as u32);
                }
            }
            LobbyMessage::RematchVote {
                old_session_id,
                choice,
            } => {
                // Recovery if Guest still retries ReturnToRoom vote after Host already re-entered InLobby
                if self.role == LanPlayerRole::Host
                    && matches!(self.phase, LobbyPhase::InLobby)
                    && choice == PostMatchChoice::ReturnToRoom
                {
                    if let Some((prev_sid, ref sync_snap)) = self.last_returned_resolution {
                        if prev_sid == old_session_id {
                            let snap = sync_snap.clone();
                            let _ = self.send_envelope(
                                src,
                                LobbyMessage::PostMatchResolution {
                                    old_session_id,
                                    new_session_id: None,
                                    resolution: PostMatchChoice::ReturnToRoom,
                                    sync_state: snap,
                                },
                            );
                        }
                    }
                    return;
                }
                if !matches!(self.phase, LobbyPhase::PostMatch { session_id } if session_id == old_session_id)
                {
                    return;
                }
                self.remote_post_vote = Some(choice);
                events.push(LobbyEvent::RematchVoteUpdated);
            }
            LobbyMessage::PostMatchResolution {
                old_session_id,
                new_session_id,
                resolution,
                sync_state,
            } => {
                if self.role != LanPlayerRole::Guest {
                    return;
                }
                if let Some(new_sid) = new_session_id {
                    if matches!(
                        self.phase,
                        LobbyPhase::StartingMatch { session_id } | LobbyPhase::InMatch { session_id } if session_id == new_sid
                    ) {
                        let _ = self.send_envelope(
                            src,
                            LobbyMessage::StartMatchAck {
                                session_id: new_sid,
                            },
                        );
                        return;
                    }
                }
                if self.resolved_rematch_sessions.contains(&old_session_id) {
                    return;
                }
                match resolution {
                    PostMatchChoice::Rematch => {
                        let Some(new_sid) = new_session_id else {
                            return;
                        };
                        self.record_resolved_rematch(old_session_id);
                        // Use Host's exact match_seed without double-incrementing!
                        self.state = sync_state;
                        if let Some(cfg) = self.state.build_match_config(summaries) {
                            let tuning = self.tuning();
                            let spec = LanHandshakeSpec::new(
                                cfg.clone(),
                                &tuning,
                                cfg.asset_fingerprint,
                                new_sid,
                            );
                            self.set_active_session_filter(new_sid, src);
                            let _ = self.send_envelope(
                                src,
                                LobbyMessage::StartMatchAck {
                                    session_id: new_sid,
                                },
                            );
                            self.phase = LobbyPhase::StartingMatch {
                                session_id: new_sid,
                            };
                            self.pending_guest_start_confirm = Some((
                                LanAgreedSession {
                                    session_id: new_sid,
                                    peer_addr: src,
                                    spec,
                                },
                                tuning,
                                true,
                                now,
                            ));
                        }
                    }
                    PostMatchChoice::ReturnToRoom => {
                        self.record_resolved_rematch(old_session_id);
                        self.state = sync_state;
                        self.state.host_ready = false;
                        self.state.guest_ready = false;
                        self.pending_guest_ready = None;
                        self.pending_guest_selection = None;
                        self.phase = LobbyPhase::InLobby;
                        events.push(LobbyEvent::ReturnedToRoom(
                            "Returned to LAN Room Lobby".to_string(),
                        ));
                    }
                    PostMatchChoice::LeaveRoom => {
                        self.record_resolved_rematch(old_session_id);
                        self.phase = LobbyPhase::Closed;
                        events.push(LobbyEvent::PeerDisconnected(
                            "Host left the LAN room".to_string(),
                        ));
                    }
                }
            }
        }
    }

    fn check_host_post_match_consensus(
        &mut self,
        old_session_id: u64,
        summaries: &[CharacterMetadataSummary],
        stages: &StageRegistry,
        events: &mut Vec<LobbyEvent>,
    ) {
        if self.resolved_rematch_sessions.contains(&old_session_id) {
            return;
        }
        let Some(peer) = self.peer_addr else {
            return;
        };

        // LeaveRoom takes effect cleanly for whoever chose it
        if self.local_post_vote == Some(PostMatchChoice::LeaveRoom) {
            self.record_resolved_rematch(old_session_id);
            let _ = self.send_envelope(
                peer,
                LobbyMessage::PostMatchResolution {
                    old_session_id,
                    new_session_id: None,
                    resolution: PostMatchChoice::LeaveRoom,
                    sync_state: self.state.clone(),
                },
            );
            self.phase = LobbyPhase::Closed;
            events.push(LobbyEvent::PeerDisconnected("Left room".to_string()));
            return;
        }
        if self.remote_post_vote == Some(PostMatchChoice::LeaveRoom) {
            self.record_resolved_rematch(old_session_id);
            self.state.guest_connected = false;
            self.state.guest_ready = false;
            self.state.guest_label = None;
            self.peer_addr = None;
            self.phase = LobbyPhase::InLobby;
            events.push(LobbyEvent::GuestLeft("Guest left after match".to_string()));
            return;
        }

        // ReturnToRoom requires mutual consensus; save snapshot in case resolution packet is lost and needs resend
        if self.local_post_vote == Some(PostMatchChoice::ReturnToRoom)
            && self.remote_post_vote == Some(PostMatchChoice::ReturnToRoom)
        {
            self.record_resolved_rematch(old_session_id);
            self.state.invalidate_ready();
            let snap = self.state.clone();
            self.last_returned_resolution = Some((old_session_id, snap.clone()));
            let _ = self.send_envelope(
                peer,
                LobbyMessage::PostMatchResolution {
                    old_session_id,
                    new_session_id: None,
                    resolution: PostMatchChoice::ReturnToRoom,
                    sync_state: snap,
                },
            );
            self.phase = LobbyPhase::InLobby;
            events.push(LobbyEvent::ReturnedToRoom(
                "Both players returned to Room Lobby".to_string(),
            ));
            return;
        }

        // Rematch strictly requires BOTH Host and Guest to vote Rematch; transition waits for StartMatchAck!
        if self.local_post_vote == Some(PostMatchChoice::Rematch)
            && self.remote_post_vote == Some(PostMatchChoice::Rematch)
        {
            self.record_resolved_rematch(old_session_id);
            let new_sid = self.state.allocate_session_id();
            self.state.match_seed = self.state.match_seed.wrapping_add(1);
            if self.state.stage_is_random {
                if let Some(resolved) =
                    stages.resolve_random_stage_id(self.state.match_seed ^ new_sid)
                {
                    self.state.stage_id = resolved;
                }
            }
            if let Some(cfg) = self.state.build_match_config(summaries) {
                let tuning = self.tuning();
                let spec =
                    LanHandshakeSpec::new(cfg.clone(), &tuning, cfg.asset_fingerprint, new_sid);
                let res_msg = LobbyMessage::PostMatchResolution {
                    old_session_id,
                    new_session_id: Some(new_sid),
                    resolution: PostMatchChoice::Rematch,
                    sync_state: self.state.clone(),
                };
                self.pending_rematch_resolution = Some((res_msg.clone(), spec, Instant::now()));
                self.phase = LobbyPhase::StartingMatch {
                    session_id: new_sid,
                };
                let _ = self.send_envelope(peer, res_msg);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_summaries() -> Vec<CharacterMetadataSummary> {
        vec![
            CharacterMetadataSummary {
                id: "ichigo".into(),
                name: "Ichigo".into(),
                comic_type: 0,
                portrait_path: None,
                gameplay_fingerprint_sha256: "aaa".into(),
                transformations: Vec::new(),
                root_dir: std::path::PathBuf::new(),
            },
            CharacterMetadataSummary {
                id: "naruto".into(),
                name: "Naruto".into(),
                comic_type: 1,
                portrait_path: None,
                gameplay_fingerprint_sha256: "bbb".into(),
                transformations: Vec::new(),
                root_dir: std::path::PathBuf::new(),
            },
        ]
    }

    #[test]
    fn ready_invalidates_on_any_selection_change_and_stale_ready_is_ignored() {
        let sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
        let mut host = LanLobbyRuntime::host_new(
            sock,
            0x1234,
            "Test Room".into(),
            2,
            8,
            false,
            Duration::from_secs(5),
            "ichigo".into(),
            "naruto".into(),
            "shuangji".into(),
            Some("kon".into()),
            Some("uryuu".into()),
        );
        host.peer_addr = Some("127.0.0.1:49999".parse().unwrap());
        host.state.guest_connected = true;
        host.state.guest_compatible = true;
        host.state.host_ready = true;
        host.state.guest_ready = true;
        let old_rev = host.state.selection_revision;

        // Mutate selection -> Ready flags must BOTH reset and revision increment
        host.host_set_stage("desert".into(), false);
        assert_eq!(host.state.selection_revision, old_rev + 1);
        assert!(!host.state.host_ready);
        assert!(!host.state.guest_ready);

        // Simulated stale Ready packet for old_rev must NOT set guest_ready!
        let summaries = test_summaries();
        let chars = CharacterRegistry::from_summaries(summaries.clone());
        let stages = StageRegistry::default();
        let assists = AssistRegistry::default();
        let mut evs = Vec::new();
        let env = LobbyEnvelope {
            lobby_protocol_version: LOBBY_PROTOCOL_VERSION,
            build_compat: BUILD_COMPAT_ID.to_string(),
            sim_version: MATCH_STATE_VERSION,
            input_protocol_version: INPUT_PROTOCOL_VERSION,
            room_id: 0x1234,
            seq: 1,
            ack_seq: 0,
            revision: old_rev,
            message: LobbyMessage::ReadyState {
                ready: true,
                for_revision: old_rev,
            },
        };
        host.handle_envelope(
            "127.0.0.1:49999".parse().unwrap(),
            0x1234,
            env,
            Instant::now(),
            &summaries,
            &chars,
            &stages,
            &assists,
            &mut evs,
        );
        assert!(!host.state.guest_ready);
    }

    #[test]
    fn protocol_mismatch_envelope_rejected() {
        let env = LobbyEnvelope {
            lobby_protocol_version: LOBBY_PROTOCOL_VERSION + 9,
            build_compat: BUILD_COMPAT_ID.to_string(),
            sim_version: MATCH_STATE_VERSION,
            input_protocol_version: INPUT_PROTOCOL_VERSION,
            room_id: 1,
            seq: 1,
            ack_seq: 0,
            revision: 1,
            message: LobbyMessage::Heartbeat { sent_ms: 1 },
        };
        assert!(env.validate_compatibility().is_err());
    }

    #[test]
    fn duplicate_sequence_packet_ignored_idempotently() {
        let sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
        let mut host = LanLobbyRuntime::host_new(
            sock,
            77,
            "Dup Test".into(),
            2,
            8,
            false,
            Duration::from_secs(5),
            "ichigo".into(),
            "naruto".into(),
            "shuangji".into(),
            None,
            None,
        );
        let peer: SocketAddr = "127.0.0.1:41000".parse().unwrap();
        host.peer_addr = Some(peer);
        host.state.guest_connected = true;
        host.state.guest_compatible = true;
        let summaries = test_summaries();
        let chars = CharacterRegistry::from_summaries(summaries.clone());
        let stages = StageRegistry::default();
        let assists = AssistRegistry::default();

        let make_ready = |seq: u64| LobbyEnvelope {
            lobby_protocol_version: LOBBY_PROTOCOL_VERSION,
            build_compat: BUILD_COMPAT_ID.to_string(),
            sim_version: MATCH_STATE_VERSION,
            input_protocol_version: INPUT_PROTOCOL_VERSION,
            room_id: 77,
            seq,
            ack_seq: 0,
            revision: 1,
            message: LobbyMessage::ReadyState {
                ready: true,
                for_revision: 1,
            },
        };
        let mut evs = Vec::new();
        host.handle_envelope(
            peer,
            77,
            make_ready(10),
            Instant::now(),
            &summaries,
            &chars,
            &stages,
            &assists,
            &mut evs,
        );
        assert!(host.state.guest_ready);

        // Now reset guest_ready locally to verify duplicate seq=10 is ignored
        host.state.guest_ready = false;
        host.handle_envelope(
            peer,
            77,
            make_ready(10),
            Instant::now(),
            &summaries,
            &chars,
            &stages,
            &assists,
            &mut evs,
        );
        assert!(!host.state.guest_ready);
    }

    #[test]
    fn rematch_requires_mutual_consensus_and_issues_fresh_session_id() {
        let h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
        let g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
        let g_addr = g_sock.local_addr();
        let mut host = LanLobbyRuntime::host_new(
            h_sock,
            999,
            "Rematch Room".into(),
            2,
            8,
            false,
            Duration::from_secs(5),
            "ichigo".into(),
            "naruto".into(),
            "shuangji".into(),
            None,
            None,
        );
        host.peer_addr = Some(g_addr);
        host.state.guest_connected = true;
        host.state.guest_compatible = true;
        let old_sid = 111u64;
        let h_sock2 = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
        host.enter_post_match(old_sid, h_sock2);

        let summaries = test_summaries();
        let mut evs = Vec::new();

        // Host alone voting Rematch does NOT trigger rematch
        let stages_empty = StageRegistry::default();
        host.submit_post_match_vote(old_sid, PostMatchChoice::Rematch);
        host.check_host_post_match_consensus(old_sid, &summaries, &stages_empty, &mut evs);
        assert!(evs.is_empty());

        // Guest also votes Rematch -> consensus transitions Host into StartingMatch with fresh new_sid,
        // awaiting Guest's StartMatchAck before emitting RematchAgreed!
        host.remote_post_vote = Some(PostMatchChoice::Rematch);
        host.check_host_post_match_consensus(old_sid, &summaries, &stages_empty, &mut evs);
        assert!(evs.is_empty());
        let new_sid = match host.phase {
            LobbyPhase::StartingMatch { session_id } => session_id,
            other => panic!("expected StartingMatch, got {other:?}"),
        };
        assert_ne!(new_sid, old_sid);

        // Simulate Guest StartMatchAck arriving back -> emits RematchAgreed!
        let chars = CharacterRegistry::from_summaries(summaries.clone());
        let stages = StageRegistry::default();
        let assists = AssistRegistry::default();
        let ack_env = LobbyEnvelope {
            lobby_protocol_version: LOBBY_PROTOCOL_VERSION,
            build_compat: BUILD_COMPAT_ID.to_string(),
            sim_version: MATCH_STATE_VERSION,
            input_protocol_version: INPUT_PROTOCOL_VERSION,
            room_id: host.room_id,
            seq: 55,
            ack_seq: 0,
            revision: host.state.selection_revision,
            message: LobbyMessage::StartMatchAck {
                session_id: new_sid,
            },
        };
        host.handle_envelope(
            g_addr,
            host.room_id,
            ack_env,
            Instant::now(),
            &summaries,
            &chars,
            &stages,
            &assists,
            &mut evs,
        );
        assert_eq!(evs.len(), 1);
        match &evs[0] {
            LobbyEvent::RematchAgreed { agreed, .. } => {
                assert_eq!(agreed.spec.session_id, new_sid);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn remote_seq_window_handles_out_of_order_and_bounded_memory() {
        let mut w = RemoteSeqWindow::default();
        assert!(!w.insert(0));
        assert!(w.insert(5));
        assert!(w.insert(3)); // out-of-order within window
        assert!(!w.insert(3)); // duplicate rejected
        assert!(!w.insert(5));
        assert!(w.insert(100)); // slides window far forward
        assert!(!w.insert(5)); // stale (> 64 behind) rejected cleanly
        for s in 101..5000 {
            assert!(w.insert(s));
        }
        assert_eq!(w.highest, 4999);
    }

    #[test]
    fn lost_post_match_resolution_and_return_to_room_recover() {
        let summaries = test_summaries();
        let chars = CharacterRegistry::from_summaries(summaries.clone());
        let stages = StageRegistry::default();
        let assists = AssistRegistry::default();

        let h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
        let h_addr = h_sock.local_addr();
        let g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
        let g_addr = g_sock.local_addr();

        let mut sync = LobbySyncState::default_room(
            0x6060,
            "Recovery Room".into(),
            2,
            8,
            "ichigo".into(),
            "naruto".into(),
            "shuangji".into(),
            None,
            None,
        );
        sync.guest_connected = true;
        sync.guest_compatible = true;

        let mut host = LanLobbyRuntime::resume_post_match(
            LanPlayerRole::Host,
            0x6060,
            g_addr,
            sync.clone(),
            false,
            Duration::from_secs(5),
            4200,
            h_sock,
        );
        let mut guest = LanLobbyRuntime::resume_post_match(
            LanPlayerRole::Guest,
            0x6060,
            h_addr,
            sync,
            false,
            Duration::from_secs(5),
            4200,
            g_sock,
        );

        // Host votes ReturnToRoom, Guest votes ReturnToRoom -> simulate Host packet to Guest dropped!
        host.submit_post_match_vote(4200, PostMatchChoice::ReturnToRoom);
        guest.submit_post_match_vote(4200, PostMatchChoice::ReturnToRoom);

        let mut host_returned = false;
        for _ in 0..10 {
            for ev in host.poll(&summaries, &chars, &stages, &assists) {
                if matches!(ev, LobbyEvent::ReturnedToRoom(_)) {
                    host_returned = true;
                }
            }
            if host_returned {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(host_returned);
        // Drop the first PostMatchResolution sitting on Guest socket!
        let _ = guest.socket.as_mut().unwrap().poll_lobby_packets();
        assert!(matches!(guest.phase, LobbyPhase::PostMatch { .. }));

        // Wait past RETRY_INTERVAL so Guest retries RematchVote; Host (already InLobby) resends ReturnToRoom!
        std::thread::sleep(Duration::from_millis(140));
        let mut guest_returned = false;
        for _ in 0..20 {
            let _ = guest.poll(&summaries, &chars, &stages, &assists);
            let _ = host.poll(&summaries, &chars, &stages, &assists);
            for ev in guest.poll(&summaries, &chars, &stages, &assists) {
                if matches!(ev, LobbyEvent::ReturnedToRoom(_)) {
                    guest_returned = true;
                }
            }
            if matches!(guest.phase, LobbyPhase::InLobby) {
                guest_returned = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(guest_returned);
    }

    #[test]
    fn dropped_start_match_ack_prevents_premature_guest_inmatch() {
        let summaries = test_summaries();
        let chars = CharacterRegistry::from_summaries(summaries.clone());
        let stages = StageRegistry::default();
        let assists = AssistRegistry::default();

        let h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
        let h_addr = h_sock.local_addr();
        let g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();

        let mut host = LanLobbyRuntime::host_new(
            h_sock,
            0x2026,
            "StartAck Audit".into(),
            2,
            8,
            false,
            Duration::from_secs(5),
            "ichigo".into(),
            "naruto".into(),
            "shuangji".into(),
            None,
            None,
        );
        let mut guest = LanLobbyRuntime::guest_connecting(g_sock, h_addr, Duration::from_secs(5));
        for _ in 0..30 {
            let _ = host.poll(&summaries, &chars, &stages, &assists);
            let _ = guest.poll(&summaries, &chars, &stages, &assists);
            if host.state.guest_connected && matches!(guest.phase, LobbyPhase::InLobby) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        host.toggle_ready();
        guest.toggle_ready();
        for _ in 0..20 {
            let _ = host.poll(&summaries, &chars, &stages, &assists);
            let _ = guest.poll(&summaries, &chars, &stages, &assists);
            if host.state.both_ready() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }

        // Send StartMatch packet directly to Guest while Host did NOT receive StartMatchAck yet:
        // Guest MUST NOT transition straight to LobbyPhase::InMatch!
        let cfg = host.state.build_match_config(&summaries).unwrap();
        let start_env = LobbyEnvelope {
            lobby_protocol_version: LOBBY_PROTOCOL_VERSION,
            build_compat: BUILD_COMPAT_ID.to_string(),
            sim_version: MATCH_STATE_VERSION,
            input_protocol_version: INPUT_PROTOCOL_VERSION,
            room_id: host.room_id,
            seq: 999,
            ack_seq: 0,
            revision: host.state.selection_revision,
            message: LobbyMessage::StartMatch {
                session_id: 77777,
                for_revision: host.state.selection_revision,
                match_config: cfg,
                input_delay: 2,
                max_prediction_window: 8,
            },
        };
        let mut g_evs = Vec::new();
        guest.handle_envelope(
            h_addr,
            host.room_id,
            start_env,
            Instant::now(),
            &summaries,
            &chars,
            &stages,
            &assists,
            &mut g_evs,
        );
        assert!(
            !matches!(guest.phase, LobbyPhase::InMatch { .. }),
            "Guest must wait for Host confirmation instead of jumping straight to InMatch when StartMatchAck could be lost"
        );
        assert!(g_evs.is_empty());
    }

    #[test]
    fn rematch_seed_matches_between_host_and_guest() {
        let summaries = test_summaries();
        let chars = CharacterRegistry::from_summaries(summaries.clone());
        let stages = StageRegistry::default();
        let assists = AssistRegistry::default();

        let h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
        let h_addr = h_sock.local_addr();
        let g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
        let g_addr = g_sock.local_addr();

        let mut sync = LobbySyncState::default_room(
            0x3030,
            "Seed Audit".into(),
            2,
            8,
            "ichigo".into(),
            "naruto".into(),
            "shuangji".into(),
            None,
            None,
        );
        sync.guest_connected = true;
        sync.guest_compatible = true;

        let mut host = LanLobbyRuntime::resume_post_match(
            LanPlayerRole::Host,
            0x3030,
            g_addr,
            sync.clone(),
            false,
            Duration::from_secs(5),
            9001,
            h_sock,
        );
        let mut guest = LanLobbyRuntime::resume_post_match(
            LanPlayerRole::Guest,
            0x3030,
            h_addr,
            sync,
            false,
            Duration::from_secs(5),
            9001,
            g_sock,
        );
        guest.submit_post_match_vote(9001, PostMatchChoice::Rematch);
        host.submit_post_match_vote(9001, PostMatchChoice::Rematch);

        let mut h_seed = None;
        let mut g_seed = None;
        for _ in 0..40 {
            for ev in host.poll(&summaries, &chars, &stages, &assists) {
                if let LobbyEvent::RematchAgreed { agreed, .. } = ev {
                    h_seed = Some(agreed.spec.match_config.seed);
                }
            }
            for ev in guest.poll(&summaries, &chars, &stages, &assists) {
                if let LobbyEvent::RematchAgreed { agreed, .. } = ev {
                    g_seed = Some(agreed.spec.match_config.seed);
                }
            }
            if h_seed.is_some() && g_seed.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            h_seed.expect("host rematch seed"),
            g_seed.expect("guest rematch seed")
        );
    }

    #[test]
    fn dropped_guest_ready_retries_until_host_reflects_state() {
        let summaries = test_summaries();
        let chars = CharacterRegistry::from_summaries(summaries.clone());
        let stages = StageRegistry::default();
        let assists = AssistRegistry::default();

        let h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
        let h_addr = h_sock.local_addr();
        let g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();

        let mut host = LanLobbyRuntime::host_new(
            h_sock,
            0x4040,
            "Retry Ready".into(),
            2,
            8,
            false,
            Duration::from_secs(5),
            "ichigo".into(),
            "naruto".into(),
            "shuangji".into(),
            None,
            None,
        );
        let mut guest = LanLobbyRuntime::guest_connecting(g_sock, h_addr, Duration::from_secs(5));
        for _ in 0..30 {
            let _ = host.poll(&summaries, &chars, &stages, &assists);
            let _ = guest.poll(&summaries, &chars, &stages, &assists);
            if host.state.guest_connected && matches!(guest.phase, LobbyPhase::InLobby) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        // Toggle ready on Guest AND immediately drain/discard the first packet before Host polls
        guest.toggle_ready();
        let _dropped = host.socket.as_mut().unwrap().poll_lobby_packets();
        assert!(!host.state.guest_ready);

        // Wait past RETRY_INTERVAL and poll both sides: Guest MUST retry ReadyState cleanly!
        std::thread::sleep(Duration::from_millis(140));
        for _ in 0..20 {
            let _ = guest.poll(&summaries, &chars, &stages, &assists);
            let _ = host.poll(&summaries, &chars, &stages, &assists);
            if host.state.guest_ready {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            host.state.guest_ready,
            "Guest ReadyState did not recover after first packet loss"
        );
    }
}
