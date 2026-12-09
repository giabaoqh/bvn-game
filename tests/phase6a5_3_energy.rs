//! Phase 6A-5.3D: `getEnergy()`, `FighterEnergyCmp` boundary semantics,
//! fractional energy regen, `addEnergy(+/-)` & rollback determinism across energy gates.

use bvn_native::animation::{EventCategory, TypedAnimationEvent};
use bvn_native::assets::{
    AnimationClipData, CmpOp, ConditionExpr, LoadedCharacterAssets, RawAnimationEvent,
};
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::checksum::compute_rollback_checksum;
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
fn energy_cmp_boundaries_and_conditional_drain_match_as3() {
    let Some(mut vars) = load_base_variants() else {
        return;
    };

    // `招1` subtracts 20 energy (`addEnergy("-20")`), then only branches to `招2` if energy >= 20 (`!lt 20`).
    vars[0].animations.clips = vec![
        make_clip("站立", vec![1, 2], "loop_from_start", vec![]),
        make_clip(
            "招1",
            vec![10, 11, 12, 13],
            "end_to_idle",
            vec![
                RawAnimationEvent {
                    frame: 11,
                    controller: "fighter_ctrler".into(),
                    method: "addEnergy".into(),
                    args: vec!["-20".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 12,
                    controller: "mc_ctrler".into(),
                    method: "gotoAndPlay".into(),
                    args: vec!["招2".into()],
                    condition: Some(ConditionExpr::FighterEnergyCmp {
                        op: CmpOp::Ge,
                        value_fp: 20 * FP_SCALE,
                    }),
                },
                RawAnimationEvent {
                    frame: 13,
                    controller: "mc_ctrler".into(),
                    method: "idle".into(),
                    args: vec![],
                    condition: None,
                },
            ],
        ),
        make_clip(
            "招2",
            vec![20, 21, 22],
            "end_to_idle",
            vec![RawAnimationEvent {
                frame: 22,
                controller: "mc_ctrler".into(),
                method: "idle".into(),
                args: vec![],
                condition: None,
            }],
        ),
    ];

    let raw_add = RawAnimationEvent {
        frame: 11,
        controller: "fighter_ctrler".into(),
        method: "addEnergy".into(),
        args: vec!["-20".into()],
        condition: None,
    };
    let typed = TypedAnimationEvent::from_raw(&raw_add);
    assert_eq!(typed.category(), EventCategory::Simulation);

    // Exact boundary checks on eval_fighter_condition_full
    let mut sim_b = MatchSimState::new_match(0, 1);
    sim_b.fighters[0].energy_fp = 20 * FP_SCALE - 1;
    let lt_20 = ConditionExpr::FighterEnergyCmp {
        op: CmpOp::Lt,
        value_fp: 20 * FP_SCALE,
    };
    assert!(eval_fighter_condition_full(
        &sim_b.fighters,
        &[],
        &vars,
        0,
        &lt_20,
        0
    ));
    sim_b.fighters[0].energy_fp = 20 * FP_SCALE;
    assert!(!eval_fighter_condition_full(
        &sim_b.fighters,
        &[],
        &vars,
        0,
        &lt_20,
        0
    ));

    // Runtime execution: starting at 35 energy -> -20 => 15 (< 20), does NOT branch to 招2; stays 招1 -> idle
    let mut sim_low = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    sim_low.fighters[0].energy_fp = 35 * FP_SCALE;
    sim_low.fighters[0].energy_add_gap = 20;
    let inp_skill = FighterInput {
        skill_just_pressed: true,
        ..Default::default()
    };
    sim_low.step([inp_skill, FighterInput::default()], &vars);
    let mut entered_zhao2_low = false;
    for _ in 0..10 {
        sim_low.step([FighterInput::default(), FighterInput::default()], &vars);
        if sim_low.fighters[0].anim.clip_index == 2 {
            entered_zhao2_low = true;
        }
    }
    assert!(!entered_zhao2_low, "35 - 20 = 15 < 20 must not enter 招2");
    assert_eq!(sim_low.fighters[0].energy_fp, 15 * FP_SCALE);

    // Starting at 40 energy -> -20 => 20 (exact threshold!), MUST branch to 招2!
    let mut sim_ok = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    sim_ok.fighters[0].energy_fp = 40 * FP_SCALE;
    sim_ok.fighters[0].energy_add_gap = 20;
    sim_ok.step([inp_skill, FighterInput::default()], &vars);
    let mut entered_zhao2_ok = false;
    for _ in 0..10 {
        sim_ok.step([FighterInput::default(), FighterInput::default()], &vars);
        if sim_ok.fighters[0].anim.clip_index == 2 {
            entered_zhao2_ok = true;
        }
    }
    assert!(entered_zhao2_ok, "40 - 20 = 20 >= 20 must branch into 招2");
    assert_eq!(sim_ok.fighters[0].energy_fp, 20 * FP_SCALE);
}

#[test]
fn energy_drain_does_not_double_execute_under_ggrs_rollback() {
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
                    frame: 11,
                    controller: "fighter_ctrler".into(),
                    method: "loseEnergy".into(),
                    args: vec!["35".into()],
                    condition: None,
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
        init_sim.clone(),
        RollbackRoundState::default(),
    ));
    let mut ref_session = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .unwrap()
        .with_check_distance(0)
        .with_input_delay(1)
        .start_synctest_session()
        .unwrap();
    let mut ref_host = RollbackGameHost::new(RollbackSnapshot::new(
        init_sim,
        RollbackRoundState::default(),
    ));

    let mut session = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .unwrap()
        .with_check_distance(6)
        .with_input_delay(1)
        .start_synctest_session()
        .unwrap();

    for frame in 0..80usize {
        let p0 = NetInput {
            buttons: if frame == 4 { BTN_SKILL } else { 0 },
        };
        let p1 = NetInput::default();
        session.add_local_input(0, p0).unwrap();
        session.add_local_input(1, p1).unwrap();
        let reqs = session.advance_frame().unwrap();
        host.process_requests(reqs, &vars, &[]);

        ref_session.add_local_input(0, p0).unwrap();
        ref_session.add_local_input(1, p1).unwrap();
        let r_reqs = ref_session.advance_frame().unwrap();
        ref_host.process_requests(r_reqs, &vars, &[]);
    }

    assert!(
        host.rollback_count > 0,
        "SyncTest check_distance(6) must roll back"
    );
    assert!(
        host.snapshot.sim.fighters[0].energy_fp < 100 * FP_SCALE,
        "loseEnergy(35) must execute (energy={})",
        host.snapshot.sim.fighters[0].energy_fp
    );
    assert_eq!(
        host.snapshot.sim.state_hash(),
        ref_host.snapshot.sim.state_hash(),
        "rolled-back GGRS host must match zero-rollback reference identically"
    );
    assert_eq!(
        compute_rollback_checksum(&host.snapshot),
        compute_rollback_checksum(&ref_host.snapshot)
    );
}
