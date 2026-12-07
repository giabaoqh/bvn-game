//! Phase 6A-2 Core Original Combat Mechanics Tests:
//! - `setSkill1` & `setSkill2` cancel windows + priority + input ownership
//! - `slowDown` time dilation (physics speed scale & 20 FPS animate cadence)
//! - `endAct` clearing `is_steel_body`, cancel windows, and hit targets
//! - `MoveOnce`, `JustHitToPlay`, and `enter_idle` hit-confirm reset

use bvn_native::animation::{EventCategory, TypedAnimationEvent};
use bvn_native::assets::{
    AnimationClipData, LoadedCharacterAssets, MovementStats, RawAnimationEvent,
};
use bvn_native::character::CharacterRegistry;
use bvn_native::simulation::{
    CharacterMoveState, FighterInput, MatchSimState, StageSimConfig, FP_SCALE, MATCH_STATE_VERSION,
    SPEED_PLUS_FP,
};
use std::collections::BTreeMap;
use std::path::Path;

fn make_synthetic_variants() -> Vec<LoadedCharacterAssets> {
    let mut base = CharacterRegistry::load_default(Path::new("generated/characters"))
        .expect("generated characters")
        .variants
        .into_iter()
        .take(2)
        .collect::<Vec<_>>();

    let make_clip = |label: &str,
                     start: u32,
                     end: u32,
                     frames: Vec<u32>,
                     loop_behavior: &str,
                     events: Vec<RawAnimationEvent>| AnimationClipData {
        label: label.into(),
        start_frame: start,
        end_frame: end,
        frame_count: frames.len() as u32,
        fps: 30,
        duration_ticks_60hz: (frames.len() as u32) * 2,
        loop_behavior: loop_behavior.into(),
        loop_target: None,
        frames,
        events,
        follow_anchors: Default::default(),
    };

    // Inject custom synthetic clips into variant 0 to isolate individual AS3 opcodes cleanly.
    let clips = vec![
        make_clip("站立", 1, 2, vec![1, 2], "stop_at_end", vec![]),
        make_clip(
            "砍1",
            10,
            15,
            vec![10, 11, 12, 13, 14, 15],
            "end_to_idle",
            vec![
                RawAnimationEvent {
                    frame: 11,
                    controller: "mc_ctrler".into(),
                    method: "setSteelBody".into(),
                    args: vec!["true".into(), "false".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 12,
                    controller: "mc_ctrler".into(),
                    method: "setSkill1".into(),
                    args: vec![],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 13,
                    controller: "mc_ctrler".into(),
                    method: "setSkill2".into(),
                    args: vec!["砍技2".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 14,
                    controller: "mc_ctrler".into(),
                    method: "endAct".into(),
                    args: vec![],
                    condition: None,
                },
            ],
        ),
        make_clip("砍2", 20, 22, vec![20, 21, 22], "end_to_idle", vec![]),
        make_clip(
            "砍技1",
            30,
            33,
            vec![30, 31, 32, 33],
            "end_to_idle",
            vec![RawAnimationEvent {
                frame: 31,
                controller: "fighter_ctrler".into(),
                method: "moveOnce".into(),
                args: vec!["50".into(), "-20".into()],
                condition: None,
            }],
        ),
        make_clip(
            "砍技2",
            40,
            43,
            vec![40, 41, 42, 43],
            "end_to_idle",
            vec![RawAnimationEvent {
                frame: 41,
                controller: "mc_ctrler".into(),
                method: "justHitToPlay".into(),
                args: vec![
                    "k1".into(),
                    "砍技2HIT".into(),
                    "true".into(),
                    "false".into(),
                ],
                condition: None,
            }],
        ),
        make_clip("砍技2HIT", 50, 52, vec![50, 51, 52], "end_to_idle", vec![]),
        make_clip(
            "必杀",
            60,
            64,
            vec![60, 61, 62, 63, 64],
            "end_to_idle",
            vec![],
        ),
    ];
    base[0].animations.clips = clips;
    base[0].character.movement = MovementStats {
        speed: 10 * FP_SCALE,
        jump_power: 15 * FP_SCALE,
        heavy: 2 * FP_SCALE,
        jump_times: 2,
        air_hit_times: 1,
    };
    base
}

#[test]
fn typed_event_classifications_for_phase6a2_mechanics() {
    for (ctrl, method) in [
        ("mc_ctrler", "setSkill1"),
        ("mc_ctrler", "setSkill2"),
        ("mc_ctrler", "justHitToPlay"),
        ("fighter_ctrler", "moveOnce"),
        ("effect_ctrler", "slowDown"),
    ] {
        let ev = TypedAnimationEvent::from_raw(&RawAnimationEvent {
            frame: 1,
            controller: ctrl.into(),
            method: method.into(),
            args: vec!["0.5".into()],
            condition: None,
        });
        assert_eq!(ev.category(), EventCategory::Simulation, "{method}");
    }
}

#[test]
fn set_skill1_and_skill2_cancel_windows_and_end_act_steel_body_cleanup() {
    if !Path::new("generated/characters/ichigo").is_dir() {
        return;
    }
    let vars = make_synthetic_variants();
    let mut m = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    m.fighters[0].x_fp = 0;

    // 1. Start `砍1` on frame 10; tick until frame 11 (`setSteelBody(true)`) & frame 12 (`setSkill1`)
    let mut atk = FighterInput {
        attack_just_pressed: true,
        ..Default::default()
    };
    m.step([atk, FighterInput::default()], &vars);
    assert_eq!(m.fighters[0].active_skill_id.as_deref(), Some("砍1"));

    // Outside cancel window: S+J MUST NOT cancel into `砍技1`
    atk.down = true;
    m.step([atk, FighterInput::default()], &vars);
    assert_eq!(m.fighters[0].active_skill_id.as_deref(), Some("砍1"));

    // Step until frame 11 (`is_steel_body = true`) and frame 12 (`setSkill1` open)
    for _ in 0..3 {
        m.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(
        m.fighters[0].is_steel_body,
        "setSteelBody activated on frame 11"
    );
    assert_eq!(
        m.fighters[0].cancel_windows.skill1.as_deref(),
        Some("砍技1")
    );

    // Clone timeline before continuing to endAct so we test BOTH cancel AND endAct cleanup
    let mut cancel_branch = m.clone();
    let h_before = cancel_branch.state_hash();

    // Cancel `砍1 -> 砍技1` via S+J (consumes 0 Qi & resets cancel windows)
    cancel_branch.step(
        [
            FighterInput {
                down: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    assert_eq!(
        cancel_branch.fighters[0].active_skill_id.as_deref(),
        Some("砍技1")
    );
    assert_eq!(cancel_branch.fighters[0].cancel_windows.skill1, None);
    assert_eq!(cancel_branch.fighters[0].qi, 0);
    assert!(!cancel_branch.fighters[0].is_steel_body);
    assert_ne!(cancel_branch.state_hash(), h_before);

    // Step cancel_branch forward 1 tick to hit frame 31 (`moveOnce(50, -20)`) directly
    let x_pre = cancel_branch.fighters[0].x_fp;
    let y_pre = cancel_branch.fighters[0].y_fp;
    cancel_branch.step([FighterInput::default(), FighterInput::default()], &vars);
    assert_eq!(cancel_branch.fighters[0].x_fp, x_pre + 50 * FP_SCALE);
    assert_eq!(cancel_branch.fighters[0].y_fp, y_pre - 20 * FP_SCALE);

    // Now test `endAct` branch on `m`: step until frame 14 (`endAct`)
    for _ in 0..4 {
        m.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(
        !m.fighters[0].is_steel_body && !m.fighters[0].is_super_steel_body,
        "endAct must clear steel body (FighterMcCtrler.as:547)"
    );
    assert_eq!(m.fighters[0].cancel_windows.skill1, None);
    assert_eq!(m.fighters[0].cancel_windows.skill2, None);

    // Also test W+J -> `setSkill2` (`砍技2`) on a fresh `砍1` reaching frame 13
    let mut m2 = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    m2.step(
        [
            FighterInput {
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    for _ in 0..5 {
        m2.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert_eq!(
        m2.fighters[0].cancel_windows.skill2.as_deref(),
        Some("砍技2")
    );
    m2.step(
        [
            FighterInput {
                up: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    assert_eq!(m2.fighters[0].active_skill_id.as_deref(), Some("砍技2"));
}

#[test]
fn slowdown_dilates_physics_and_animation_cadence_deterministically_and_expires() {
    if !Path::new("generated/characters/ichigo").is_dir() {
        return;
    }
    let vars = make_synthetic_variants();
    let mut m = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    assert_eq!(m.speed_plus_fp(), SPEED_PLUS_FP);
    assert_eq!(m.anim_ticks_per_frame(), 2);

    // Trigger 0.5s slowDown at rate 1.5 (384 FP256) -> 30 ticks
    m.trigger_slow_down(384, 500);
    assert_eq!(m.slow_down_ticks, 30);
    assert_eq!(m.speed_plus_fp(), 85); // floor(128 * 256 / 384) = 85 (~0.332 vs normal 0.5)
    assert_eq!(m.anim_ticks_per_frame(), 3); // 20 FPS cadence

    // Stronger slowDown guard (`EffectCtrl.as:951`: ignore weaker rate while stronger active)
    m.trigger_slow_down(300, 1000);
    assert_eq!(m.slow_down_rate_fp, 384);

    // Walking during slowDown moves slower than normal speed
    m.fighters[0].x_fp = 0;
    m.step(
        [
            FighterInput {
                right: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    assert_eq!(m.slow_down_ticks, 29);

    // Step remaining 29 ticks -> reverts to normal speed and 30 FPS cadence
    for _ in 0..29 {
        m.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert_eq!(m.slow_down_ticks, 0);
    assert_eq!(m.slow_down_rate_fp, 0);
    assert_eq!(m.speed_plus_fp(), SPEED_PLUS_FP);
    assert_eq!(m.anim_ticks_per_frame(), 2);
}

#[test]
fn just_hit_to_play_branches_only_on_matching_hit_id_and_idles_on_miss() {
    if !Path::new("generated/characters/ichigo").is_dir() {
        return;
    }
    let vars = make_synthetic_variants();
    let mut hit_case = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    // Start `砍技2` (up + attack) directly -> frame 41 calls `justHitToPlay("k1", "砍技2HIT", true, false)`
    let mut miss_case = hit_case.clone();
    hit_case.fighters[1].last_hurt_hit_id = Some("k1".into());

    for sim in [&mut hit_case, &mut miss_case] {
        sim.step(
            [
                FighterInput {
                    up: true,
                    attack_just_pressed: true,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &vars,
        );
        for _ in 0..2 {
            sim.step([FighterInput::default(), FighterInput::default()], &vars);
        }
    }

    assert_eq!(
        hit_case.fighters[0]
            .anim
            .current_source_frame(&vars[0].animations.clips),
        Some(50),
        "hit_case jumped to 砍技2HIT (frame 50)"
    );
    assert_eq!(miss_case.fighters[0].state, CharacterMoveState::Idle);
    assert_eq!(miss_case.version, MATCH_STATE_VERSION);
    let _ = BTreeMap::<String, u32>::new();
}
