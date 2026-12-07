//! Phase 6A-4.1C: Original AS3 Tier-3 Combat API Semantics Verification:
//! - `setBishaAIR` (`CancelWindows::bisha_air`, Qi cost, airborne attack/skill cancel & jump/fall activation)
//! - `justHit` (hurt vs block, `include_defense`, `enter_idle` clear, Attacker scope)
//! - `getTargetState` (`FighterActionState` integer codes + `HitVoOverride` guard break / launch)
//! - `targetInRange` (facing-relative horizontal/vertical boundary checks in Q24.8 fixed-point)

use bvn_native::animation::{EventCategory, TypedAnimationEvent};
use bvn_native::assets::{
    AnimationClipData, AttackerDef, AttackerSpawnParams, AttackerTimelineEvent, CmpOp,
    ConditionExpr, FrameCollision, HitboxRect, LoadedCharacterAssets, RawAnimationEvent, SkillDef,
};
use bvn_native::character::CharacterRegistry;
use bvn_native::simulation::{
    eval_fighter_condition, CharacterMoveState, FighterInput, MatchSimState, StageSimConfig,
    FP_SCALE,
};
use std::collections::BTreeMap;
use std::path::Path;

fn make_clip(
    label: &str,
    start: u32,
    frames: Vec<u32>,
    loop_behavior: &str,
    events: Vec<RawAnimationEvent>,
) -> AnimationClipData {
    AnimationClipData {
        label: label.into(),
        start_frame: start,
        end_frame: *frames.last().unwrap_or(&start),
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

fn load_two_synthetic_variants() -> Option<Vec<LoadedCharacterAssets>> {
    if !Path::new("generated/characters/ichigo/character.json").is_file() {
        return None;
    }
    let reg = CharacterRegistry::discover_metadata_only(Path::new("generated/characters"))
        .expect("discover");
    let mut reg_sub = CharacterRegistry::from_summaries(reg.summaries);
    let i0 = reg_sub.ensure_loaded("ichigo").unwrap();
    let i1 = reg_sub.ensure_loaded("naruto").unwrap();
    assert_eq!(i0, 0);
    assert_eq!(i1, 1);
    Some(reg_sub.variants)
}

#[test]
fn set_bisha_air_qi_gate_freefall_trigger_and_air_skill_cancel() {
    let Some(mut vars) = load_two_synthetic_variants() else {
        return;
    };

    // Configure variant 0 with `"空中必杀"` and custom `"空中必杀2"` cancel from `"跳招"`
    let clips = vec![
        make_clip("站立", 1, vec![1, 2], "stop_at_end", vec![]),
        make_clip("起跳", 10, vec![10, 11], "stop_at_end", vec![]),
        make_clip("跳", 20, vec![20, 21], "stop_at_end", vec![]),
        make_clip("跳中", 25, vec![25, 26], "stop_at_end", vec![]),
        make_clip("落", 30, vec![30, 31], "stop_at_end", vec![]),
        make_clip("落地", 35, vec![35, 36], "end_to_idle", vec![]),
        make_clip(
            "跳招",
            40,
            vec![40, 41, 42, 43, 44],
            "end_to_idle",
            vec![RawAnimationEvent {
                frame: 40,
                controller: "mc_ctrler".into(),
                method: "setBishaAIR".into(),
                args: vec!["空中必杀2".into(), "200".into()],
                condition: None,
            }],
        ),
        make_clip(
            "空中必杀",
            50,
            vec![50, 51, 52],
            "end_to_idle",
            vec![RawAnimationEvent {
                frame: 52,
                controller: "mc_ctrler".into(),
                method: "idle".into(),
                args: vec![],
                condition: None,
            }],
        ),
        make_clip(
            "空中必杀2",
            60,
            vec![60, 61, 62],
            "end_to_idle",
            vec![RawAnimationEvent {
                frame: 60,
                controller: "mc_ctrler".into(),
                method: "addQi".into(),
                args: vec!["7".into()],
                condition: None,
            }],
        ),
    ];
    vars[0].animations.clips = clips;

    // 1. TypedAnimationEvent classification
    let ev = TypedAnimationEvent::from_raw(&RawAnimationEvent {
        frame: 40,
        controller: "mc_ctrler".into(),
        method: "setBishaAIR".into(),
        args: vec!["空中必杀2".into(), "200".into()],
        condition: None,
    });
    assert_eq!(ev.category(), EventCategory::Simulation);

    // 2. Airborne freefall trigger (`"空中必杀"`, default Qi = 100): rejected when Qi < 100, succeeds when Qi >= 100
    let mut sim = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    sim.fighters[0].is_in_air = true;
    sim.fighters[0].is_touch_floor = false;
    sim.fighters[0].state = CharacterMoveState::Falling;
    sim.fighters[0].y_fp = sim.stage.player_bottom_fp - 120 * FP_SCALE;
    sim.fighters[0].qi = 80;

    let bisha_btn = FighterInput {
        bisha_just_pressed: true,
        ..Default::default()
    };
    sim.step_with_assists([bisha_btn, FighterInput::default()], &vars, &[]);
    assert_eq!(
        sim.fighters[0].qi, 80,
        "insufficient Qi must not fire air bisha"
    );
    assert_eq!(sim.fighters[0].state, CharacterMoveState::Falling);

    sim.fighters[0].qi = 150;
    sim.step_with_assists([bisha_btn, FighterInput::default()], &vars, &[]);
    assert_eq!(sim.fighters[0].state, CharacterMoveState::Skill);
    assert_eq!(sim.fighters[0].active_skill_id.as_deref(), Some("空中必杀"));
    assert_eq!(sim.fighters[0].as3_action_state(), 12);
    assert_eq!(sim.fighters[0].qi, 50);
    assert_eq!(sim.fighters[0].air_hit_times_left, 0);

    // 3. Airborne attack/skill cancel into `"空中必杀2"` costing 200 Qi (even when air_hit_times_left == 0)
    let mut sim2 = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    sim2.fighters[0].is_in_air = true;
    sim2.fighters[0].is_touch_floor = false;
    sim2.fighters[0].state = CharacterMoveState::Ascending;
    sim2.fighters[0].y_fp = sim2.stage.player_bottom_fp - 140 * FP_SCALE;
    sim2.fighters[0].vy_fp = -4 * FP_SCALE;
    sim2.fighters[0].qi = 250;

    sim2.step_with_assists(
        [
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
        &[],
    );
    assert_eq!(sim2.fighters[0].active_skill_id.as_deref(), Some("跳招"));
    assert_eq!(sim2.fighters[0].air_hit_times_left, 0);
    assert_eq!(
        sim2.fighters[0].cancel_windows.bisha_air,
        Some(("空中必杀2".to_string(), 200))
    );

    sim2.step_with_assists([bisha_btn, FighterInput::default()], &vars, &[]);
    assert_eq!(
        sim2.fighters[0].active_skill_id.as_deref(),
        Some("空中必杀2")
    );
    assert_eq!(sim2.fighters[0].qi, 57);
    // Cancel windows cleared upon starting bisha_air
    assert!(sim2.fighters[0].cancel_windows.bisha_air.is_none());
}

#[test]
fn just_hit_and_target_in_range_and_get_target_state_match_as3() {
    let Some(mut vars) = load_two_synthetic_variants() else {
        return;
    };

    // Wire a conditional `AddQi(33)` in clip `"砍1"` frame 11 only when `targetInRange([-20, 150])`,
    // and `AddQi(44)` in frame 12 only when `justHit("k1", true)` & `getTargetState() != 0`,
    // and dynamic `SetHitVoField` on `"k2"` when target is Defending (`getTargetState() == 20`).
    vars[0].character.skills.push(SkillDef {
        id: "k_test".into(),
        power: 50,
        hit_type: 1,
        hit_x_fp: 2 * FP_SCALE,
        hit_y_fp: 0,
        hurt_time: 300,
        hurt_type: 0,
        is_break_def: false,
        slow_down_ms: 0,
    });
    vars[0].collision.frames.insert(
        "10".into(),
        FrameCollision {
            hurtboxes: vec![],
            hitboxes: vec![HitboxRect {
                id: "k_test".into(),
                x: 0,
                y: -60,
                w: 90,
                h: 50,
            }],
            ai_sensors: vec![],
            check_rects: vec![],
        },
    );
    vars[0].collision.frames.insert(
        "11".into(),
        FrameCollision {
            hurtboxes: vec![],
            hitboxes: vec![HitboxRect {
                id: "k_test".into(),
                x: 0,
                y: -60,
                w: 90,
                h: 50,
            }],
            ai_sensors: vec![],
            check_rects: vec![],
        },
    );
    vars[0].animations.clips = vec![
        make_clip("站立", 1, vec![1, 2], "stop_at_end", vec![]),
        make_clip(
            "砍1",
            10,
            vec![10, 11, 12],
            "end_to_idle",
            vec![
                RawAnimationEvent {
                    frame: 11,
                    controller: "mc_ctrler".into(),
                    method: "addQi".into(),
                    args: vec!["33".into()],
                    condition: Some(ConditionExpr::TargetInRange {
                        x_min_fp: Some(-20 * FP_SCALE),
                        x_max_fp: Some(150 * FP_SCALE),
                        y_min_fp: None,
                        y_max_fp: None,
                    }),
                },
                RawAnimationEvent {
                    frame: 12,
                    controller: "mc_ctrler".into(),
                    method: "addQi".into(),
                    args: vec!["44".into()],
                    condition: Some(ConditionExpr::And {
                        exprs: vec![
                            ConditionExpr::JustHit {
                                hit_id: "k_test".into(),
                                include_defense: false,
                            },
                            ConditionExpr::TargetStateCmp {
                                op: CmpOp::Eq,
                                value: 21,
                            },
                        ],
                    }),
                },
                RawAnimationEvent {
                    frame: 12,
                    controller: "fighter_ctrler".into(),
                    method: "setHitVoField".into(),
                    args: vec!["k_test".into(), "isBreakDef".into(), "true".into()],
                    condition: Some(ConditionExpr::TargetStateCmp {
                        op: CmpOp::Eq,
                        value: 20,
                    }),
                },
            ],
        ),
    ];

    // 1. Facing-right & facing-left symmetry for targetInRange([-20, 300], [-40, 20])
    let mut sim = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    sim.fighters[0].x_fp = 300 * FP_SCALE;
    sim.fighters[0].y_fp = 500 * FP_SCALE;
    sim.fighters[0].facing_right = true;
    sim.fighters[1].y_fp = 500 * FP_SCALE;

    let rng_x = Some([-20 * FP_SCALE, 300 * FP_SCALE]);
    let rng_y = Some([-40 * FP_SCALE, 20 * FP_SCALE]);

    sim.fighters[1].x_fp = 600 * FP_SCALE; // dx = +300 (boundary in)
    assert!(MatchSimState::eval_target_in_range(
        &sim.fighters,
        0,
        rng_x.map(|r| r[0]),
        rng_x.map(|r| r[1]),
        rng_y.map(|r| r[0]),
        rng_y.map(|r| r[1]),
    ));
    sim.fighters[1].x_fp = 601 * FP_SCALE; // dx = +301 (out)
    assert!(!MatchSimState::eval_target_in_range(
        &sim.fighters,
        0,
        rng_x.map(|r| r[0]),
        rng_x.map(|r| r[1]),
        rng_y.map(|r| r[0]),
        rng_y.map(|r| r[1]),
    ));
    sim.fighters[1].x_fp = 280 * FP_SCALE; // dx = -20 (behind boundary in)
    assert!(MatchSimState::eval_target_in_range(
        &sim.fighters,
        0,
        rng_x.map(|r| r[0]),
        rng_x.map(|r| r[1]),
        None,
        None,
    ));
    sim.fighters[1].x_fp = 279 * FP_SCALE; // dx = -21 (behind boundary out)
    assert!(!MatchSimState::eval_target_in_range(
        &sim.fighters,
        0,
        rng_x.map(|r| r[0]),
        rng_x.map(|r| r[1]),
        None,
        None,
    ));

    // Facing left flips dx sign
    sim.fighters[0].facing_right = false;
    sim.fighters[1].x_fp = 100 * FP_SCALE; // 200px in front (left of facing-left p0)
    assert!(MatchSimState::eval_target_in_range(
        &sim.fighters,
        0,
        Some(-20 * FP_SCALE),
        Some(300 * FP_SCALE),
        None,
        None,
    ));
    // Vertical check
    sim.fighters[1].y_fp = 460 * FP_SCALE; // dy = -40 (in)
    assert!(eval_fighter_condition(
        &sim.fighters,
        0,
        &ConditionExpr::TargetInRange {
            x_min_fp: None,
            x_max_fp: None,
            y_min_fp: Some(-40 * FP_SCALE),
            y_max_fp: Some(20 * FP_SCALE),
        },
        0
    ));
    sim.fighters[1].y_fp = 459 * FP_SCALE; // dy = -41 (out)
    assert!(!eval_fighter_condition(
        &sim.fighters,
        0,
        &ConditionExpr::TargetInRange {
            x_min_fp: None,
            x_max_fp: None,
            y_min_fp: Some(-40 * FP_SCALE),
            y_max_fp: Some(20 * FP_SCALE),
        },
        0
    ));

    // 2. getTargetState integer mapping verification across states
    sim.fighters[1].state = CharacterMoveState::Idle;
    assert_eq!(sim.fighters[1].as3_action_state(), 0);
    sim.fighters[1].state = CharacterMoveState::Attacking;
    assert_eq!(sim.fighters[1].as3_action_state(), 10);
    sim.fighters[1].state = CharacterMoveState::Skill;
    sim.fighters[1].active_skill_id = Some("招1".into());
    assert_eq!(sim.fighters[1].as3_action_state(), 11);
    sim.fighters[1].active_skill_id = Some("空中必杀".into());
    assert_eq!(sim.fighters[1].as3_action_state(), 12);
    sim.fighters[1].active_skill_id = Some("超必杀".into());
    assert_eq!(sim.fighters[1].as3_action_state(), 13);
    sim.fighters[1].state = CharacterMoveState::Falling;
    assert_eq!(sim.fighters[1].as3_action_state(), 14);
    sim.fighters[1].state = CharacterMoveState::Dashing;
    assert_eq!(sim.fighters[1].as3_action_state(), 15);
    sim.fighters[1].state = CharacterMoveState::Defending;
    assert_eq!(sim.fighters[1].as3_action_state(), 20);
    sim.fighters[1].state = CharacterMoveState::Hurt;
    assert_eq!(sim.fighters[1].as3_action_state(), 21);
    sim.fighters[1].state = CharacterMoveState::HurtFlying;
    assert_eq!(sim.fighters[1].as3_action_state(), 22);
    sim.fighters[1].state = CharacterMoveState::HurtDown;
    sim.fighters[1].hurt_fly_state = 4;
    assert_eq!(sim.fighters[1].as3_action_state(), 24);
    sim.fighters[1].state = CharacterMoveState::Dead;
    assert_eq!(sim.fighters[1].as3_action_state(), 30);
    sim.fighters[1].state = CharacterMoveState::WanKai;
    assert_eq!(sim.fighters[1].as3_action_state(), 50);

    // 3. justHit(hit_id, include_defense): hurt vs guarded vs cleared on idle
    sim.fighters[1].last_hurt_hit_id = None;
    sim.fighters[1].last_defense_hit_id = Some("zh21".into());
    assert!(!MatchSimState::eval_just_hit(
        &sim.fighters,
        0,
        "zh21",
        false
    ));
    assert!(MatchSimState::eval_just_hit(&sim.fighters, 0, "zh21", true));
    // AS3 subtlety: if hurtHit is set to something else, defenseHit does NOT match
    sim.fighters[1].last_hurt_hit_id = Some("other".into());
    assert!(!MatchSimState::eval_just_hit(
        &sim.fighters,
        0,
        "zh21",
        true
    ));

    // 4. Full simulation roll: out-of-range miss skips conditional AddQi(33) & AddQi(44)
    let mut sim_miss = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    sim_miss.fighters[0].x_fp = 150 * FP_SCALE;
    sim_miss.fighters[1].x_fp = 650 * FP_SCALE; // 500px away (> 150px)
    sim_miss.step_with_assists(
        [
            FighterInput {
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
        &[],
    );
    for _ in 0..8 {
        sim_miss.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &vars,
            &[],
        );
    }
    assert_eq!(
        sim_miss.fighters[0].qi, 0,
        "out-of-range miss must skip conditional Qi"
    );

    // 5. Full simulation roll: in-range hit triggers BOTH AddQi(33) and AddQi(44) after hit confirms Hurt(21)
    let mut sim_hit = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    sim_hit.fighters[0].x_fp = 300 * FP_SCALE;
    sim_hit.fighters[1].x_fp = 340 * FP_SCALE;
    sim_hit.step_with_assists(
        [
            FighterInput {
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
        &[],
    );
    for _ in 0..8 {
        sim_hit.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &vars,
            &[],
        );
    }
    assert!(
        sim_hit.fighters[0].qi >= 77,
        "in-range + justHit('k_test') & Hurt(21) must grant 33 + 44 Qi, got {}",
        sim_hit.fighters[0].qi
    );
    assert_eq!(
        sim_hit.fighters[1].last_hurt_hit_id.as_deref(),
        Some("k_test")
    );

    // 6. Full simulation roll against Defending opponent triggers `SetHitVoField(k_test.isBreakDef=true)`
    let mut sim_guard = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    sim_guard.fighters[0].x_fp = 300 * FP_SCALE;
    sim_guard.fighters[1].x_fp = 340 * FP_SCALE;
    sim_guard.fighters[1].facing_right = false;
    sim_guard.step_with_assists(
        [
            FighterInput {
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput {
                down: true,
                ..Default::default()
            },
        ],
        &vars,
        &[],
    );
    for _ in 0..8 {
        sim_guard.step_with_assists(
            [
                FighterInput::default(),
                FighterInput {
                    down: true,
                    ..Default::default()
                },
            ],
            &vars,
            &[],
        );
    }
    assert_eq!(
        sim_guard.fighters[0]
            .hit_vo_overrides
            .get("k_test")
            .and_then(|o| o.is_break_def),
        Some(true),
        "Defending(20) target must activate SetHitVoField isBreakDef=true"
    );

    // 7. Attacker timeline event conditional justHit check (`FighterAttackerCtrler::justHit`)
    vars[0].projectiles.attackers.push(AttackerDef {
        id: "atk_cond".into(),
        sprite_id: 999,
        total_frames: 6,
        fps: 30,
        labels: BTreeMap::new(),
        spawn_params: AttackerSpawnParams::default(),
        timeline_events: vec![AttackerTimelineEvent {
            frame: 2,
            method: "move".into(),
            args: vec!["15".into(), "0".into()],
            condition: Some(ConditionExpr::JustHit {
                hit_id: "k_test".into(),
                include_defense: false,
            }),
        }],
        default_spawn_offset: Default::default(),
        hitboxes_by_frame: BTreeMap::new(),
        check_rects_by_frame: BTreeMap::new(),
    });
    vars[0].animations.clips = vec![
        make_clip("站立", 1, vec![1, 2], "stop_at_end", vec![]),
        make_clip(
            "砍1",
            10,
            vec![10, 11],
            "end_to_idle",
            vec![RawAnimationEvent {
                frame: 10,
                controller: "mc_ctrler".into(),
                method: "addAttacker".into(),
                args: vec!["atk_cond".into()],
                condition: None,
            }],
        ),
    ];

    let mut sim_atk_miss = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    sim_atk_miss.step_with_assists(
        [
            FighterInput {
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
        &[],
    );
    for _ in 0..4 {
        sim_atk_miss.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &vars,
            &[],
        );
    }
    assert_eq!(
        sim_atk_miss.projectiles[0].vx_fp, 0,
        "attacker conditional move must NOT run without owner hit confirmation"
    );

    let mut sim_atk_hit = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    sim_atk_hit.fighters[1].last_hurt_hit_id = Some("k_test".into());
    sim_atk_hit.step_with_assists(
        [
            FighterInput {
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
        &[],
    );
    for _ in 0..4 {
        sim_atk_hit.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &vars,
            &[],
        );
    }
    assert_eq!(
        sim_atk_hit.projectiles[0].vx_fp,
        15 * FP_SCALE,
        "attacker conditional move MUST run when owner justHit('k_test') is true"
    );
}
