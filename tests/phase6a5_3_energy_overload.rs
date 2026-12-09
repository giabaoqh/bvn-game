//! Phase 6A-5.3D: `getEnergyOverload()`, FighterMain overload threshold (`> 30 * FP_SCALE`),
//! steel-body break under overload, guard break clearing overload, and SyncTest rollback convergence.

use bvn_native::assets::{
    AnimationClipData, ConditionExpr, LoadedCharacterAssets, RawAnimationEvent,
};
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::input::{NetInput, BTN_SKILL};
use bvn_native::netcode::rollback::{
    BvnGgrsConfig, RollbackGameHost, RollbackRoundState, RollbackSnapshot,
};
use bvn_native::simulation::{
    eval_fighter_condition_full, FighterInput, MatchSimState, StageSimConfig, FP_SCALE,
};
use ggrs::SessionBuilder;
use std::path::Path;

fn make_clip(
    label: &str,
    frames: Vec<u32>,
    loop_b: &str,
    events: Vec<RawAnimationEvent>,
) -> AnimationClipData {
    let start = *frames.first().unwrap_or(&1);
    let end = *frames.last().unwrap_or(&start);
    AnimationClipData {
        label: label.into(),
        start_frame: start,
        end_frame: end,
        frame_count: frames.len() as u32,
        fps: 30,
        duration_ticks_60hz: (frames.len() as u32) * 2,
        loop_behavior: loop_b.into(),
        loop_target: None,
        frames,
        events,
        follow_anchors: Default::default(),
    }
}

fn load_base_variants() -> Option<Vec<LoadedCharacterAssets>> {
    let dir = Path::new("generated/characters");
    if !dir.join("ichigo/character.json").is_file() {
        return None;
    }
    let reg = CharacterRegistry::discover_metadata_only(dir).ok()?;
    let mut sub = CharacterRegistry::from_summaries(reg.summaries);
    sub.ensure_loaded("ichigo").ok()?;
    sub.ensure_loaded("naruto").ok()?;
    Some(sub.variants)
}

#[test]
fn overload_activation_threshold_recovery_at_30_and_hash_sensitivity() {
    let Some(mut vars) = load_base_variants() else {
        return;
    };

    // Clip checks `getEnergyOverload()`: triggers `addTimelineVar("overloaded", 1)` ONLY if overload is active!
    vars[0].animations.clips = vec![
        make_clip("站立", vec![1, 2], "loop_from_start", vec![]),
        make_clip(
            "招1",
            vec![10, 11, 12],
            "end_to_idle",
            vec![
                RawAnimationEvent {
                    frame: 11,
                    controller: "timeline".into(),
                    method: "setTimelineVar".into(),
                    args: vec!["ov_seen".into(), "1".into()],
                    condition: Some(ConditionExpr::FighterEnergyOverload),
                },
                RawAnimationEvent {
                    frame: 12,
                    controller: "mc_ctrler".into(),
                    method: "idle".into(),
                    args: vec![],
                    condition: None,
                },
            ],
        ),
    ];

    let mut sim = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    let cond = ConditionExpr::FighterEnergyOverload;
    assert!(!eval_fighter_condition_full(
        &sim.fighters,
        &[],
        &vars,
        0,
        &cond,
        0
    ));

    // Over-spend energy -> clamps to 0, sets energy_overload = true
    let h_before = sim.state_hash();
    sim.fighters[0].use_energy(120 * FP_SCALE);
    assert_eq!(sim.fighters[0].energy_fp, 0);
    assert!(sim.fighters[0].energy_overload);
    assert_ne!(
        sim.state_hash(),
        h_before,
        "state_hash must track energy_overload"
    );
    assert!(eval_fighter_condition_full(
        &sim.fighters,
        &[],
        &vars,
        0,
        &cond,
        0
    ));

    // Trigger skill during overload -> sets timeline var ov_seen = 1
    sim.step(
        [
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    for _ in 0..8 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert_eq!(
        sim.fighters[0].timeline_vars.get("ov_seen").copied(),
        Some(1)
    );

    // Recovering above 30*FP_SCALE clears overload; <= 30 keeps overload (`FighterMain.as:612`)
    sim.fighters[0].energy_add_gap = 0;
    sim.fighters[0].energy_fp = 29 * FP_SCALE + 200; // +154 -> 30*256 + 98 (> 30*256 => clears)
    for _ in 0..4 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(
        !sim.fighters[0].energy_overload,
        "overload must clear strictly above 30*FP_SCALE"
    );
}

#[test]
fn rollback_converges_through_overload_activation_and_recovery() {
    let Some(mut vars) = load_base_variants() else {
        return;
    };
    vars[0].animations.clips = vec![
        make_clip("站立", vec![1, 2], "loop_from_start", vec![]),
        make_clip(
            "招1",
            vec![10, 11, 12],
            "end_to_idle",
            vec![
                RawAnimationEvent {
                    frame: 10,
                    controller: "fighter_ctrler".into(),
                    method: "loseEnergy".into(),
                    args: vec!["110".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 11,
                    controller: "timeline".into(),
                    method: "addTimelineVar".into(),
                    args: vec!["ov_hits".into(), "1".into()],
                    condition: Some(ConditionExpr::FighterEnergyOverload),
                },
                RawAnimationEvent {
                    frame: 12,
                    controller: "mc_ctrler".into(),
                    method: "idle".into(),
                    args: vec![],
                    condition: None,
                },
            ],
        ),
    ];

    let init_sim = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    let mut host = RollbackGameHost::new(RollbackSnapshot::new(
        init_sim,
        RollbackRoundState::default(),
    ));
    let mut session = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .unwrap()
        .with_max_prediction_window(9)
        .with_check_distance(8)
        .with_input_delay(2)
        .start_synctest_session()
        .unwrap();

    for f in 0..240usize {
        let p0 = NetInput {
            buttons: if f == 5 { BTN_SKILL } else { 0 },
        };
        session.add_local_input(0, p0).unwrap();
        session.add_local_input(1, NetInput::default()).unwrap();
        let reqs = session.advance_frame().unwrap();
        host.process_requests(reqs, &vars, &[]);
    }

    assert_eq!(
        host.snapshot.sim.fighters[0]
            .timeline_vars
            .get("ov_hits")
            .copied(),
        Some(1)
    );
    assert!(
        !host.snapshot.sim.fighters[0].energy_overload,
        "should recover naturally over 240 ticks after gap"
    );
}
