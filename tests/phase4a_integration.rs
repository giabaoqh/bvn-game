//! Integration tests for Phase 4A physics verified inside `MatchSimState`.

use bvn_native::animation::AnimationEventDispatcher;
use bvn_native::character::CharacterRegistry;
use bvn_native::simulation::{
    CharacterMoveState, FighterInput, MatchSimState, STAGE_LEFT_FP, STAGE_RIGHT_FP,
};
use std::path::Path;

#[test]
fn real_ichigo_and_bankai_physics_and_events() {
    let gen_root = Path::new("generated/characters");
    if !gen_root.join("ichigo").is_dir() || !gen_root.join("ichigo_bankai").is_dir() {
        return;
    }
    let reg = CharacterRegistry::load_default(gen_root).expect("load character bundles");
    let ichigo = reg.index_of("ichigo").expect("ichigo index");
    let bankai = reg.index_of("ichigo_bankai").expect("ichigo_bankai index");

    // 1. Compare walking speed between ichigo and ichigo_bankai
    let mut m = MatchSimState::new_match(ichigo, bankai);
    let p1_start = m.fighters[0].x_fp;
    let p2_start = m.fighters[1].x_fp;
    for _ in 0..20 {
        m.step(
            [
                FighterInput {
                    right: true,
                    ..Default::default()
                },
                FighterInput {
                    left: true,
                    ..Default::default()
                },
            ],
            &reg.variants,
        );
    }
    let p1_dist = (m.fighters[0].x_fp - p1_start).abs();
    let p2_dist = (m.fighters[1].x_fp - p2_start).abs();
    assert!(
        p2_dist > p1_dist,
        "Bankai (speed=12) must walk farther than normal Ichigo (speed=8)"
    );

    // 2. Stage boundary clamping
    for _ in 0..250 {
        m.step(
            [
                FighterInput {
                    right: true,
                    ..Default::default()
                },
                FighterInput {
                    left: true,
                    ..Default::default()
                },
            ],
            &reg.variants,
        );
    }
    assert_eq!(m.fighters[0].x_fp, STAGE_RIGHT_FP);
    assert_eq!(m.fighters[1].x_fp, STAGE_LEFT_FP);

    // 3. Jump -> double jump -> landing -> idle
    let mut jm = MatchSimState::new_match(ichigo, bankai);
    jm.step(
        [
            FighterInput {
                jump_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );
    assert_eq!(jm.fighters[0].state, CharacterMoveState::JumpStartup);

    let mut double_jumped = false;
    let mut landed = false;
    for t in 0..120 {
        let do_double = t == 18 && !double_jumped;
        if do_double {
            double_jumped = true;
        }
        jm.step(
            [
                FighterInput {
                    jump_just_pressed: do_double,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &reg.variants,
        );
        if jm.fighters[0].state == CharacterMoveState::Landing {
            landed = true;
        }
        if landed && jm.fighters[0].state == CharacterMoveState::Idle {
            break;
        }
    }
    assert!(landed);
    assert_eq!(jm.fighters[0].state, CharacterMoveState::Idle);
    assert_eq!(jm.fighters[0].jump_times_left, 2);

    // 4. Dash ("瞬步") + event dispatch consistency across snapshot/restore
    let mut dm = MatchSimState::new_match(ichigo, bankai);
    let mut disp_a = AnimationEventDispatcher::default();
    let mut snap_state = None;
    let mut snap_disp = None;
    for t in 0..45 {
        let outs = dm.step(
            [
                FighterInput {
                    dash_just_pressed: t == 0,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &reg.variants,
        );
        disp_a.dispatch(&outs[0].triggered_events);
        if t == 10 {
            snap_state = Some(dm.snapshot());
            snap_disp = Some(disp_a.clone());
        }
    }
    assert_eq!(dm.fighters[0].state, CharacterMoveState::Idle);

    let mut dm_b = snap_state.unwrap();
    let mut disp_b = snap_disp.unwrap();
    for _ in 11..45 {
        let outs = dm_b.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
        disp_b.dispatch(&outs[0].triggered_events);
    }
    assert_eq!(dm.state_hash(), dm_b.state_hash());
    assert_eq!(disp_a.recent_events, disp_b.recent_events);
    assert_eq!(disp_a.unsupported_seen, disp_b.unsupported_seen);
}
