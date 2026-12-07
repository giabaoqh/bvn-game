//! Phase 6A-5.1D: `setHurtAction` Counter-Intercept Mechanics, Window Lifecycle & Rollback Parity.

use bvn_native::animation::{EventCategory, TypedAnimationEvent};
use bvn_native::assets::{
    AnimationClipData, FrameCollision, HitboxRect, LoadedCharacterAssets, RawAnimationEvent,
    RectI32,
};
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::input::NetInput;
use bvn_native::netcode::rollback::{
    BvnGgrsConfig, RollbackGameHost, RollbackRoundState, RollbackSnapshot,
};
use bvn_native::simulation::{FighterInput, MatchSimState, FP_SCALE};
use ggrs::SessionBuilder;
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

fn counter_test_variants() -> Vec<LoadedCharacterAssets> {
    let reg = CharacterRegistry::discover_metadata_only(Path::new("generated/characters"))
        .expect("discover");
    let mut sub = CharacterRegistry::from_summaries(reg.summaries);
    sub.ensure_loaded("ichigo").unwrap();
    sub.ensure_loaded("naruto").unwrap();
    let mut vars = sub.variants;

    // Variant 0 (Defender / Counter fighter): `招2` arms `setHurtAction("招21")` at frame 12..18, clears at 19.
    vars[0].animations.clips = vec![
        make_clip("站立", vec![1, 2], "loop_from_start", vec![]),
        make_clip("走", vec![3, 4], "loop_from_start", vec![]),
        make_clip(
            "招2",
            vec![10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20],
            "once",
            vec![
                RawAnimationEvent {
                    frame: 12,
                    controller: "mc_ctrler".into(),
                    method: "setHurtAction".into(),
                    args: vec!["招21".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 19,
                    controller: "mc_ctrler".into(),
                    method: "endAct".into(),
                    args: vec![],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 20,
                    controller: "mc_ctrler".into(),
                    method: "idle".into(),
                    args: vec![],
                    condition: None,
                },
            ],
        ),
        make_clip(
            "招21",
            vec![30, 31, 32, 33, 34, 35],
            "once",
            vec![
                RawAnimationEvent {
                    frame: 32,
                    controller: "mc_ctrler".into(),
                    method: "setHit".into(),
                    args: vec!["s2_counter".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 35,
                    controller: "mc_ctrler".into(),
                    method: "endAct".into(),
                    args: vec![],
                    condition: None,
                },
            ],
        ),
        make_clip("被打", vec![40, 41, 42], "once", vec![]),
        make_clip("防御", vec![45, 46], "loop_from_start", vec![]),
    ];
    vars[0].collision.frames.clear();
    for f in [
        1u32, 2, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 30, 31, 32, 33, 34, 35, 40, 41, 42,
    ] {
        let hurt = vec![RectI32 {
            x: -25,
            y: -80,
            w: 50,
            h: 80,
        }];
        let hitboxes = if f == 32 {
            vec![HitboxRect {
                id: "s2_counteratm".into(),
                x: -20,
                y: -80,
                w: 90,
                h: 80,
            }]
        } else {
            vec![]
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
    vars[0].character.skills.retain(|s| s.id != "s2_counter");
    vars[0].character.skills.push(bvn_native::assets::SkillDef {
        id: "s2_counter".into(),
        power: 90,
        hit_type: 1,
        hit_x_fp: 4 * FP_SCALE,
        hit_y_fp: 0,
        hurt_time: 400,
        hurt_type: 0,
        is_break_def: false,
        slow_down_ms: 0,
    });

    // Variant 1 (Attacker): `砍1` hits with `power=100`
    vars[1].animations.clips = vec![
        make_clip("站立", vec![1, 2], "loop_from_start", vec![]),
        make_clip(
            "砍1",
            vec![50, 51, 52, 53],
            "once",
            vec![
                RawAnimationEvent {
                    frame: 51,
                    controller: "mc_ctrler".into(),
                    method: "setHit".into(),
                    args: vec!["k1_atk".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 53,
                    controller: "mc_ctrler".into(),
                    method: "endAct".into(),
                    args: vec![],
                    condition: None,
                },
            ],
        ),
        make_clip("被打", vec![60, 61, 62], "once", vec![]),
    ];
    vars[1].collision.frames.clear();
    for f in [1u32, 2, 50, 51, 52, 53, 60, 61, 62] {
        let hurt = vec![RectI32 {
            x: -25,
            y: -80,
            w: 50,
            h: 80,
        }];
        let hitboxes = if f == 51 {
            vec![HitboxRect {
                id: "k1_atkatm".into(),
                x: -80,
                y: -80,
                w: 110,
                h: 80,
            }]
        } else {
            vec![]
        };
        vars[1].collision.frames.insert(
            f.to_string(),
            FrameCollision {
                hurtboxes: hurt,
                hitboxes,
                ai_sensors: vec![],
                check_rects: vec![],
            },
        );
    }
    vars[1].character.skills.retain(|s| s.id != "k1_atk");
    vars[1].character.skills.push(bvn_native::assets::SkillDef {
        id: "k1_atk".into(),
        power: 100,
        hit_type: 1,
        hit_x_fp: 2 * FP_SCALE,
        hit_y_fp: 0,
        hurt_time: 300,
        hurt_type: 0,
        is_break_def: false,
        slow_down_ms: 0,
    });

    vars
}

#[test]
fn counter_intercepts_in_window_deals_zero_damage_and_grants_qi() {
    let vars = counter_test_variants();
    let mut sim = MatchSimState::new_match(0, 1);
    sim.fighters[0].x_fp = 300 * FP_SCALE;
    sim.fighters[1].x_fp = 330 * FP_SCALE;
    sim.fighters[0].facing_right = true;
    sim.fighters[1].facing_right = false;
    sim.fighters[0].qi = 0;

    // P1 casts `招2` (down + skill) which arms `setHurtAction("招21")` at frame 12 (tick 5).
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
    for _ in 0..5 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert_eq!(sim.fighters[0].hurt_action.as_deref(), Some("招21"));
    assert_eq!(sim.fighters[0].as3_action_state(), 16);

    let hp_before = sim.fighters[0].hp;
    // P2 attacks with `砍1`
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
    let mut counter_triggered = false;
    for _ in 0..8 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
        let lbl = vars[0]
            .animations
            .clips
            .get(sim.fighters[0].anim.clip_index)
            .map(|c| c.label.as_str())
            .unwrap_or("");
        if lbl == "招21" {
            counter_triggered = true;
            assert_eq!(
                sim.fighters[0].hp, hp_before,
                "counter trigger must take 0 damage"
            );
            assert!(
                sim.fighters[0].hurt_action.is_none(),
                "triggered counter must consume hurt_action slot"
            );
            assert_eq!(
                sim.fighters[0].qi, 8,
                "counter trigger must grant min(20, power*8/100) Qi per FighterMain.as:576"
            );
            break;
        }
    }
    assert!(
        counter_triggered,
        "setHurtAction must intercept into `招21`"
    );
}

#[test]
fn counter_not_triggered_before_arm_or_after_end_act_and_can_be_interrupted_once_consumed() {
    let vars = counter_test_variants();

    // Case A: Hit at frame 10..11 BEFORE `setHurtAction` at frame 12 -> takes full damage
    let mut early = MatchSimState::new_match(0, 1);
    early.fighters[0].x_fp = 300 * FP_SCALE;
    early.fighters[1].x_fp = 330 * FP_SCALE;
    early.fighters[1].facing_right = false;
    early.step(
        [
            FighterInput {
                down: true,
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput {
                attack_just_pressed: true,
                ..Default::default()
            },
        ],
        &vars,
    );
    for _ in 0..4 {
        early.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(
        early.fighters[0].hp < early.fighters[0].hp_max,
        "hit before setHurtAction frame must deal normal damage"
    );

    // Case B: Let `招2` finish through `endAct` -> `hurt_action` is cleared, subsequent hit hurts normally
    let mut expired = MatchSimState::new_match(0, 1);
    expired.fighters[0].x_fp = 300 * FP_SCALE;
    expired.fighters[1].x_fp = 330 * FP_SCALE;
    expired.fighters[1].facing_right = false;
    expired.step(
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
    for _ in 0..24 {
        expired.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(
        expired.fighters[0].hurt_action.is_none(),
        "endAct must clear hurt_action"
    );
    let hp_after_end = expired.fighters[0].hp;
    expired.step(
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
        expired.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(
        expired.fighters[0].hp < hp_after_end,
        "expired counter window must not block later hits"
    );

    // Case C: `hurt_action` field affects state_hash() for rollback safety
    let mut s1 = MatchSimState::new_match(0, 1);
    let mut s2 = s1.clone();
    s2.fighters[0].hurt_action = Some("招21".into());
    assert_ne!(s1.state_hash(), s2.state_hash());
    assert_eq!(s2.fighters[0].as3_action_state(), 16);
    assert_ne!(s1.fighters[0].as3_action_state(), 16);
    s1.fighters[0].hurt_action = Some("招21".into());
    assert_eq!(s1.state_hash(), s2.state_hash());
}

#[test]
fn counter_rollback_synctest_matches_linear_execution() {
    let vars = counter_test_variants();
    let mut linear = MatchSimState::new_match(0, 1);
    linear.fighters[0].x_fp = 300 * FP_SCALE;
    linear.fighters[1].x_fp = 330 * FP_SCALE;
    linear.fighters[1].facing_right = false;

    let mut session = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .unwrap()
        .with_input_delay(0)
        .with_max_prediction_window(8)
        .with_check_distance(4)
        .start_synctest_session()
        .unwrap();

    let rs = RollbackRoundState::default();
    let mut host = RollbackGameHost::new(RollbackSnapshot::new(linear.clone(), rs));

    let mut prev0 = NetInput::default();
    let mut prev1 = NetInput::default();
    for f in 0..40u32 {
        let n0 = if f == 2 {
            NetInput {
                buttons: bvn_native::netcode::input::BTN_DOWN
                    | bvn_native::netcode::input::BTN_SKILL,
            }
        } else {
            NetInput::default()
        };
        let n1 = if f == 6 {
            NetInput {
                buttons: bvn_native::netcode::input::BTN_ATTACK,
            }
        } else {
            NetInput::default()
        };

        let i0 = n0.to_fighter_input(prev0);
        let i1 = n1.to_fighter_input(prev1);
        prev0 = n0;
        prev1 = n1;
        linear.step([i0, i1], &vars);

        session.add_local_input(0, n0).unwrap();
        session.add_local_input(1, n1).unwrap();
        let reqs = session.advance_frame().unwrap();
        host.process_requests(reqs, &vars, &[]);
    }
    assert_eq!(host.snapshot.sim.state_hash(), linear.state_hash());
}

#[test]
fn real_counter_bundles_decode_set_hurt_action_cleanly() {
    let chars_dir = Path::new("generated/characters");
    let expected = [
        ("byakuya_bankai", "招31"),
        ("kenpachi", "招21"),
        ("itachi_old", "招21"),
        ("ichigo_vizored_half", "招22"),
        ("orihime", "招22"),
        ("aizen", "砍技12"),
    ];
    for (cid, counter_target) in expected {
        if !chars_dir.join(cid).join("character.json").is_file() {
            continue;
        }
        let mut reg = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
        let idx = reg.ensure_loaded(cid).unwrap();
        let loaded = &reg.variants[idx];
        let mut saw_counter = false;
        for clip in &loaded.animations.clips {
            for ev in &clip.events {
                let typed = TypedAnimationEvent::from_raw(ev);
                assert_ne!(
                    typed.category(),
                    EventCategory::Unsupported,
                    "{cid}: {ev:?}"
                );
                if let TypedAnimationEvent::SetHurtAction { target_clip } = typed {
                    if target_clip == counter_target {
                        saw_counter = true;
                    }
                }
            }
        }
        assert!(
            saw_counter,
            "bundle `{cid}` must decode SetHurtAction(\"{counter_target}\")"
        );
    }
}
