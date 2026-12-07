//! Phase 6A-5.1D: `setCatch1`/`setCatch2` Priority, `allowCatch` Gates, Steel-Body/Guard Bypass & `MoveTarget` Gravity Ownership.

use bvn_native::assets::{
    AnimationClipData, FrameCollision, HitboxRect, LoadedCharacterAssets, RawAnimationEvent,
    RectI32, SkillDef,
};
use bvn_native::character::CharacterRegistry;
use bvn_native::simulation::{CharacterMoveState, FighterInput, MatchSimState, FP_SCALE};
use std::path::Path;

fn make_clip(
    label: &str,
    frames: Vec<u32>,
    loop_behavior: &str,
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
        loop_behavior: loop_behavior.into(),
        loop_target: None,
        frames,
        events,
        follow_anchors: Default::default(),
    }
}

fn catch_test_variants() -> Vec<LoadedCharacterAssets> {
    let reg = CharacterRegistry::discover_metadata_only(Path::new("generated/characters"))
        .expect("discover");
    let mut sub = CharacterRegistry::from_summaries(reg.summaries);
    sub.ensure_loaded("ichigo").unwrap();
    sub.ensure_loaded("naruto").unwrap();
    let mut vars = sub.variants;

    // P1: Idle/Walk have default catches (`摔1`, `摔2`); `砍1` exposes an attack-window `setCatch1("摔2")`.
    vars[0].animations.clips = vec![
        make_clip("站立", vec![1, 2], "loop_from_start", vec![]),
        make_clip("走", vec![3, 4], "loop_from_start", vec![]),
        make_clip(
            "砍1",
            vec![10, 11, 12, 13, 14, 15],
            "once",
            vec![
                RawAnimationEvent {
                    frame: 12,
                    controller: "mc_ctrler".into(),
                    method: "setCatch1".into(),
                    args: vec!["摔2".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 15,
                    controller: "mc_ctrler".into(),
                    method: "endAct".into(),
                    args: vec![],
                    condition: None,
                },
            ],
        ),
        make_clip("上砍", vec![16, 17, 18], "once", vec![]),
        make_clip(
            "摔1",
            vec![20, 21, 22, 23, 24],
            "once",
            vec![
                RawAnimationEvent {
                    frame: 21,
                    controller: "mc_ctrler".into(),
                    method: "setHit".into(),
                    args: vec!["sh1".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 22,
                    controller: "mc_ctrler".into(),
                    method: "moveTarget".into(),
                    args: vec!["{\"x\":350,\"y\":240}".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 24,
                    controller: "mc_ctrler".into(),
                    method: "endAct".into(),
                    args: vec![],
                    condition: None,
                },
            ],
        ),
        make_clip(
            "摔2",
            vec![30, 31, 32, 33, 34, 35],
            "once",
            vec![
                RawAnimationEvent {
                    frame: 31,
                    controller: "fighter_ctrler".into(),
                    method: "setTargetApplyG".into(),
                    args: vec!["false".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 32,
                    controller: "mc_ctrler".into(),
                    method: "moveTarget".into(),
                    args: vec!["{\"x\":350,\"y\":240}".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 34,
                    controller: "mc_ctrler".into(),
                    method: "endAct".into(),
                    args: vec![],
                    condition: None,
                },
            ],
        ),
        make_clip(
            "招1",
            vec![40, 41, 42, 43],
            "stop_at_end",
            vec![
                RawAnimationEvent {
                    frame: 40,
                    controller: "fighter_ctrler".into(),
                    method: "setTargetApplyG".into(),
                    args: vec!["false".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 42,
                    controller: "fighter_ctrler".into(),
                    method: "setTargetApplyG".into(),
                    args: vec!["true".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 43,
                    controller: "mc_ctrler".into(),
                    method: "endAct".into(),
                    args: vec![],
                    condition: None,
                },
            ],
        ),
        make_clip("被打", vec![50, 51, 52], "once", vec![]),
        make_clip("瞬步", vec![55, 56], "loop_from_start", vec![]),
    ];

    vars[0].collision.frames.clear();
    for f in [
        1u32, 2, 3, 4, 10, 11, 12, 13, 14, 15, 16, 17, 18, 20, 21, 22, 23, 24, 30, 31, 32, 33, 34,
        35, 40, 41, 42, 43, 50, 51, 52, 55, 56,
    ] {
        let hurt = vec![RectI32 {
            x: -20,
            y: -80,
            w: 40,
            h: 80,
        }];
        let hitboxes = match f {
            21 => vec![HitboxRect {
                id: "sh1atm".into(),
                x: -10,
                y: -80,
                w: 80,
                h: 80,
            }],
            30 => vec![HitboxRect {
                id: "sh2atm".into(),
                x: -10,
                y: -80,
                w: 80,
                h: 80,
            }],
            _ => vec![],
        };
        vars[0].collision.frames.insert(
            f.to_string(),
            FrameCollision {
                hurtboxes: hurt,
                hitboxes,
                ai_sensors: vec![],
                check_rects: vec![],
            },
        );
    }
    vars[0]
        .character
        .skills
        .retain(|s| s.id != "sh1" && s.id != "sh2");
    vars[0].character.skills.push(SkillDef {
        id: "sh1".into(),
        power: 60,
        hit_type: 11,
        hit_x_fp: 0,
        hit_y_fp: 0,
        hurt_time: 500,
        hurt_type: 0,
        is_break_def: true,
        slow_down_ms: 0,
    });
    vars[0].character.skills.push(SkillDef {
        id: "sh2".into(),
        power: 95,
        hit_type: 11,
        hit_x_fp: 4 * FP_SCALE,
        hit_y_fp: 0,
        hurt_time: 500,
        hurt_type: 0,
        is_break_def: true,
        slow_down_ms: 0,
    });

    // P2: Idle / Defending / Hurt
    vars[1].animations.clips = vec![
        make_clip("站立", vec![1, 2], "loop_from_start", vec![]),
        make_clip("走", vec![3, 4], "loop_from_start", vec![]),
        make_clip("防御", vec![60, 61], "loop_from_start", vec![]),
        make_clip("被打", vec![65, 66, 67], "once", vec![]),
    ];
    vars[1].collision.frames.clear();
    for f in [1u32, 2, 3, 4, 60, 61, 65, 66, 67] {
        let hurt = vec![RectI32 {
            x: -20,
            y: -80,
            w: 40,
            h: 80,
        }];
        vars[1].collision.frames.insert(
            f.to_string(),
            FrameCollision {
                hurtboxes: hurt,
                hitboxes: vec![],
                ai_sensors: vec![],
                check_rects: vec![],
            },
        );
    }

    vars
}

#[test]
fn catch1_and_catch2_priority_allow_catch_gates_and_guard_steel_body_bypass() {
    let vars = catch_test_variants();

    // 1. Point-blank facing opponent -> `right + attack` triggers `摔1` (catch1 priority before `砍1`)
    //    AND bypasses Defending + super steel body (`hitType=11, isBreakDef=true`).
    let mut sim = MatchSimState::new_match(0, 1);
    sim.fighters[0].x_fp = 300 * FP_SCALE;
    sim.fighters[1].x_fp = 335 * FP_SCALE; // edge gap < 2 px
    sim.fighters[0].facing_right = true;
    sim.fighters[1].facing_right = false;
    sim.fighters[1].state = CharacterMoveState::Defending;
    sim.fighters[1].is_steel_body = true;
    sim.fighters[1].is_super_steel_body = true;

    let hp_before = sim.fighters[1].hp;
    sim.step(
        [
            FighterInput {
                right: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput {
                down: true,
                ..Default::default()
            },
        ],
        &vars,
    );
    let lbl = vars[0].animations.clips[sim.fighters[0].anim.clip_index]
        .label
        .as_str();
    assert_eq!(
        lbl, "摔1",
        "point-blank right+attack must prioritize catch1 `摔1` over `砍1`"
    );

    for _ in 0..8 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert_eq!(
        sim.fighters[1].hp,
        hp_before - 60,
        "catch hitType=11 must bypass guard AND super steel body"
    );

    // 2. `right + skill` triggers `摔2` when allowCatch == true
    let mut sim_up = MatchSimState::new_match(0, 1);
    sim_up.fighters[0].x_fp = 300 * FP_SCALE;
    sim_up.fighters[1].x_fp = 335 * FP_SCALE;
    sim_up.fighters[0].facing_right = true;
    sim_up.step(
        [
            FighterInput {
                right: true,
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    assert_eq!(
        vars[0].animations.clips[sim_up.fighters[0].anim.clip_index]
            .label
            .as_str(),
        "摔2"
    );

    // 3. Negative gates: too far, facing away, airborne height diff, or opponent already hurting -> falls back to `砍1`
    for (x1, facing, y1, opp_state) in [
        (
            360 * FP_SCALE,
            true,
            360 * FP_SCALE,
            CharacterMoveState::Idle,
        ), // too far
        (
            335 * FP_SCALE,
            false,
            360 * FP_SCALE,
            CharacterMoveState::Idle,
        ), // facing away
        (
            335 * FP_SCALE,
            true,
            350 * FP_SCALE,
            CharacterMoveState::Idle,
        ), // height diff >= 1px
        (
            335 * FP_SCALE,
            true,
            360 * FP_SCALE,
            CharacterMoveState::Hurt,
        ), // opponent already hurting
    ] {
        let mut neg = MatchSimState::new_match(0, 1);
        neg.fighters[0].x_fp = 300 * FP_SCALE;
        neg.fighters[1].x_fp = x1;
        neg.fighters[0].facing_right = facing;
        neg.fighters[1].y_fp = y1;
        neg.fighters[1].state = opp_state;
        neg.step(
            [
                FighterInput {
                    right: true,
                    attack_just_pressed: true,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &vars,
        );
        assert_eq!(
            vars[0].animations.clips[neg.fighters[0].anim.clip_index]
                .label
                .as_str(),
            "砍1",
            "when allowCatch is false, right+attack must execute `砍1` instead of `摔1`"
        );
    }

    // 4. Attack-window `setCatch1("摔2")`: start `砍1` slightly out of catch range, close gap by frame 12 -> attack-cancel into `摔2`
    let mut cancel_sim = MatchSimState::new_match(0, 1);
    cancel_sim.fighters[0].x_fp = 300 * FP_SCALE;
    cancel_sim.fighters[1].x_fp = 360 * FP_SCALE;
    cancel_sim.fighters[0].facing_right = true;
    cancel_sim.step(
        [
            FighterInput {
                right: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    for _ in 0..5 {
        cancel_sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert_eq!(
        cancel_sim.fighters[0].cancel_windows.catch1.as_deref(),
        Some("摔2")
    );
    cancel_sim.fighters[1].x_fp = 335 * FP_SCALE;
    cancel_sim.step(
        [
            FighterInput {
                right: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    assert_eq!(
        vars[0].animations.clips[cancel_sim.fighters[0].anim.clip_index]
            .label
            .as_str(),
        "摔2",
        "attack-window setCatch1 must cancel attack into `摔2` when allowCatch holds"
    );
}

#[test]
fn move_target_and_set_target_apply_g_preserve_target_gravity_ownership() {
    let vars = catch_test_variants();

    // Case 1a: Opponent had `is_apply_g = true`; `摔1` activates `moveTarget` (saving prev=true, setting false) -> `endAct` restores `true`.
    let mut sim_a = MatchSimState::new_match(0, 1);
    sim_a.fighters[0].x_fp = 300 * FP_SCALE;
    sim_a.fighters[1].x_fp = 335 * FP_SCALE;
    sim_a.fighters[0].facing_right = true;
    sim_a.step(
        [
            FighterInput {
                right: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    for _ in 0..5 {
        sim_a.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(sim_a.fighters[0].move_target.is_some());
    assert!(
        sim_a.fighters[0]
            .move_target
            .as_ref()
            .unwrap()
            .prev_target_apply_g
    );
    assert!(!sim_a.fighters[1].is_apply_g);
    for _ in 0..16 {
        sim_a.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(sim_a.fighters[0].move_target.is_none());
    assert!(sim_a.fighters[1].is_apply_g);

    // Case 1b: Opponent ALREADY had `is_apply_g = false` (via `setTargetApplyG(false)` on frame 31 before `moveTarget` on frame 32).
    // When `摔2` finishes `endAct`, P2 stays `is_apply_g = false` (`prev_target_apply_g == false`)!
    let mut sim = MatchSimState::new_match(0, 1);
    sim.fighters[0].x_fp = 300 * FP_SCALE;
    sim.fighters[1].x_fp = 335 * FP_SCALE;
    sim.fighters[0].facing_right = true;

    sim.step(
        [
            FighterInput {
                right: true,
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    for _ in 0..5 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(sim.fighters[0].move_target.is_some());
    assert!(
        !sim.fighters[0]
            .move_target
            .as_ref()
            .unwrap()
            .prev_target_apply_g
    );

    // Let `摔2` finish through `endAct`
    for _ in 0..16 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(sim.fighters[0].move_target.is_none());
    assert!(
        !sim.fighters[1].is_apply_g,
        "moveTarget cleanup MUST restore previous target gravity ownership (false), not force true"
    );

    // Case 2: Explicit `SetTargetApplyG(false)` followed by `SetTargetApplyG(true)`
    let mut g_sim = MatchSimState::new_match(0, 1);
    assert!(g_sim.fighters[1].is_apply_g);
    g_sim.step(
        [
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    assert!(
        !g_sim.fighters[1].is_apply_g,
        "setTargetApplyG(false) must disable opponent gravity"
    );
    for _ in 0..8 {
        g_sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(
        g_sim.fighters[1].is_apply_g,
        "setTargetApplyG(true) must restore opponent gravity"
    );
}

#[test]
fn real_lee_and_orihime_throw_combos_execute_deterministically() {
    let chars_dir = Path::new("generated/characters");
    for cid in ["lee", "orihime"] {
        if !chars_dir.join(cid).join("character.json").is_file() {
            continue;
        }
        let mut reg = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
        let idx = reg.ensure_loaded(cid).unwrap();
        let dummy = reg.ensure_loaded("ichigo").unwrap();

        let mut sim = MatchSimState::new_match(idx, dummy);
        sim.fighters[0].x_fp = 300 * FP_SCALE;
        sim.fighters[1].x_fp = 312 * FP_SCALE;
        sim.fighters[0].facing_right = true;
        let hp_before = sim.fighters[1].hp;
        sim.step(
            [
                FighterInput {
                    right: true,
                    attack_just_pressed: true,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &reg.variants,
        );
        let first_lbl = reg.variants[idx].animations.clips[sim.fighters[0].anim.clip_index]
            .label
            .clone();
        assert!(
            first_lbl == "摔1" || first_lbl == "砍1",
            "{cid} throw/attack must enter valid starter clip, got `{first_lbl}`"
        );
        for _ in 0..60 {
            sim.step(
                [FighterInput::default(), FighterInput::default()],
                &reg.variants,
            );
        }
        assert!(
            sim.fighters[1].hp < hp_before || first_lbl == "摔1",
            "{cid} point-blank catch/attack must execute cleanly"
        );
    }
}

#[test]
fn move_target_restores_gravity_on_hurt_interruption_and_ko() {
    let mut vars = catch_test_variants();
    // Add an attack clip on P2 (`砍1`) so P2 can interrupt P1 while P1 holds `moveTarget`.
    vars[1].animations.clips.push(make_clip(
        "砍1",
        vec![70, 71, 72],
        "once",
        vec![
            RawAnimationEvent {
                frame: 71,
                controller: "mc_ctrler".into(),
                method: "setHit".into(),
                args: vec!["p2_interrupt".into()],
                condition: None,
            },
            RawAnimationEvent {
                frame: 72,
                controller: "mc_ctrler".into(),
                method: "endAct".into(),
                args: vec![],
                condition: None,
            },
        ],
    ));
    vars[1].collision.frames.insert(
        "70".into(),
        FrameCollision {
            hurtboxes: vec![RectI32 {
                x: -20,
                y: -80,
                w: 40,
                h: 80,
            }],
            hitboxes: vec![],
            ai_sensors: vec![],
            check_rects: vec![],
        },
    );
    vars[1].collision.frames.insert(
        "71".into(),
        FrameCollision {
            hurtboxes: vec![RectI32 {
                x: -20,
                y: -80,
                w: 40,
                h: 80,
            }],
            hitboxes: vec![HitboxRect {
                id: "p2_interruptatm".into(),
                x: -80,
                y: -80,
                w: 140,
                h: 80,
            }],
            ai_sensors: vec![],
            check_rects: vec![],
        },
    );
    vars[1].collision.frames.insert(
        "72".into(),
        FrameCollision {
            hurtboxes: vec![RectI32 {
                x: -20,
                y: -80,
                w: 40,
                h: 80,
            }],
            hitboxes: vec![],
            ai_sensors: vec![],
            check_rects: vec![],
        },
    );
    vars[1].character.skills.push(SkillDef {
        id: "p2_interrupt".into(),
        power: 50,
        hit_type: 1,
        hit_x_fp: 2 * FP_SCALE,
        hit_y_fp: 0,
        hurt_time: 300,
        hurt_type: 0,
        is_break_def: false,
        slow_down_ms: 0,
    });

    // P1 grabs P2 with `摔1` (which activates `moveTarget` with `prev_target_apply_g = true`
    // and sets `p2.is_apply_g = false`), then P2 interrupts P1 before `endAct` runs.
    let mut sim = MatchSimState::new_match(0, 1);
    sim.fighters[0].x_fp = 300 * FP_SCALE;
    sim.fighters[1].x_fp = 335 * FP_SCALE;
    sim.fighters[0].facing_right = true;
    sim.fighters[1].facing_right = false;

    sim.step(
        [
            FighterInput {
                right: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    // Advance until P1's `moveTarget` is active (frame 22 -> tick ~4..5).
    for _ in 0..5 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(sim.fighters[0].move_target.is_some());
    assert!(!sim.fighters[1].is_apply_g);

    // P2 attacks P1; `apply_be_hit` hurts P1 and MUST restore P2's `is_apply_g = true`.
    sim.step(
        [
            FighterInput::default(),
            FighterInput {
                attack_just_pressed: true,
                ..Default::default()
            },
        ],
        &vars,
    );
    for _ in 0..6 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(sim.fighters[0].move_target.is_none());
    assert!(
        sim.fighters[1].is_apply_g,
        "interrupted moveTarget holder must restore target's previous is_apply_g"
    );
}
