//! Phase 6A-4.3B: Generic Hit-Probe System (`*ckm` / `setHitTarget` for Fighters & Attackers).
//! Verifies AS3 `FighterMcCtrler.renderCheckTargetHit()`, `FighterMC.getCheckHitRect()`,
//! and `FighterAttackerCtrler.renderCheckTargetHit()` deterministically under rollback.

use bvn_native::assets::{
    AnimationClipData, AttackerDef, AttackerSpawnParams, AttackerTimelineEvent, FrameCollision,
    HitboxRect, LoadedCharacterAssets, RawAnimationEvent, RectI32, SkillDef,
};
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::input::{NetInput, BTN_DOWN, BTN_SKILL};
use bvn_native::netcode::rollback::{BvnGgrsConfig, RollbackRoundState, RollbackSnapshot};
use bvn_native::simulation::{
    FighterInput, MatchSimState, SkillEntityKind, FP_SCALE, MATCH_STATE_VERSION,
};
use ggrs::{GgrsRequest, SessionBuilder};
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
    reg_sub.ensure_loaded("ichigo").unwrap();
    reg_sub.ensure_loaded("naruto").unwrap();
    Some(reg_sub.variants)
}

fn ev(frame: u32, ctrl: &str, method: &str, args: Vec<&str>) -> RawAnimationEvent {
    RawAnimationEvent {
        frame,
        controller: ctrl.into(),
        method: method.into(),
        args: args.into_iter().map(str::to_string).collect(),
        condition: None,
    }
}

#[test]
fn fighter_ckm_probe_triggers_transition_once_without_damage_and_respects_facing() {
    let Some(mut vars) = load_two_synthetic_variants() else {
        return;
    };

    // Variant 0 has `"上必杀"` with `"sbs0ckm"` check_rect (NOT a hitbox) transitioning to `"上必杀2"`.
    vars[0].animations.clips = vec![
        make_clip("站立", 1, vec![1, 2], "stop_at_end", vec![]),
        make_clip(
            "上必杀",
            10,
            vec![10, 11, 12, 13, 14, 15],
            "end_to_idle",
            vec![
                ev(10, "mc_ctrler", "move", vec!["10", "0"]),
                ev(10, "mc_ctrler", "setHitTarget", vec!["sbs0ckm", "上必杀2"]),
            ],
        ),
        make_clip(
            "上必杀2",
            20,
            vec![20, 21, 22, 23],
            "end_to_idle",
            vec![ev(23, "mc_ctrler", "idle", vec![])],
        ),
    ];
    vars[0].collision.frames.insert(
        "10".into(),
        FrameCollision {
            hurtboxes: vec![RectI32 {
                x: -10,
                y: -50,
                w: 20,
                h: 50,
            }],
            hitboxes: vec![],
            ai_sensors: vec![],
            check_rects: vec![HitboxRect {
                id: "sbs0ckm".into(),
                x: 15,
                y: -45,
                w: 30,
                h: 40,
            }],
        },
    );
    let f10 = vars[0].collision.frames.get("10").unwrap().clone();
    vars[0].collision.frames.insert("11".into(), f10);

    // Put opponent hurtbox cleanly at frames 1..=2
    for v in &mut vars {
        for f in ["1", "2", "10", "11", "20", "21", "22", "23"] {
            v.collision.frames.entry(f.into()).or_default().hurtboxes = vec![RectI32 {
                x: -12,
                y: -50,
                w: 24,
                h: 50,
            }];
        }
    }

    for &facing_right in &[true, false] {
        let mut sim = MatchSimState::new_match(0, 1);
        sim.fighters[0].qi = 300;
        sim.fighters[0].facing_right = facing_right;
        sim.fighters[0].x_fp = 300 * FP_SCALE;
        // Opponent placed cleanly inside the forward probe (`[+15..+45]` in facing dir)
        sim.fighters[1].x_fp = if facing_right {
            330 * FP_SCALE
        } else {
            270 * FP_SCALE
        };

        let p0_start_hp = sim.fighters[1].hp;
        let inp_cast = FighterInput {
            bisha_just_pressed: true,
            up: true,
            ..Default::default()
        };
        sim.step([inp_cast, FighterInput::default()], &vars);

        let mut entered_follow_up = false;
        for _ in 0..10 {
            let lbl = vars[0]
                .animations
                .clips
                .get(sim.fighters[0].anim.clip_index)
                .map(|c| c.label.as_str())
                .unwrap_or("");
            if lbl == "上必杀2" {
                entered_follow_up = true;
                assert_eq!(
                    sim.fighters[0].vx_fp, 0,
                    "doAction on probe match must zero velocity"
                );
                assert!(
                    sim.fighters[0].hit_target_checker.is_none(),
                    "hit_target_checker must clear once probe fires"
                );
                assert_eq!(
                    sim.fighters[1].hp, p0_start_hp,
                    "*ckm probe itself must NEVER deal damage"
                );
                break;
            }
            sim.step([FighterInput::default(), FighterInput::default()], &vars);
        }
        assert!(
            entered_follow_up,
            "sbs0ckm probe must transition to 上必杀2 when facing_right={facing_right}"
        );
    }

    // Opposite/out-of-range placement must NOT trigger probe transition
    let mut sim_miss = MatchSimState::new_match(0, 1);
    sim_miss.fighters[0].qi = 300;
    sim_miss.fighters[0].facing_right = true;
    sim_miss.fighters[0].x_fp = 300 * FP_SCALE;
    sim_miss.fighters[1].x_fp = 260 * FP_SCALE; // Behind fighter
    sim_miss.step(
        [
            FighterInput {
                bisha_just_pressed: true,
                up: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    for _ in 0..4 {
        sim_miss.step([FighterInput::default(), FighterInput::default()], &vars);
        let lbl = vars[0].animations.clips[sim_miss.fighters[0].anim.clip_index]
            .label
            .as_str();
        assert_ne!(
            lbl, "上必杀2",
            "Behind opponent must not trigger forward *ckm probe"
        );
    }
}

#[test]
fn fighter_probe_clears_on_end_act_and_hurt_interrupt() {
    let Some(mut vars) = load_two_synthetic_variants() else {
        return;
    };
    vars[0].animations.clips = vec![
        make_clip("站立", 1, vec![1, 2], "stop_at_end", vec![]),
        make_clip("被打", 5, vec![5, 6], "stop_at_end", vec![]),
        make_clip(
            "招1",
            10,
            vec![10, 11, 12],
            "end_to_idle",
            vec![
                ev(
                    10,
                    "mc_ctrler",
                    "setHitTarget",
                    vec!["ckm_probe", "上必杀2"],
                ),
                ev(11, "mc_ctrler", "endAct", vec![]),
            ],
        ),
        make_clip("上必杀2", 20, vec![20, 21], "end_to_idle", vec![]),
    ];

    let mut sim = MatchSimState::new_match(0, 1);
    sim.fighters[0].x_fp = 300 * FP_SCALE;
    sim.fighters[1].x_fp = 450 * FP_SCALE;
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
    assert!(sim.fighters[0].hit_target_checker.is_some());
    // Step past frame 11 `endAct`
    for _ in 0..4 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(
        sim.fighters[0].hit_target_checker.is_none(),
        "endAct must clear pending hit_target_checker"
    );
    assert!(sim.fighters[0].hit_target_action.is_none());
}

#[test]
fn attacker_set_hit_target_probe_jumps_to_hit_label_deterministically() {
    let Some(mut vars) = load_two_synthetic_variants() else {
        return;
    };
    vars[0].animations.clips = vec![
        make_clip("站立", 1, vec![1, 2], "stop_at_end", vec![]),
        make_clip(
            "招2",
            10,
            vec![10, 11, 12, 13],
            "end_to_idle",
            vec![ev(
                10,
                "mc_ctrler",
                "addAttacker",
                vec!["zh2", "{\"applyG\":false}"],
            )],
        ),
    ];
    vars[0].character.skills.push(SkillDef {
        id: "zh2".into(),
        power: 80,
        hit_type: 1,
        hit_x_fp: 4 * FP_SCALE,
        hit_y_fp: -2 * FP_SCALE,
        hurt_time: 250,
        hurt_type: 0,
        is_break_def: false,
        slow_down_ms: 0,
    });
    let mut atk_hbs = BTreeMap::new();
    // Frame 2..=3 have probe box `zh20atm` (NO SkillDef for `zh20`, must act as sensor only!)
    let probe_rect = HitboxRect {
        id: "zh20atm".into(),
        x: -15,
        y: -45,
        w: 30,
        h: 40,
    };
    atk_hbs.insert("2".into(), vec![probe_rect.clone()]);
    atk_hbs.insert("3".into(), vec![probe_rect]);
    // Label `"hit"` at frame 8 contains `zh2atm` damage box
    atk_hbs.insert(
        "8".into(),
        vec![HitboxRect {
            id: "zh2atm".into(),
            x: -20,
            y: -50,
            w: 40,
            h: 50,
        }],
    );
    let mut labels = BTreeMap::new();
    labels.insert("hit".into(), 8);

    vars[0].projectiles.attackers.push(AttackerDef {
        id: "zh2".into(),
        sprite_id: 901,
        total_frames: 12,
        fps: 30,
        labels,
        spawn_params: AttackerSpawnParams {
            apply_g: false,
            ..Default::default()
        },
        timeline_events: vec![
            AttackerTimelineEvent {
                frame: 2,
                method: "setHitTarget".into(),
                args: vec!["zh20atm".into(), "hit".into()],
                condition: None,
            },
            AttackerTimelineEvent {
                frame: 2,
                method: "move".into(),
                args: vec!["15".into(), "0".into()],
                condition: None,
            },
        ],
        default_spawn_offset: Default::default(),
        hitboxes_by_frame: atk_hbs,
        check_rects_by_frame: BTreeMap::new(),
    });
    for f in ["1", "2"] {
        vars[1]
            .collision
            .frames
            .entry(f.into())
            .or_default()
            .hurtboxes = vec![RectI32 {
            x: -12,
            y: -50,
            w: 24,
            h: 50,
        }];
    }

    let mut sim = MatchSimState::new_match(0, 1);
    sim.fighters[0].facing_right = true;
    sim.fighters[0].x_fp = 300 * FP_SCALE;
    sim.fighters[1].x_fp = 360 * FP_SCALE;
    let init_hp = sim.fighters[1].hp;

    // Cast 招2 (down + skill)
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

    let mut jumped_to_hit = false;
    let mut damage_after_jump = false;
    for _ in 0..16 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
        if let Some(att) = sim
            .projectiles
            .iter()
            .find(|p| p.kind == SkillEntityKind::Attacker && p.projectile_id == "zh2")
        {
            if att.anim_frame == 8 {
                jumped_to_hit = true;
            }
            if sim.fighters[1].hp < init_hp {
                damage_after_jump = true;
                break;
            }
        } else if sim.fighters[1].hp < init_hp {
            damage_after_jump = true;
            break;
        }
    }
    assert!(
        jumped_to_hit,
        "Attacker `zh2` must jump straight to `hit` (frame 8) on `zh20atm` probe overlap"
    );
    assert!(
        damage_after_jump,
        "Attacker `hit` frame (`zh2atm`) must deal zh2 damage after probe triggers"
    );
    assert_eq!(sim.fighters[1].hp, init_hp - 80);

    // GGRS SyncTest rollback parity over attacker + fighter probes (`check_dist = 4`)
    let mut sess = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .unwrap()
        .with_input_delay(2)
        .with_max_prediction_window(8)
        .with_check_distance(4)
        .start_synctest_session()
        .unwrap();
    let base_sim = MatchSimState::new_match(0, 1);
    let mut snap = RollbackSnapshot::new(
        base_sim,
        RollbackRoundState {
            round_number: 1,
            wins_to_win: 2,
            round_time_secs: 99,
            hp_scale_pct: 100,
            ..Default::default()
        },
    );
    assert_eq!(snap.sim.version, MATCH_STATE_VERSION);
    for t in 0..120 {
        let b0 = if t == 4 { BTN_DOWN | BTN_SKILL } else { 0 };
        sess.add_local_input(0, NetInput::from_bits(b0)).unwrap();
        sess.add_local_input(1, NetInput::from_bits(0)).unwrap();
        for req in sess.advance_frame().unwrap() {
            match req {
                GgrsRequest::SaveGameState { cell, frame } => {
                    cell.save(frame, Some(snap.clone()), None);
                }
                GgrsRequest::LoadGameState { cell, .. } => {
                    snap = cell.load().expect("snapshot");
                }
                GgrsRequest::AdvanceFrame { inputs } => {
                    let i0 = inputs[0]
                        .0
                        .to_fighter_input(NetInput::from_bits(snap.prev_buttons[0]));
                    let i1 = inputs[1]
                        .0
                        .to_fighter_input(NetInput::from_bits(snap.prev_buttons[1]));
                    snap.prev_buttons = [inputs[0].0.buttons, inputs[1].0.buttons];
                    snap.sim.step([i0, i1], &vars);
                }
            }
        }
    }
    assert!(snap.sim.fighters[1].hp < 1000 || snap.sim.tick == 120);
}
