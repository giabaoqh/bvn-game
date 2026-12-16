//! High-level GGRS SyncTest and simulated P2P session runners for verification and CLI.

use crate::assets::LoadedCharacterAssets;
use crate::assist::LoadedAssistAssets;
use crate::netcode::config::RollbackTuningConfig;
use crate::netcode::diagnostics::DesyncDiagnosticReport;
use crate::netcode::input::NetInput;
use crate::netcode::presentation::{
    inspect_entity_reconciliation, ConfirmedMatchOutcome, EntityReconciliationReport,
};
use crate::netcode::rollback::{
    BvnGgrsConfig, NetPeerId, RollbackGameHost, RollbackRoundState, RollbackSnapshot,
};
use crate::netcode::test_transport::{NetworkConditionProfile, SimulatedNetworkHub};
use crate::simulation::MatchSimState;
use ggrs::{DesyncDetection, GgrsError, GgrsEvent, PlayerType, SessionBuilder, SessionState};

#[derive(Clone, Debug)]
pub struct SyncTestReport {
    pub frames_run: u32,
    pub check_distance: usize,
    pub final_sim_hash: u64,
    pub final_checksum: u128,
    pub rollback_count: u64,
    pub max_rollback_distance: u32,
    pub avg_step_us: u64,
    pub peak_resim_us: u64,
    pub snapshot_bytes_est: usize,
    pub snapshot_struct_bytes: usize,
    pub snapshot_heap_est_bytes: usize,
    pub snapshot_serialized_json_bytes: usize,
    pub entity_report: EntityReconciliationReport,
}

#[derive(Clone, Debug)]
pub struct P2pSimulatedReport {
    pub profile_name: &'static str,
    pub frames_run: u32,
    pub p1_final_hash: u64,
    pub p2_final_hash: u64,
    pub p1_rollbacks: u64,
    pub p2_rollbacks: u64,
    pub p1_max_rollback: u32,
    pub p2_max_rollback: u32,
    pub desync_reports: Vec<DesyncDiagnosticReport>,
    pub prediction_limit_hits: u32,
    pub packets_sent: u64,
    pub packets_dropped: u64,
    pub packets_reordered: u64,
    pub packets_duplicated: u64,
    pub p1_confirmed_frame: i32,
    pub p2_confirmed_frame: i32,
    pub p1_confirmed_outcome: ConfirmedMatchOutcome,
    pub p2_confirmed_outcome: ConfirmedMatchOutcome,
}

/// Estimate dynamic heap allocations (in bytes) owned by a [`RollbackSnapshot`],
/// covering `Vec` capacities, `String` buffers, and `BTreeMap` override nodes.
pub fn estimate_snapshot_heap_bytes(snap: &RollbackSnapshot) -> usize {
    let opt_str_cap = |o: &Option<String>| o.as_ref().map_or(0, |s| s.capacity());
    let sim = &snap.sim;

    let stage_heap = sim.stage.stage_id.capacity()
        + sim.stage.floors.capacity() * std::mem::size_of::<crate::simulation::StageFloorFp>();

    let projectiles_heap = sim.projectiles.capacity()
        * std::mem::size_of::<crate::simulation::SkillEntityState>()
        + sim
            .projectiles
            .iter()
            .map(|p| {
                p.projectile_id.capacity()
                    + opt_str_cap(&p.hit_target_checker)
                    + opt_str_cap(&p.hit_target_action)
                    + opt_str_cap(&p.touch_floor_action)
            })
            .sum::<usize>();

    let assists_heap = sim.assists.capacity()
        * std::mem::size_of::<crate::simulation::AssistEntityState>()
        + sim
            .assists
            .iter()
            .map(|a| {
                a.assist_id.capacity()
                    + opt_str_cap(&a.hit_target_checker)
                    + opt_str_cap(&a.hit_target_action)
                    + a.hit_records.capacity()
                        * std::mem::size_of::<crate::simulation::AssistHitRecord>()
                    + a.hit_records
                        .iter()
                        .map(|r| r.hit_vo_id.capacity())
                        .sum::<usize>()
            })
            .sum::<usize>();

    let audio_heap = sim.tick_audio_events.capacity()
        * std::mem::size_of::<crate::simulation::AudioCueEvent>()
        + sim
            .tick_audio_events
            .iter()
            .map(|e| e.sound_key.capacity())
            .sum::<usize>();

    let fighters_heap: usize = sim
        .fighters
        .iter()
        .map(|f| {
            let cw = &f.cancel_windows;
            let cw_str = opt_str_cap(&cw.attack)
                + opt_str_cap(&cw.skill1)
                + opt_str_cap(&cw.skill2)
                + opt_str_cap(&cw.catch1)
                + opt_str_cap(&cw.catch2)
                + opt_str_cap(&cw.bisha)
                + opt_str_cap(&cw.bisha_up)
                + opt_str_cap(&cw.bisha_super)
                + cw.bisha_air.as_ref().map_or(0, |(s, _)| s.capacity())
                + opt_str_cap(&cw.attack_air)
                + opt_str_cap(&cw.skill_air);
            let f_str = opt_str_cap(&f.assist_id)
                + opt_str_cap(&f.active_skill_id)
                + opt_str_cap(&f.last_hurt_hit_id)
                + opt_str_cap(&f.last_defense_hit_id)
                + opt_str_cap(&f.hit_target_checker)
                + opt_str_cap(&f.hit_target_action)
                + opt_str_cap(&f.touch_floor_action)
                + opt_str_cap(&f.hurt_action)
                + f.move_target
                    .as_ref()
                    .map_or(0, |m| opt_str_cap(&m.follow_mc));
            let nested_heap = f.nested_children.capacity()
                * std::mem::size_of::<crate::simulation::NestedChildRuntimeState>();
            let overrides_heap: usize = f.hit_vo_overrides.keys().map(|k| k.capacity() + 64).sum();
            let vars_heap: usize = f.timeline_vars.keys().map(|k| k.capacity() + 32).sum();
            let aliases_heap: usize = f.attacker_aliases.keys().map(|k| k.capacity() + 32).sum();
            cw_str + f_str + nested_heap + overrides_heap + vars_heap + aliases_heap
        })
        .sum();

    opt_str_cap(&sim.freeze_face_id)
        + stage_heap
        + projectiles_heap
        + assists_heap
        + audio_heap
        + fighters_heap
}

/// Run a deterministic `ggrs::SyncTestSession` over `frames` ticks with forced rollback distance `check_distance`.
pub fn run_synctest_scenario(
    initial_sim: MatchSimState,
    round_state: RollbackRoundState,
    tuning: &RollbackTuningConfig,
    inputs: &[[NetInput; 2]],
    variants: &[LoadedCharacterAssets],
    assists: &[LoadedAssistAssets],
) -> Result<SyncTestReport, String> {
    tuning.validate()?;

    let mut session = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .map_err(|e| format!("with_num_players failed: {e}"))?
        .with_fps(tuning.fps)
        .map_err(|e| format!("with_fps failed: {e}"))?
        .with_input_delay(tuning.input_delay)
        .with_max_prediction_window(tuning.max_prediction_window)
        .with_check_distance(tuning.check_distance)
        .add_player(PlayerType::Local, 0)
        .map_err(|e| format!("add_player 0 failed: {e}"))?
        .add_player(PlayerType::Local, 1)
        .map_err(|e| format!("add_player 1 failed: {e}"))?
        .start_synctest_session()
        .map_err(|e| format!("start_synctest_session failed: {e}"))?;

    let mut host = RollbackGameHost::new(RollbackSnapshot::new(initial_sim, round_state));
    let mut total_step_us: u64 = 0;

    for pair in inputs {
        session
            .add_local_input(0, pair[0])
            .map_err(|e| format!("add_local_input 0 failed: {e}"))?;
        session
            .add_local_input(1, pair[1])
            .map_err(|e| format!("add_local_input 1 failed: {e}"))?;
        let reqs = session
            .advance_frame()
            .map_err(|e| format!("synctest advance_frame failed: {e}"))?;
        host.process_requests(reqs, variants, assists);
        total_step_us += host.last_step_us;
    }

    let frames_run = inputs.len() as u32;
    let avg_step_us = if frames_run > 0 {
        total_step_us / frames_run as u64
    } else {
        0
    };
    let entity_report = inspect_entity_reconciliation(&host.snapshot.sim);
    let snapshot_struct_bytes = std::mem::size_of::<RollbackSnapshot>();
    let snapshot_bytes_est = snapshot_struct_bytes
        + host.snapshot.sim.projectiles.len()
            * std::mem::size_of::<crate::simulation::SkillEntityState>()
        + host.snapshot.sim.assists.len()
            * std::mem::size_of::<crate::simulation::AssistEntityState>();
    let snapshot_heap_est_bytes = estimate_snapshot_heap_bytes(&host.snapshot);
    let snapshot_serialized_json_bytes = serde_json::to_string(&host.snapshot.sim)
        .map(|s| s.len())
        .unwrap_or(0);

    Ok(SyncTestReport {
        frames_run,
        check_distance: tuning.check_distance,
        final_sim_hash: host.snapshot.sim.state_hash(),
        final_checksum: host.last_checksum,
        rollback_count: host.rollback_count,
        max_rollback_distance: host.max_rollback_distance,
        avg_step_us,
        peak_resim_us: host.peak_resim_us,
        snapshot_bytes_est,
        snapshot_struct_bytes,
        snapshot_heap_est_bytes,
        snapshot_serialized_json_bytes,
        entity_report,
    })
}

#[allow(clippy::too_many_arguments)]
fn step_simulated_peer(
    session: &mut ggrs::P2PSession<BvnGgrsConfig>,
    player_handle: usize,
    input: NetInput,
    host: &mut RollbackGameHost,
    out: &mut ConfirmedMatchOutcome,
    variants: &[LoadedCharacterAssets],
    assists: &[LoadedAssistAssets],
    prediction_limit_hits: &mut u32,
) -> Result<bool, String> {
    let frame_before = session.current_frame();
    session
        .add_local_input(player_handle, input)
        .map_err(|e| format!("s{} add_local_input: {e}", player_handle + 1))?;
    match session.advance_frame() {
        Ok(reqs) => {
            host.confirmed_frame = session.confirmed_frame();
            host.process_requests(reqs, variants, assists);
            out.update_if_confirmed(host.current_frame, host.confirmed_frame, &host.snapshot);
            if session.current_frame() > frame_before {
                Ok(true)
            } else {
                *prediction_limit_hits += 1;
                std::thread::sleep(std::time::Duration::from_millis(2));
                Ok(false)
            }
        }
        Err(GgrsError::PredictionThreshold) => {
            *prediction_limit_hits += 1;
            std::thread::sleep(std::time::Duration::from_millis(2));
            Ok(false)
        }
        Err(e) => Err(format!("s{} advance_frame: {e}", player_handle + 1)),
    }
}

/// Run two `ggrs::P2PSession` instances over a simulated in-memory network hub.
#[allow(clippy::too_many_arguments)]
pub fn run_p2p_simulated_pair(
    initial_sim: MatchSimState,
    round_state: RollbackRoundState,
    tuning: &RollbackTuningConfig,
    profile: NetworkConditionProfile,
    inputs: &[[NetInput; 2]],
    variants: &[LoadedCharacterAssets],
    assists: &[LoadedAssistAssets],
    inject_desync_on_p2_frame: Option<i32>,
) -> Result<P2pSimulatedReport, String> {
    tuning.validate()?;

    let hub = SimulatedNetworkHub::new(profile, 0x5a00_0000_0000_0001);
    let p1_addr = NetPeerId(0);
    let p2_addr = NetPeerId(1);

    let mut s1 = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .map_err(|e| format!("s1 num_players: {e}"))?
        .with_fps(tuning.fps)
        .map_err(|e| format!("s1 fps: {e}"))?
        .with_input_delay(tuning.input_delay)
        .with_max_prediction_window(tuning.max_prediction_window)
        .with_desync_detection_mode(DesyncDetection::On {
            interval: tuning.desync_detection_interval,
        })
        .with_max_frames_behind(tuning.max_frames_behind)
        .map_err(|e| format!("s1 max_frames_behind: {e}"))?
        .with_catchup_speed(tuning.catchup_speed)
        .map_err(|e| format!("s1 catchup_speed: {e}"))?
        .add_player(PlayerType::Local, 0)
        .map_err(|e| format!("s1 p0: {e}"))?
        .add_player(PlayerType::Remote(p2_addr), 1)
        .map_err(|e| format!("s1 p1: {e}"))?
        .start_p2p_session(hub.socket_for(p1_addr))
        .map_err(|e| format!("s1 start: {e}"))?;

    let mut s2 = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .map_err(|e| format!("s2 num_players: {e}"))?
        .with_fps(tuning.fps)
        .map_err(|e| format!("s2 fps: {e}"))?
        .with_input_delay(tuning.input_delay)
        .with_max_prediction_window(tuning.max_prediction_window)
        .with_desync_detection_mode(DesyncDetection::On {
            interval: tuning.desync_detection_interval,
        })
        .with_max_frames_behind(tuning.max_frames_behind)
        .map_err(|e| format!("s2 max_frames_behind: {e}"))?
        .with_catchup_speed(tuning.catchup_speed)
        .map_err(|e| format!("s2 catchup_speed: {e}"))?
        .add_player(PlayerType::Remote(p1_addr), 0)
        .map_err(|e| format!("s2 p0: {e}"))?
        .add_player(PlayerType::Local, 1)
        .map_err(|e| format!("s2 p1: {e}"))?
        .start_p2p_session(hub.socket_for(p2_addr))
        .map_err(|e| format!("s2 start: {e}"))?;

    // Handshake synchronization phase (real-time sleep allows GGRS SyncRequest retry timers to fire on packet loss)
    for _ in 0..200 {
        hub.advance_ms(25);
        s1.poll_remote_clients();
        s2.poll_remote_clients();
        if s1.current_state() == SessionState::Running
            && s2.current_state() == SessionState::Running
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if s1.current_state() != SessionState::Running || s2.current_state() != SessionState::Running {
        return Err("simulated P2P peers failed to synchronize".to_string());
    }

    let target_confirmed = inputs.len() as i32 - 1;
    let mut host1 = RollbackGameHost::new(RollbackSnapshot::new(
        initial_sim.clone(),
        round_state.clone(),
    ));
    let mut host2 = RollbackGameHost::new(RollbackSnapshot::new(initial_sim, round_state));
    host1.target_frame = Some(target_confirmed);
    host2.target_frame = Some(target_confirmed);
    host2.inject_desync_at_frame = inject_desync_on_p2_frame;

    let mut out1 = ConfirmedMatchOutcome::default();
    let mut out2 = ConfirmedMatchOutcome::default();
    let mut desync_reports = Vec::new();
    let mut prediction_limit_hits = 0u32;

    let mut idx1 = 0usize;
    let mut idx2 = 0usize;
    let mut guard_iters = 0usize;
    let max_iters = inputs.len() * 6 + 600;

    while (idx1 < inputs.len() || idx2 < inputs.len()) && guard_iters < max_iters {
        guard_iters += 1;
        hub.advance_ms(16);
        s1.poll_remote_clients();
        s2.poll_remote_clients();

        if idx1 < inputs.len()
            && step_simulated_peer(
                &mut s1,
                0,
                inputs[idx1][0],
                &mut host1,
                &mut out1,
                variants,
                assists,
                &mut prediction_limit_hits,
            )?
        {
            idx1 += 1;
        }

        if idx2 < inputs.len()
            && step_simulated_peer(
                &mut s2,
                1,
                inputs[idx2][1],
                &mut host2,
                &mut out2,
                variants,
                assists,
                &mut prediction_limit_hits,
            )?
        {
            idx2 += 1;
        }

        for ev in s1.events() {
            if let GgrsEvent::DesyncDetected {
                frame,
                local_checksum,
                remote_checksum,
                ..
            } = ev
            {
                desync_reports.push(DesyncDiagnosticReport::from_host(
                    &host1,
                    frame,
                    local_checksum,
                    remote_checksum,
                ));
            }
        }
        for ev in s2.events() {
            if let GgrsEvent::DesyncDetected {
                frame,
                local_checksum,
                remote_checksum,
                ..
            } = ev
            {
                desync_reports.push(DesyncDiagnosticReport::from_host(
                    &host2,
                    frame,
                    local_checksum,
                    remote_checksum,
                ));
            }
        }
    }

    // Settle remaining in-flight packets so both peers confirm all scripted frames.
    for _ in 0..400 {
        if s1.confirmed_frame() >= target_confirmed && s2.confirmed_frame() >= target_confirmed {
            break;
        }
        hub.advance_ms(16);
        s1.poll_remote_clients();
        s2.poll_remote_clients();

        let _ = s1.add_local_input(0, NetInput::default());
        if let Ok(reqs) = s1.advance_frame() {
            host1.confirmed_frame = s1.confirmed_frame();
            host1.process_requests(reqs, variants, assists);
            out1.update_if_confirmed(host1.current_frame, host1.confirmed_frame, &host1.snapshot);
        }
        let _ = s2.add_local_input(1, NetInput::default());
        if let Ok(reqs) = s2.advance_frame() {
            host2.confirmed_frame = s2.confirmed_frame();
            host2.process_requests(reqs, variants, assists);
            out2.update_if_confirmed(host2.current_frame, host2.confirmed_frame, &host2.snapshot);
        }
        for ev in s1.events() {
            if let GgrsEvent::DesyncDetected {
                frame,
                local_checksum,
                remote_checksum,
                ..
            } = ev
            {
                desync_reports.push(DesyncDiagnosticReport::from_host(
                    &host1,
                    frame,
                    local_checksum,
                    remote_checksum,
                ));
            }
        }
        for ev in s2.events() {
            if let GgrsEvent::DesyncDetected {
                frame,
                local_checksum,
                remote_checksum,
                ..
            } = ev
            {
                desync_reports.push(DesyncDiagnosticReport::from_host(
                    &host2,
                    frame,
                    local_checksum,
                    remote_checksum,
                ));
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }

    let (packets_sent, packets_dropped, packets_reordered, packets_duplicated) = hub.stats_full();
    Ok(P2pSimulatedReport {
        profile_name: profile.name,
        frames_run: idx1.min(idx2) as u32,
        p1_final_hash: host1
            .target_frame_hash
            .unwrap_or_else(|| host1.snapshot.sim.state_hash()),
        p2_final_hash: host2
            .target_frame_hash
            .unwrap_or_else(|| host2.snapshot.sim.state_hash()),
        p1_rollbacks: host1.rollback_count,
        p2_rollbacks: host2.rollback_count,
        p1_max_rollback: host1.max_rollback_distance,
        p2_max_rollback: host2.max_rollback_distance,
        desync_reports,
        prediction_limit_hits,
        packets_sent,
        packets_dropped,
        packets_reordered,
        packets_duplicated,
        p1_confirmed_frame: s1.confirmed_frame(),
        p2_confirmed_frame: s2.confirmed_frame(),
        p1_confirmed_outcome: out1,
        p2_confirmed_outcome: out2,
    })
}
