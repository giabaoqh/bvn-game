//! Real GGRS `P2PSession` driver over IPv4 UDP sockets for LAN multiplayer.

use crate::assets::LoadedCharacterAssets;
use crate::assist::LoadedAssistAssets;
use crate::netcode::config::RollbackTuningConfig;
use crate::netcode::diagnostics::DesyncDiagnosticReport;
use crate::netcode::input::{
    NetInput, BTN_ASSIST, BTN_ATTACK, BTN_BISHA, BTN_DASH, BTN_DOWN, BTN_JUMP, BTN_LEFT, BTN_RIGHT,
    BTN_SKILL, BTN_UP, BTN_WANKAI,
};
use crate::netcode::presentation::{
    inspect_entity_reconciliation, AudioRollbackPolicy, ConfirmedMatchOutcome,
    EntityReconciliationReport, RollbackAudioReconciler,
};
use crate::netcode::rollback::{RollbackGameHost, RollbackRoundState, RollbackSnapshot};
use crate::netcode::udp_transport::LanUdpSocket;
use crate::simulation::MatchSimState;
use ggrs::{
    Config, DesyncDetection, GgrsError, GgrsEvent, P2PSession, PlayerHandle, PlayerType,
    PredictRepeatLast, SessionBuilder, SessionState,
};
use std::net::SocketAddr;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BvnLanGgrsConfig;

/// Internet P2P reuses the exact same deterministic `NetInput`, `PredictRepeatLast`, and `RollbackSnapshot`,
/// pairing with `SecurePeerTransport` / `BoxedGameplaySocket` over validated IPv4 `SocketAddr` endpoints.
pub type BvnInternetGgrsConfig = BvnLanGgrsConfig;

impl Config for BvnLanGgrsConfig {
    type Input = NetInput;
    type InputPredictor = PredictRepeatLast;
    type State = RollbackSnapshot;
    type Address = SocketAddr;
}

/// Player role mapping: Host always owns handle 0 (P1), Guest always owns handle 1 (P2).
/// Both peers simulate the exact same `MatchConfig` order without swapping P1/P2.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LanPlayerRole {
    Host,
    Guest,
}

impl LanPlayerRole {
    pub const fn local_handle(self) -> PlayerHandle {
        match self {
            Self::Host => 0,
            Self::Guest => 1,
        }
    }

    pub const fn remote_handle(self) -> PlayerHandle {
        match self {
            Self::Host => 1,
            Self::Guest => 0,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Host => "Host(P1)",
            Self::Guest => "Guest(P2)",
        }
    }
}

/// Deterministic two-player test input script shared between LAN and Internet CLI harnesses.
pub fn scripted_net_inputs(role: LanPlayerRole, frames: usize) -> Vec<NetInput> {
    let mut out = Vec::with_capacity(frames);
    for t in 0..frames {
        let mut bits = 0u16;
        match role {
            LanPlayerRole::Host => match t % 180 {
                0..=24 => bits |= BTN_RIGHT,
                25..=32 => bits |= BTN_ATTACK,
                40..=45 => bits |= BTN_SKILL,
                60..=64 => bits |= BTN_DASH | BTN_RIGHT,
                80..=85 => bits |= BTN_JUMP | BTN_ATTACK,
                100..=104 => bits |= BTN_ASSIST,
                120..=125 => bits |= BTN_BISHA,
                150..=154 => bits |= BTN_WANKAI,
                _ => {}
            },
            LanPlayerRole::Guest => match (t + 45) % 160 {
                0..=20 => bits |= BTN_LEFT,
                21..=28 => bits |= BTN_ATTACK,
                45..=50 => bits |= BTN_SKILL,
                70..=75 => bits |= BTN_ASSIST,
                95..=100 => bits |= BTN_BISHA,
                _ => {}
            },
        }
        out.push(NetInput::from_bits(bits));
    }
    out
}

/// Deterministic two-player test input script exercising Susanoo internal stance switching
/// (`BTN_DOWN | BTN_SKILL` -> stance 3, `BTN_DASH` -> return to base stance 2, `BTN_UP | BTN_BISHA`).
pub fn scripted_stance_net_inputs(role: LanPlayerRole, frames: usize) -> Vec<NetInput> {
    let mut out = Vec::with_capacity(frames);
    for t in 0..frames {
        let mut bits = 0u16;
        match role {
            LanPlayerRole::Host => match t % 150 {
                0..=14 => bits |= BTN_RIGHT,
                18..=22 => bits |= BTN_DOWN | BTN_SKILL,
                40..=44 => bits |= BTN_ATTACK,
                60..=64 => bits |= BTN_DOWN | BTN_ATTACK,
                80..=82 => bits |= BTN_DASH,
                100..=104 => bits |= BTN_UP | BTN_BISHA,
                120..=124 => bits |= BTN_ASSIST,
                _ => {}
            },
            LanPlayerRole::Guest => match (t + 25) % 140 {
                0..=14 => bits |= BTN_LEFT,
                18..=22 => bits |= BTN_DOWN | BTN_SKILL,
                45..=50 => bits |= BTN_SKILL,
                70..=72 => bits |= BTN_DASH,
                95..=100 => bits |= BTN_JUMP | BTN_ATTACK,
                115..=119 => bits |= BTN_ASSIST,
                _ => {}
            },
        }
        out.push(NetInput::from_bits(bits));
    }
    out
}

pub fn scripted_net_inputs_named(
    role: LanPlayerRole,
    frames: usize,
    script: Option<&str>,
) -> Vec<NetInput> {
    match script {
        Some("stance") => scripted_stance_net_inputs(role, frames),
        _ => scripted_net_inputs(role, frames),
    }
}

/// Real network & rollback telemetry sourced directly from GGRS `P2PSession`.
/// `rtt_ms` is round-trip time in milliseconds (never one-way latency), and is
/// `None` ("N/A") until GGRS accumulates 1 second of samples.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanNetworkStatsSnapshot {
    pub session_state: String,
    pub local_frame: i32,
    pub confirmed_frame: i32,
    pub predicted_frames: i32,
    pub rtt_ms: Option<u128>,
    pub local_frames_behind: Option<i32>,
    pub remote_frames_behind: Option<i32>,
    pub send_queue_len: Option<usize>,
    pub rollback_count: u64,
    pub max_rollback_distance: u32,
    pub desync_count: u64,
}

impl LanNetworkStatsSnapshot {
    pub fn rtt_display(&self) -> String {
        match self.rtt_ms {
            Some(ms) => format!("{ms}ms RTT"),
            None => "N/A".to_string(),
        }
    }
}

pub fn build_lan_p2p_session(
    role: LanPlayerRole,
    peer_addr: SocketAddr,
    socket: LanUdpSocket,
    tuning: &RollbackTuningConfig,
    disconnect_timeout: Duration,
) -> Result<P2PSession<BvnLanGgrsConfig>, String> {
    build_p2p_session_with_socket(role, peer_addr, socket, tuning, disconnect_timeout)
}

pub fn build_p2p_session_with_socket<S>(
    role: LanPlayerRole,
    peer_addr: SocketAddr,
    socket: S,
    tuning: &RollbackTuningConfig,
    disconnect_timeout: Duration,
) -> Result<P2PSession<BvnLanGgrsConfig>, String>
where
    S: ggrs::NonBlockingSocket<SocketAddr> + 'static,
{
    tuning.validate()?;
    let mut builder = SessionBuilder::<BvnLanGgrsConfig>::new()
        .with_num_players(2)
        .map_err(|e| format!("with_num_players: {e}"))?
        .with_fps(tuning.fps)
        .map_err(|e| format!("with_fps: {e}"))?
        .with_input_delay(tuning.input_delay)
        .with_max_prediction_window(tuning.max_prediction_window)
        .with_desync_detection_mode(DesyncDetection::On {
            interval: tuning.desync_detection_interval,
        })
        .with_disconnect_timeout(disconnect_timeout)
        .with_disconnect_notify_delay(Duration::from_millis(800))
        .with_max_frames_behind(tuning.max_frames_behind)
        .map_err(|e| format!("with_max_frames_behind: {e}"))?
        .with_catchup_speed(tuning.catchup_speed)
        .map_err(|e| format!("with_catchup_speed: {e}"))?;

    builder = match role {
        LanPlayerRole::Host => builder
            .add_player(PlayerType::Local, 0)
            .map_err(|e| format!("add local P1: {e}"))?
            .add_player(PlayerType::Remote(peer_addr), 1)
            .map_err(|e| format!("add remote P2: {e}"))?,
        LanPlayerRole::Guest => builder
            .add_player(PlayerType::Remote(peer_addr), 0)
            .map_err(|e| format!("add remote P1: {e}"))?
            .add_player(PlayerType::Local, 1)
            .map_err(|e| format!("add local P2: {e}"))?,
    };

    builder
        .start_p2p_session(socket)
        .map_err(|e| format!("start_p2p_session: {e}"))
}

/// Non-blocking GGRS `P2PSession` driver for LAN matches.
pub struct LanP2pDriver {
    pub session: P2PSession<BvnLanGgrsConfig>,
    pub host: RollbackGameHost,
    pub role: LanPlayerRole,
    pub tuning: RollbackTuningConfig,
    pub audio_reconciler: RollbackAudioReconciler,
    pub confirmed_outcome: ConfirmedMatchOutcome,
    pub desync_reports: Vec<DesyncDiagnosticReport>,
    pub wait_recommend_skips: u32,
    pub network_interrupted: bool,
    pub disconnected: bool,
    pub prediction_threshold_hits: u32,
    pub stats: LanNetworkStatsSnapshot,
    pub last_audible_events: Vec<crate::simulation::AudioCueEvent>,
}

impl LanP2pDriver {
    pub fn new(
        session: P2PSession<BvnLanGgrsConfig>,
        initial_sim: MatchSimState,
        round_state: RollbackRoundState,
        role: LanPlayerRole,
        tuning: RollbackTuningConfig,
    ) -> Self {
        let mut host = RollbackGameHost::new(RollbackSnapshot::new(initial_sim, round_state));
        host.diag_role_label = role.label().to_string();
        Self {
            session,
            host,
            role,
            tuning,
            audio_reconciler: RollbackAudioReconciler::new(
                AudioRollbackPolicy::PredictWithResimSuppression,
            ),
            confirmed_outcome: ConfirmedMatchOutcome::default(),
            desync_reports: Vec::new(),
            wait_recommend_skips: 0,
            network_interrupted: false,
            disconnected: false,
            prediction_threshold_hits: 0,
            stats: LanNetworkStatsSnapshot::default(),
            last_audible_events: Vec::new(),
        }
    }

    pub fn poll_network_and_events(&mut self) {
        self.session.poll_remote_clients();
        let events: Vec<GgrsEvent<BvnLanGgrsConfig>> = self.session.events().collect();
        for ev in events {
            match ev {
                GgrsEvent::Synchronizing { .. } => {}
                GgrsEvent::Synchronized { .. } => {
                    self.network_interrupted = false;
                }
                GgrsEvent::WaitRecommendation { skip_frames } => {
                    self.wait_recommend_skips = self.wait_recommend_skips.max(skip_frames);
                    if self.host.enable_diagnostics {
                        self.host.diag_records.push(
                            crate::netcode::diagnostics::FrameDiagnosticRecord {
                                role: self.role.label().to_string(),
                                session_current_frame: self.session.current_frame(),
                                confirmed_frame: self.session.confirmed_frame(),
                                host_frame: self.host.current_frame,
                                sim_tick: self.host.snapshot.sim.tick,
                                request_type: "WaitRecommendation".to_string(),
                                request_frame: Some(skip_frames as i32),
                                local_submit_idx: None,
                                p1_input_bits: None,
                                p2_input_bits: None,
                                p1_status: None,
                                p2_status: None,
                                prev_buttons: self.host.snapshot.prev_buttons,
                                rollback_from: None,
                                rollback_to: None,
                                hash_before: format!(
                                    "{:#018x}",
                                    self.host.snapshot.sim.state_hash()
                                ),
                                hash_after: format!(
                                    "{:#018x}",
                                    self.host.snapshot.sim.state_hash()
                                ),
                                checksum_after: format!("{:#034x}", self.host.last_checksum),
                                round_number: self.host.snapshot.round_state.round_number,
                                next_entity_id: self.host.snapshot.sim.next_entity_id,
                            },
                        );
                    }
                }
                GgrsEvent::NetworkInterrupted { .. } => {
                    self.network_interrupted = true;
                }
                GgrsEvent::NetworkResumed { .. } => {
                    self.network_interrupted = false;
                }
                GgrsEvent::Disconnected { .. } => {
                    self.disconnected = true;
                }
                GgrsEvent::DesyncDetected {
                    frame,
                    local_checksum,
                    remote_checksum,
                    ..
                } => {
                    self.desync_reports.push(DesyncDiagnosticReport::from_host(
                        &self.host,
                        frame,
                        local_checksum,
                        remote_checksum,
                    ));
                }
            }
        }
        self.refresh_stats();
    }

    /// Try to advance one frame if synchronized and not stalled by `WaitRecommendation`
    /// or `PredictionThreshold`. Returns `Ok(true)` if a frame advanced, `Ok(false)` if stalled.
    pub fn try_advance_frame(
        &mut self,
        local_input: NetInput,
        variants: &[LoadedCharacterAssets],
        assists: &[LoadedAssistAssets],
    ) -> Result<bool, String> {
        self.poll_network_and_events();
        if self.session.current_state() != SessionState::Running || self.disconnected {
            return Ok(false);
        }
        if self.wait_recommend_skips > 0 {
            self.wait_recommend_skips -= 1;
            return Ok(false);
        }
        self.session
            .add_local_input(self.role.local_handle(), local_input)
            .map_err(|e| format!("add_local_input: {e}"))?;

        let frame_before = self.session.current_frame();
        match self.session.advance_frame() {
            Ok(reqs) => {
                self.host.confirmed_frame = self.session.confirmed_frame();
                self.host.process_requests(reqs, variants, assists);
                let advanced = self.session.current_frame() > frame_before;
                if !advanced {
                    self.prediction_threshold_hits += 1;
                }
                self.last_audible_events = self.audio_reconciler.collect_audible_events(
                    &self.host.tagged_audio_events,
                    self.host.confirmed_frame,
                );
                self.confirmed_outcome.update_if_confirmed(
                    self.host.current_frame,
                    self.host.confirmed_frame,
                    &self.host.snapshot,
                );
                self.refresh_stats();
                Ok(advanced)
            }
            Err(GgrsError::PredictionThreshold) => {
                self.prediction_threshold_hits += 1;
                self.refresh_stats();
                Ok(false)
            }
            Err(e) => Err(format!("advance_frame: {e}")),
        }
    }

    fn refresh_stats(&mut self) {
        let state_str = match self.session.current_state() {
            SessionState::Synchronizing => "Synchronizing",
            SessionState::Running => "Running",
        }
        .to_string();
        let net = self.session.network_stats(self.role.remote_handle()).ok();
        let local_frame = self.session.current_frame();
        let confirmed_frame = self.session.confirmed_frame();
        self.stats = LanNetworkStatsSnapshot {
            session_state: state_str,
            local_frame,
            confirmed_frame,
            predicted_frames: (local_frame - confirmed_frame).max(0),
            rtt_ms: net.map(|n| n.ping),
            local_frames_behind: net.map(|n| n.local_frames_behind),
            remote_frames_behind: net.map(|n| n.remote_frames_behind),
            send_queue_len: net.map(|n| n.send_queue_len),
            rollback_count: self.host.rollback_count,
            max_rollback_distance: self.host.max_rollback_distance,
            desync_count: self.desync_reports.len() as u64,
        };
    }
}

#[derive(Clone, Debug)]
pub struct LanMatchReport {
    pub role: LanPlayerRole,
    pub frames_advanced: u32,
    pub confirmed_frame: i32,
    pub target_frame: i32,
    pub target_frame_hash: u64,
    pub final_sim_hash: u64,
    pub rollback_count: u64,
    pub max_rollback_distance: u32,
    pub desync_count: u64,
    pub prediction_threshold_hits: u32,
    pub disconnected: bool,
    pub stats: LanNetworkStatsSnapshot,
    pub entity_report: EntityReconciliationReport,
    pub p1_stance3_ticks: u32,
    pub p2_stance3_ticks: u32,
    pub diag_records: Vec<crate::netcode::diagnostics::FrameDiagnosticRecord>,
}

/// Run a real 60 Hz headless LAN match over UDP sockets for `inputs.len()` frames
/// plus a brief confirmation settle window so both peers confirm `target_frame`.
#[allow(clippy::too_many_arguments)]
pub fn run_lan_headless_match(
    mut driver: LanP2pDriver,
    inputs: &[NetInput],
    variants: &[LoadedCharacterAssets],
    assists: &[LoadedAssistAssets],
    sync_timeout: Duration,
    match_timeout: Duration,
) -> Result<LanMatchReport, String> {
    let target_frame = inputs.len() as i32 - 1;
    driver.host.target_frame = Some(target_frame);

    let sync_start = Instant::now();
    while driver.session.current_state() != SessionState::Running {
        if sync_start.elapsed() >= sync_timeout {
            return Err("timed out waiting for GGRS P2PSession synchronization".to_string());
        }
        driver.poll_network_and_events();
        if driver.disconnected {
            return Err("peer disconnected during GGRS synchronization".to_string());
        }
        std::thread::sleep(Duration::from_millis(4));
    }

    let match_start = Instant::now();
    let tick_dur = Duration::from_nanos(1_000_000_000 / driver.tuning.fps as u64);
    let mut next_tick = Instant::now();
    let mut idx = 0usize;
    let mut p1_stance3_ticks = 0u32;
    let mut p2_stance3_ticks = 0u32;

    while idx < inputs.len()
        || driver.session.confirmed_frame() < target_frame
        || driver.host.current_frame <= target_frame
    {
        if match_start.elapsed() >= match_timeout {
            return Err(format!(
                "LAN match timed out at idx={idx}/{} confirmed={}/{}",
                inputs.len(),
                driver.session.confirmed_frame(),
                target_frame
            ));
        }
        if driver.disconnected {
            break;
        }
        let inp = if idx < inputs.len() {
            inputs[idx]
        } else {
            NetInput::default()
        };
        if driver.try_advance_frame(inp, variants, assists)? && idx < inputs.len() {
            idx += 1;
            if driver.host.snapshot.sim.fighters[0].active_stance_frame == 3 {
                p1_stance3_ticks = p1_stance3_ticks.saturating_add(1);
            }
            if driver.host.snapshot.sim.fighters[1].active_stance_frame == 3 {
                p2_stance3_ticks = p2_stance3_ticks.saturating_add(1);
            }
        }
        next_tick += tick_dur;
        let now = Instant::now();
        if next_tick > now {
            std::thread::sleep(next_tick - now);
        } else {
            // Avoid tight spin when catching up
            std::thread::sleep(Duration::from_millis(1));
            next_tick = Instant::now();
        }
    }

    // Brief post-confirm drain so peer receives final input/checksum packets cleanly
    for _ in 0..8 {
        driver.poll_network_and_events();
        if driver.disconnected {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    let target_frame_hash = driver.host.target_frame_hash.ok_or_else(|| {
        format!(
            "target_frame {target_frame} was not simulated on confirmed timeline (host_frame={})",
            driver.host.current_frame
        )
    })?;
    let entity_report = inspect_entity_reconciliation(&driver.host.snapshot.sim);
    Ok(LanMatchReport {
        role: driver.role,
        frames_advanced: idx as u32,
        confirmed_frame: driver.session.confirmed_frame(),
        target_frame,
        target_frame_hash,
        final_sim_hash: driver.host.snapshot.sim.state_hash(),
        rollback_count: driver.host.rollback_count,
        max_rollback_distance: driver.host.max_rollback_distance,
        desync_count: driver.desync_reports.len() as u64,
        prediction_threshold_hits: driver.prediction_threshold_hits,
        disconnected: driver.disconnected,
        stats: driver.stats,
        entity_report,
        p1_stance3_ticks,
        p2_stance3_ticks,
        diag_records: driver.host.diag_records,
    })
}
