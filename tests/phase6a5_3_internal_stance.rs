//! Phase 6A-5.3D: Reversible Internal Stance State Machine (`SwitchInternalStance`),
//! `须作能乎_40::frame1` entry checks (`beHit`, `energy < 20 || overload`),
//! `FighterIsInAir`, `FighterSpeedCmp`, `OwnerActionStateCmp`, `SetDefense`, `SetBeHitFlag` & Cleanup.

use bvn_native::animation::{EventCategory, TypedAnimationEvent};
use bvn_native::assets::{
    AnimationClipData, AtlasFile, AtlasFrameEntry, CmpOp, CollisionFile, ConditionExpr,
    InternalStanceDef, LoadedCharacterAssets, MovementStats, PointI32, ProjectilesFile,
    RawAnimationEvent, SkillDef, SoundCuesFile,
};
use bvn_native::character::CharacterRegistry;
use bvn_native::simulation::{
    eval_fighter_condition_full, CharacterMoveState, FighterInput, MatchSimState, StageSimConfig,
    FP_SCALE,
};
use std::collections::BTreeMap;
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

fn synthetic_stance_variants() -> Option<Vec<LoadedCharacterAssets>> {
    let dir = Path::new("generated/characters");
    if !dir.join("ichigo/character.json").is_file() {
        return None;
    }
    let reg = CharacterRegistry::discover_metadata_only(dir).ok()?;
    let mut sub = CharacterRegistry::from_summaries(reg.summaries);
    sub.ensure_loaded("ichigo").ok()?;
    sub.ensure_loaded("naruto").ok()?;
    let mut vars = sub.variants;

    // Base stance (`root_frame = 2`, `speed = 12 * 256`) -> `招2` enters stance `3` if energy > 30
    vars[0].character.root_frame = 2;
    vars[0].character.movement.speed = 12 * FP_SCALE;
    vars[0].animations.clips = vec![
        make_clip("站立", vec![1, 2], "loop_from_start", vec![]),
        make_clip(
            "招2",
            vec![10, 11],
            "end_to_idle",
            vec![
                RawAnimationEvent {
                    frame: 10,
                    controller: "mc_ctrler".into(),
                    method: "endAct".into(),
                    args: vec![],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 11,
                    controller: "main_mc".into(),
                    method: "gotoAndStop".into(),
                    args: vec!["3".into()],
                    condition: Some(ConditionExpr::Not {
                        expr: Box::new(ConditionExpr::FighterEnergyCmp {
                            op: CmpOp::Le,
                            value_fp: 30 * FP_SCALE,
                        }),
                    }),
                },
            ],
        ),
        make_clip(
            "砍技1",
            vec![30, 31],
            "end_to_idle",
            vec![
                RawAnimationEvent {
                    frame: 30,
                    controller: "mc_ctrler".into(),
                    method: "endAct".into(),
                    args: vec![],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 31,
                    controller: "main_mc".into(),
                    method: "gotoAndStop".into(),
                    args: vec!["3".into()],
                    condition: None,
                },
            ],
        ),
        make_clip(
            "招1",
            vec![20, 21],
            "end_to_idle",
            vec![
                RawAnimationEvent {
                    frame: 20,
                    controller: "mc_ctrler".into(),
                    method: "setDefense".into(),
                    args: vec![],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 21,
                    controller: "timeline".into(),
                    method: "setTimelineVar".into(),
                    args: vec!["fast_base".into(), "1".into()],
                    condition: Some(ConditionExpr::FighterSpeedCmp {
                        op: CmpOp::Eq,
                        value_fp: 12 * FP_SCALE,
                    }),
                },
            ],
        ),
    ];

    // Stance 3 (`须作能乎_40` equivalent: `speed = 10 * 256`, `start_steel_body = true`)
    let mut st_frames = BTreeMap::new();
    for f in [1u32, 2, 3, 48, 49, 50] {
        st_frames.insert(
            f.to_string(),
            AtlasFrameEntry {
                empty: true,
                hash: None,
                w: 0,
                h: 0,
                pivot_x: 0,
                pivot_y: 0,
                offset_x: 0,
                offset_y: 0,
                page: None,
                x: 0,
                y: 0,
            },
        );
    }
    let st_clips = vec![
        make_clip(
            "站立",
            vec![1, 2, 3],
            "loop_from_start",
            vec![
                RawAnimationEvent {
                    frame: 1,
                    controller: "main_mc".into(),
                    method: "gotoAndStop".into(),
                    args: vec!["2".into()],
                    condition: Some(ConditionExpr::FighterBeHit),
                },
                RawAnimationEvent {
                    frame: 1,
                    controller: "mc_ctrler".into(),
                    method: "setBeHit".into(),
                    args: vec!["false".into()],
                    condition: Some(ConditionExpr::FighterBeHit),
                },
                RawAnimationEvent {
                    frame: 1,
                    controller: "main_mc".into(),
                    method: "gotoAndStop".into(),
                    args: vec!["2".into()],
                    condition: Some(ConditionExpr::And {
                        exprs: vec![
                            ConditionExpr::Not {
                                expr: Box::new(ConditionExpr::FighterBeHit),
                            },
                            ConditionExpr::Or {
                                exprs: vec![
                                    ConditionExpr::FighterEnergyCmp {
                                        op: CmpOp::Lt,
                                        value_fp: 20 * FP_SCALE,
                                    },
                                    ConditionExpr::FighterEnergyOverload,
                                ],
                            },
                        ],
                    }),
                },
            ],
        ),
        make_clip(
            "瞬步",
            vec![48, 49, 50],
            "end_to_idle",
            vec![
                RawAnimationEvent {
                    frame: 48,
                    controller: "fighter_ctrler".into(),
                    method: "addEnergy".into(),
                    args: vec!["-20".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 49,
                    controller: "main_mc".into(),
                    method: "gotoAndStop".into(),
                    args: vec!["2".into()],
                    condition: None,
                },
            ],
        ),
    ];

    vars[0].internal_stances = vec![InternalStanceDef {
        root_frame: 3,
        sprite_id: 807,
        name: "form_susanoo".into(),
        start_steel_body: true,
        defense_type: 1,
        movement: MovementStats {
            speed: 10 * FP_SCALE,
            jump_power: 17 * FP_SCALE,
            heavy: 4 * FP_SCALE,
            jump_times: 2,
            air_hit_times: 1,
        },
        skills: vec![SkillDef {
            id: "k1".into(),
            power: 90,
            hit_type: 2,
            hit_x_fp: 4 * FP_SCALE,
            hit_y_fp: 0,
            hurt_time: 400,
            hurt_type: 0,
            is_break_def: false,
            slow_down_ms: 0,
        }],
        clips: st_clips,
        enter_events: vec![RawAnimationEvent {
            frame: 1,
            controller: "main_mc".into(),
            method: "gotoAndStop".into(),
            args: vec!["2".into()],
            condition: Some(ConditionExpr::Or {
                exprs: vec![
                    ConditionExpr::FighterEnergyCmp {
                        op: CmpOp::Lt,
                        value_fp: 20 * FP_SCALE,
                    },
                    ConditionExpr::FighterEnergyOverload,
                ],
            }),
        }],
        collision: CollisionFile {
            character_id: vars[0].character.id.clone(),
            coordinate_space: "character_origin_pixels".into(),
            frames: BTreeMap::new(),
        },
        atlas: AtlasFile {
            character_id: vars[0].character.id.clone(),
            max_page_size: 2048,
            padding: 2,
            canvas_origin: PointI32 { x: 0, y: 0 },
            pages: vec![],
            frames: st_frames,
        },
        projectiles: ProjectilesFile::default(),
        projectile_atlas: None,
        sound_cues: SoundCuesFile::default(),
        gameplay_fingerprint_sha256: "deadbeef".into(),
    }];

    Some(vars)
}

#[test]
fn two_way_internal_stance_switching_preserves_resources_and_bounces_when_low_energy() {
    let Some(vars) = synthetic_stance_variants() else {
        return;
    };

    // 1. Verify TypedAnimationEvent classification
    let ev_sw = TypedAnimationEvent::from_raw(&RawAnimationEvent {
        frame: 1,
        controller: "main_mc".into(),
        method: "gotoAndStop".into(),
        args: vec!["3".into()],
        condition: None,
    });
    assert_eq!(ev_sw.category(), EventCategory::Simulation);

    // 2. Normal entry: energy = 80 (> 30) -> `招2` enters stance 3 (`form_susanoo`), preserves HP/Qi/pos, enables steel body
    let mut sim = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    sim.fighters[0].hp = 777;
    sim.fighters[0].qi = 150;
    sim.fighters[0].x_fp = -42 * FP_SCALE;
    sim.fighters[0].energy_fp = 80 * FP_SCALE;

    sim.step(
        [
            FighterInput {
                down: true,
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
        sim.fighters[0].active_stance_frame, 3,
        "must switch into Susanoo stance 3"
    );
    assert!(
        sim.fighters[0].is_steel_body,
        "Susanoo stance enables hyper-armor"
    );
    assert_eq!(sim.fighters[0].hp, 777);
    assert_eq!(sim.fighters[0].qi, 150);
    assert_eq!(sim.fighters[0].x_fp, -42 * FP_SCALE);

    // 3. Stance movement uses stance 3 speed (10 * 256), distinct from base stance (12 * 256).
    // Step 1 sets vx_fp in `render_floor_action`; step 2 integrates `render_velocity`.
    sim.step(
        [
            FighterInput {
                right: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    assert_eq!(sim.fighters[0].vx_fp, 10 * FP_SCALE);
    let x_before = sim.fighters[0].x_fp;
    sim.step(
        [
            FighterInput {
                right: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    assert_eq!(sim.fighters[0].x_fp - x_before, 10 * FP_SCALE / 2);

    // 4. Dash inside stance 3 triggers `parent.gotoAndStop(2)` -> returns cleanly to base stance (`0`)
    sim.step(
        [
            FighterInput {
                dash_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    for _ in 0..10 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert_eq!(
        sim.fighters[0].active_stance_frame, 0,
        "dash in Susanoo exits back to base stance 2"
    );
    assert!(
        !sim.fighters[0].is_steel_body,
        "returning to base stance clears steel body"
    );

    // 5. Blocked re-entry when energy_overload == true (`down + attack` -> 砍技1 -> `enter_events` bounces back to 2)
    sim.fighters[0].energy_overload = true;
    sim.fighters[0].energy_fp = 10 * FP_SCALE;
    sim.fighters[0].energy_add_gap = 20;
    sim.step(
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
    for _ in 0..8 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert_eq!(
        sim.fighters[0].active_stance_frame, 0,
        "overload bounce must return Susanoo immediately back to base stance 2"
    );
    assert!(!sim.fighters[0].is_steel_body);
}

// Compile-time check for new ConditionExpr variants without needing private sim methods
#[test]
fn self_is_in_air_speed_cmp_and_owner_action_state_evaluate_against_self() {
    let Some(vars) = synthetic_stance_variants() else {
        return;
    };
    let mut sim = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &vars,
        &[],
    );
    // Opponent airborne, caster grounded => FighterIsInAir MUST be false (never confused with TargetIsInAir!)
    sim.fighters[1].is_in_air = true;
    sim.fighters[0].is_in_air = false;
    assert!(!eval_fighter_condition_full(
        &sim.fighters,
        &[],
        &vars,
        0,
        &ConditionExpr::FighterIsInAir,
        0
    ));
    assert!(eval_fighter_condition_full(
        &sim.fighters,
        &[],
        &vars,
        0,
        &ConditionExpr::TargetIsInAir,
        0
    ));

    sim.fighters[0].is_in_air = true;
    assert!(eval_fighter_condition_full(
        &sim.fighters,
        &[],
        &vars,
        0,
        &ConditionExpr::FighterIsInAir,
        0
    ));

    // FighterSpeedCmp uses active stance speed (12 in base, 10 in stance 3)
    let cmp_12 = ConditionExpr::FighterSpeedCmp {
        op: CmpOp::Eq,
        value_fp: 12 * FP_SCALE,
    };
    let cmp_10 = ConditionExpr::FighterSpeedCmp {
        op: CmpOp::Eq,
        value_fp: 10 * FP_SCALE,
    };
    assert!(eval_fighter_condition_full(
        &sim.fighters,
        &[],
        &vars,
        0,
        &cmp_12,
        0
    ));
    sim.fighters[0].active_stance_frame = 3;
    assert!(eval_fighter_condition_full(
        &sim.fighters,
        &[],
        &vars,
        0,
        &cmp_10,
        0
    ));

    // OwnerActionStateCmp reads caster `as3_action_state()`
    sim.fighters[0].state = CharacterMoveState::Idle;
    assert!(eval_fighter_condition_full(
        &sim.fighters,
        &[],
        &vars,
        0,
        &ConditionExpr::OwnerActionStateCmp {
            op: CmpOp::Eq,
            value: 0,
        },
        0
    ));
    sim.fighters[0].state = CharacterMoveState::Dashing;
    assert!(eval_fighter_condition_full(
        &sim.fighters,
        &[],
        &vars,
        0,
        &ConditionExpr::OwnerActionStateCmp {
            op: CmpOp::Eq,
            value: 15,
        },
        0
    ));
}
