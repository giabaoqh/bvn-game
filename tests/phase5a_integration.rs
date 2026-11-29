//! Phase 5A integration tests: NetInput, GGRS SyncTest, simulated P2P, audio/entity reconciliation,
//! intentional desync detection, prediction exhaustion, and performance measurements.

use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::input::{
    NetInput, BTN_ASSIST, BTN_ATTACK, BTN_BISHA, BTN_DASH, BTN_JUMP, BTN_LEFT, BTN_RIGHT,
    BTN_SKILL, BTN_WANKAI,
};
use bvn_native::netcode::presentation::{
    inspect_entity_reconciliation, AudioRollbackPolicy, ConfirmedMatchOutcome,
    RollbackAudioReconciler,
};
use bvn_native::netcode::rollback::{
    RollbackGameHost, RollbackRoundState, RollbackSnapshot, TaggedAudioEvent,
};
use bvn_native::netcode::session::{run_p2p_simulated_pair, run_synctest_scenario};
use bvn_native::netcode::test_transport::NetworkConditionProfile;
use bvn_native::simulation::{
    AudioCueEvent, AudioCueKind, FighterInput, MatchPhase, MatchSimState, StageSimConfig,
};
use bvn_native::stage::StageRegistry;
use ggrs::InputStatus;
use std::path::Path;
use std::time::Instant;

fn load_real_registries() -> (CharacterRegistry, AssistRegistry, StageRegistry) {
    let chars = CharacterRegistry::load_default(Path::new("generated/characters"))
        .expect("load characters");
    let assists =
        AssistRegistry::load_default(Path::new("generated/assists")).expect("load assists");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("load stages");
    (chars, assists, stages)
}

fn find_char(chars: &CharacterRegistry, id: &str) -> usize {
    chars
        .variants
        .iter()
        .position(|v| v.character.id == id)
        .unwrap_or_else(|| panic!("missing character {id}"))
}

fn find_assist(assists: &AssistRegistry, id: &str) -> Option<usize> {
    assists.assists.iter().position(|a| a.assist.id == id)
}

fn scripted_combat_inputs(frames: usize) -> Vec<[NetInput; 2]> {
    let mut out = Vec::with_capacity(frames);
    for t in 0..frames {
        let mut b1 = 0u16;
        let mut b2 = 0u16;
        match t % 160 {
            0..=20 => b1 |= BTN_RIGHT,
            21..=28 => b1 |= BTN_ATTACK,
            35..=40 => b1 |= BTN_SKILL,
            55..=60 => b1 |= BTN_DASH | BTN_RIGHT,
            75..=80 => b1 |= BTN_JUMP | BTN_ATTACK,
            95..=100 => b1 |= BTN_ASSIST,
            115..=120 => b1 |= BTN_BISHA,
            135..=140 => b1 |= BTN_WANKAI,
            _ => {}
        }
        match (t + 40) % 150 {
            0..=18 => b2 |= BTN_LEFT,
            19..=25 => b2 |= BTN_ATTACK,
            40..=45 => b2 |= BTN_SKILL,
            65..=70 => b2 |= BTN_ASSIST,
            90..=95 => b2 |= BTN_BISHA,
            _ => {}
        }
        out.push([NetInput::from_bits(b1), NetInput::from_bits(b2)]);
    }
    out
}

#[test]
fn net_input_bitmask_size_and_rollback_safe_edges() {
    assert_eq!(std::mem::size_of::<NetInput>(), 2);
    let held = NetInput::from_bits(BTN_RIGHT | BTN_ATTACK);
    let prev_zero = NetInput::default();

    let f0 = held.to_fighter_input(prev_zero);
    assert!(f0.right);
    assert!(f0.attack_just_pressed);

    // Repeated held input (e.g. GGRS prediction) must NOT re-trigger just_pressed
    let f1 = held.to_fighter_input(held);
    assert!(f1.right);
    assert!(!f1.attack_just_pressed);

    // Roundtrip from FighterInput
    let raw = FighterInput {
        left: true,
        jump_just_pressed: true,
        bisha_just_pressed: true,
        ..Default::default()
    };
    let encoded = NetInput::from_fighter_input(&raw);
    assert!(encoded.is_held(BTN_LEFT | BTN_JUMP | BTN_BISHA));
    assert_eq!(
        NetInput::from_ggrs_input(encoded, InputStatus::Disconnected),
        NetInput::default()
    );
}

#[test]
fn synctest_distances_2_4_6_8_converge_on_real_assets() {
    let (chars, assists, stages) = load_real_registries();
    let p1 = find_char(&chars, "ichigo");
    let p2 = find_char(&chars, "naruto");
    let p1_a = find_assist(&assists, "kon");
    let p2_a = find_assist(&assists, "uryuu");
    let stage = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);
    let inputs = scripted_combat_inputs(600);

    let mut reference_hash = None;
    for dist in [2usize, 4, 6, 8] {
        let sim = MatchSimState::new_match_configured(
            p1,
            p2,
            stage.clone(),
            p1_a,
            p2_a,
            &chars.variants,
            &assists.assists,
        );
        let report = run_synctest_scenario(
            sim,
            RollbackRoundState::default(),
            &RollbackTuningConfig::synctest(dist),
            &inputs,
            &chars.variants,
            &assists.assists,
        )
        .expect("synctest should pass");

        assert_eq!(report.frames_run, 600);
        assert!(report.rollback_count > 0);
        assert!(!report.entity_report.duplicate_ids_found);
        match reference_hash {
            None => reference_hash = Some(report.final_sim_hash),
            Some(h) => assert_eq!(
                report.final_sim_hash, h,
                "hash mismatch at check_distance={dist}"
            ),
        }
    }
}

#[test]
fn simulated_p2p_converges_under_all_network_profiles() {
    let (chars, assists, stages) = load_real_registries();
    let p1 = find_char(&chars, "ichigo_bankai");
    let p2 = find_char(&chars, "naruto_oneTail");
    let p1_a = find_assist(&assists, "kon");
    let p2_a = find_assist(&assists, "uryuu");
    let stage = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);
    let inputs = scripted_combat_inputs(360);

    for profile in [
        NetworkConditionProfile::ZERO_LATENCY,
        NetworkConditionProfile::LOW_LATENCY,
        NetworkConditionProfile::MEDIUM_JITTER,
        NetworkConditionProfile::HIGH_LOSS_REORDER,
    ] {
        let sim = MatchSimState::new_match_configured(
            p1,
            p2,
            stage.clone(),
            p1_a,
            p2_a,
            &chars.variants,
            &assists.assists,
        );
        let tuning = RollbackTuningConfig::default().with_input_delay(2);
        let report = run_p2p_simulated_pair(
            sim,
            RollbackRoundState::default(),
            &tuning,
            profile,
            &inputs,
            &chars.variants,
            &assists.assists,
            None,
        )
        .expect("simulated p2p run");

        assert_eq!(report.frames_run, 360, "profile {}", profile.name);
        assert_eq!(
            report.p1_final_hash, report.p2_final_hash,
            "final hash mismatch under {}",
            profile.name
        );
        assert!(
            report.desync_reports.is_empty(),
            "unexpected desync under {}: {:?}",
            profile.name,
            report.desync_reports
        );
    }
}

#[test]
fn intentional_desync_is_detected_and_reported() {
    let (chars, assists, stages) = load_real_registries();
    let p1 = find_char(&chars, "ichigo");
    let p2 = find_char(&chars, "naruto");
    let stage = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);
    let sim = MatchSimState::new_match_configured(
        p1,
        p2,
        stage,
        None,
        None,
        &chars.variants,
        &assists.assists,
    );
    let inputs = scripted_combat_inputs(120);
    let tuning = RollbackTuningConfig::default().with_input_delay(0);

    let report = run_p2p_simulated_pair(
        sim,
        RollbackRoundState::default(),
        &tuning,
        NetworkConditionProfile::LOW_LATENCY,
        &inputs,
        &chars.variants,
        &assists.assists,
        Some(20),
    )
    .expect("p2p run with injected desync");

    assert!(
        !report.desync_reports.is_empty(),
        "expected DesyncDetected event when P2 state was corrupted at frame 20"
    );
    let summary = report.desync_reports[0].format_summary();
    assert!(summary.contains("DESYNC @ frame="));
}

#[test]
fn audio_and_outcome_reconciliation_policies() {
    let mut supp = RollbackAudioReconciler::new(AudioRollbackPolicy::PredictWithResimSuppression);
    let ev = AudioCueEvent {
        tick: 10,
        seq: 0,
        fighter_id: 0,
        kind: AudioCueKind::HitImpact,
        swf_sound_id: None,
        sound_key: "hit_light".to_string(),
    };
    let first = supp.collect_audible_events(
        &[TaggedAudioEvent {
            frame: 10,
            is_resimulation: false,
            event: ev.clone(),
        }],
        5,
    );
    assert_eq!(first.len(), 1);

    // Resimulating frame 10 with same cue must suppress duplicate audio
    let resim = supp.collect_audible_events(
        &[TaggedAudioEvent {
            frame: 10,
            is_resimulation: true,
            event: ev.clone(),
        }],
        10,
    );
    assert_eq!(resim.len(), 0);

    // Confirmed-only outcome ignores unconfirmed KO and commits once confirmed
    let mut sim = MatchSimState::new_match(0, 1);
    sim.phase = MatchPhase::RoundOver { winner: Some(0) };
    let mut snap = RollbackSnapshot::new(sim, RollbackRoundState::default());
    snap.round_state.p1_wins = 1;
    let mut outcome = ConfirmedMatchOutcome::default();
    outcome.update_if_confirmed(50, 40, &snap);
    assert_eq!(outcome.confirmed_round_over, None);
    outcome.update_if_confirmed(50, 50, &snap);
    assert_eq!(outcome.confirmed_round_over, Some(Some(0)));
    assert_eq!(outcome.confirmed_p1_wins, 1);
}

#[test]
fn performance_snapshot_checksum_and_worst_case_rollback_measurements() {
    let (chars, assists, stages) = load_real_registries();
    let p1 = find_char(&chars, "ichigo");
    let p2 = find_char(&chars, "naruto");
    let stage = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);
    let sim = MatchSimState::new_match_configured(
        p1,
        p2,
        stage,
        find_assist(&assists, "kon"),
        find_assist(&assists, "uryuu"),
        &chars.variants,
        &assists.assists,
    );
    let snap = RollbackSnapshot::new(sim, RollbackRoundState::default());

    let t0 = Instant::now();
    let mut cloned = snap.clone();
    for _ in 0..99 {
        cloned = snap.clone();
    }
    let clone_us = t0.elapsed().as_micros() / 100;

    let t1 = Instant::now();
    let mut sum = 0u128;
    for _ in 0..100 {
        sum ^= compute_rollback_checksum(&cloned);
    }
    let checksum_us = t1.elapsed().as_micros() / 100;
    assert_ne!(sum, 1);

    let report = run_synctest_scenario(
        snap.sim,
        snap.round_state,
        &RollbackTuningConfig::synctest(8),
        &scripted_combat_inputs(240),
        &chars.variants,
        &assists.assists,
    )
    .expect("8-frame rollback benchmark");

    assert!(!inspect_entity_reconciliation(&cloned.sim).duplicate_ids_found);
    println!(
        "[perf] clone={}us checksum={}us avg_step={}us peak_resim_8f={}us snap_bytes={}",
        clone_us, checksum_us, report.avg_step_us, report.peak_resim_us, report.snapshot_bytes_est
    );
    // Sanity check RollbackGameHost construction
    let _host = RollbackGameHost::new(cloned);
}
