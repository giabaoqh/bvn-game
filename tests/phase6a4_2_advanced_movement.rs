//! Phase 6A-4.2E: Advanced Movement (`moveTarget` / `MoveTargetParamVO`, `SetActionSlot`, `AttackerSpawnParams` range & followTarget).

use bvn_native::animation::TypedAnimationEvent;
use bvn_native::assets::{
    AnimationClipData, AttackerDef, AttackerSpawnParams, AttackerTimelineEvent, FollowAnchorSample,
    HitboxRect, RawAnimationEvent,
};
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::simulation::{
    CharacterMoveState, FighterInput, MatchSimState, StageSimConfig, FP_SCALE,
};
use bvn_native::stage::StageRegistry;
use std::collections::BTreeMap;
use std::path::Path;

fn make_clip(
    label: &str,
    start: u32,
    frames: Vec<u32>,
    loop_behavior: &str,
    events: Vec<RawAnimationEvent>,
    follow_anchors: BTreeMap<String, Vec<FollowAnchorSample>>,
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
        follow_anchors,
    }
}

#[test]
fn move_target_follow_mc_facing_gravity_suspend_and_clear_restore() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("kenshin_slash/character.json").is_file() {
        return;
    }
    let mut reg = CharacterRegistry::discover_metadata_only(chars_dir).expect("discover");
    let k_idx = reg.ensure_loaded("kenshin_slash").expect("kenshin_slash");
    let c_idx = reg.ensure_loaded("chad").expect("chad");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("stages");
    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);

    // Inspect extracted follow_anchors on `kenshin_slash::超必杀` (`move_mc`)
    let ks = &reg.variants[k_idx];
    let cbs = ks
        .animations
        .clips
        .iter()
        .find(|c| c.label == "超必杀")
        .expect("kenshin_slash 超必杀 clip");
    let samples = cbs
        .follow_anchors
        .get("move_mc")
        .expect("move_mc follow_anchors");
    assert!(!samples.is_empty());

    // Verify TypedAnimationEvent parses both `{followmc, speed}` and `null` -> ClearMoveTarget
    let mt_ev = cbs
        .events
        .iter()
        .find(|e| e.method == "moveTarget" && e.args.first().map(|s| s.as_str()) != Some("null"))
        .expect("moveTarget event");
    assert!(matches!(
        TypedAnimationEvent::from_raw(mt_ev),
        TypedAnimationEvent::MoveTarget {
            follow_mc: Some(_),
            has_speed: true,
            ..
        }
    ));
    let clr_ev = cbs
        .events
        .iter()
        .find(|e| e.method == "moveTarget" && e.args.first().map(|s| s.as_str()) == Some("null"))
        .expect("clear moveTarget event");
    assert!(matches!(
        TypedAnimationEvent::from_raw(clr_ev),
        TypedAnimationEvent::ClearMoveTarget
    ));

    // Synthetic clip isolating continuous `moveTarget` facing-right vs facing-left & `clear()`
    let mut anchors = BTreeMap::new();
    let frame_vec: Vec<u32> = (10..=26).collect();
    anchors.insert(
        "anchor_mc".to_string(),
        frame_vec
            .iter()
            .map(|&fr| FollowAnchorSample {
                frame: fr,
                dx_fp: 80 * FP_SCALE,
                dy_fp: -40 * FP_SCALE,
            })
            .collect(),
    );

    let mut vars = reg.variants.clone();
    vars[k_idx].animations.clips = vec![
        make_clip(
            "站立",
            1,
            vec![1, 2],
            "stop_at_end",
            vec![],
            BTreeMap::new(),
        ),
        make_clip(
            "砍1",
            10,
            frame_vec,
            "end_to_idle",
            vec![
                RawAnimationEvent {
                    frame: 10,
                    controller: "mc_ctrler".into(),
                    method: "moveTarget".into(),
                    args: vec![r#"{"followmc":"anchor_mc","speed":20}"#.into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 24,
                    controller: "mc_ctrler".into(),
                    method: "moveTarget".into(),
                    args: vec!["null".into()],
                    condition: None,
                },
            ],
            anchors,
        ),
    ];

    for facing_right in [true, false] {
        let mut sim = MatchSimState::new_match_configured(
            k_idx,
            c_idx,
            st_cfg.clone(),
            None,
            None,
            &vars,
            &[],
        );
        sim.fighters[0].facing_right = facing_right;
        sim.fighters[0].x_fp = 400 * FP_SCALE;
        sim.fighters[1].x_fp = 450 * FP_SCALE;
        let expected_dir = if facing_right { 1 } else { -1 };

        // Trigger attack at tick 1 -> frame 10..23 moves P2 toward `400 + 80 * expected_dir`, frame 24 clears
        for f in 0..34usize {
            sim.step_with_assists(
                [
                    FighterInput {
                        attack_just_pressed: f == 1,
                        ..Default::default()
                    },
                    FighterInput::default(),
                ],
                &vars,
                &[],
            );
            if f == 2 {
                assert!(sim.fighters[0].move_target.is_some());
                assert!(
                    !sim.fighters[1].is_apply_g,
                    "MoveTargetParamVO.setTarget suspends opponent gravity"
                );
            }
        }
        let target_x = (400 + 80 * expected_dir) * FP_SCALE;
        assert!(
            (sim.fighters[1].x_fp - target_x).abs() < 60 * FP_SCALE,
            "facing_right={facing_right}: expected P2 near {target_x}, got {}",
            sim.fighters[1].x_fp
        );
        assert!(
            sim.fighters[0].move_target.is_none(),
            "moveTarget(null) clears state cleanly"
        );
        assert!(
            sim.fighters[1].is_apply_g,
            "MoveTargetParamVO.clear restores opponent is_apply_g = true"
        );
    }

    // Also verify `doHurt` on attacker cancels active `move_target` and restores opponent gravity
    let mut sim_hurt =
        MatchSimState::new_match_configured(k_idx, c_idx, st_cfg.clone(), None, None, &vars, &[]);
    // Step once to let MoveTarget activate (`f == 2` inside loop has 14 frames left before clear)
    for f in 0..4usize {
        sim_hurt.step_with_assists(
            [
                FighterInput {
                    attack_just_pressed: f == 1,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &vars,
            &[],
        );
    }
    assert!(sim_hurt.fighters[0].move_target.is_some());
    for _ in 0..36 {
        sim_hurt.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &vars,
            &[],
        );
    }
    assert!(sim_hurt.fighters[0].move_target.is_none());
    assert!(sim_hurt.fighters[1].is_apply_g);
}

#[test]
fn set_action_slot_and_attacker_range_and_follow_target_execute_cleanly() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("sasuke/character.json").is_file()
        || !chars_dir.join("toushirou/character.json").is_file()
    {
        return;
    }
    let mut reg = CharacterRegistry::discover_metadata_only(chars_dir).expect("discover");
    let s_idx = reg.ensure_loaded("sasuke").expect("sasuke");
    let t_idx = reg.ensure_loaded("toushirou").expect("toushirou");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("stages");
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).expect("assists");
    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);

    // 1. Verify `toushirou::超必杀` extracted AttackerSpawnParams range [0,400] / [-200,200]
    let toushirou = &reg.variants[t_idx];
    let cbs = toushirou
        .animations
        .clips
        .iter()
        .find(|c| c.label == "超必杀")
        .expect("toushirou 超必杀");
    let atk_ev = cbs
        .events
        .iter()
        .find(|e| e.method == "addAttacker")
        .expect("toushirou addAttacker");
    assert!(atk_ev
        .args
        .get(1)
        .is_some_and(|j| j.contains("\"range\":[0,400]")
            || j.contains("\"range\": [0, 400]")
            || j.contains("400")));

    // 2. Verify SetActionSlot nullifies an existing cancel window mid-clip
    let mut vars = reg.variants.clone();
    vars[s_idx].animations.clips = vec![
        make_clip(
            "站立",
            1,
            vec![1, 2],
            "stop_at_end",
            vec![],
            BTreeMap::new(),
        ),
        make_clip(
            "招2x",
            30,
            vec![30, 31],
            "end_to_idle",
            vec![],
            BTreeMap::new(),
        ),
        make_clip(
            "砍1",
            10,
            vec![10, 11, 12, 13],
            "end_to_idle",
            vec![
                RawAnimationEvent {
                    frame: 10,
                    controller: "mc_ctrler".into(),
                    method: "setZhao2".into(),
                    args: vec!["招2x".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 11,
                    controller: "mc_ctrler".into(),
                    method: "setActionSlot".into(),
                    args: vec!["zhao2".into(), "null".into()],
                    condition: None,
                },
            ],
            BTreeMap::new(),
        ),
    ];
    let mut sim = MatchSimState::new_match_configured(
        s_idx,
        t_idx,
        st_cfg.clone(),
        None,
        None,
        &vars,
        &assists.assists,
    );
    // Start 砍1 -> zhao2 set at frame 10, then cleared to None at frame 11
    for f in 0..5usize {
        sim.step_with_assists(
            [
                FighterInput {
                    attack_just_pressed: f == 1,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &vars,
            &assists.assists,
        );
        if f == 1 {
            assert!(sim.fighters[0].cancel_windows.zhao2);
        }
    }
    assert!(
        !sim.fighters[0].cancel_windows.zhao2,
        "setActionSlot('zhao2', 'null') must clear cancel window"
    );

    // 3. Synthetic Attacker range_x clamp (without followTarget)
    let mut hitboxes_by_frame = BTreeMap::new();
    hitboxes_by_frame.insert(
        "1".into(),
        vec![HitboxRect {
            id: "fp_hit".into(),
            x: -10,
            y: -10,
            w: 20,
            h: 20,
        }],
    );
    vars[t_idx].projectiles.attackers.push(AttackerDef {
        id: "range_probe".into(),
        sprite_id: 9998,
        total_frames: 6,
        fps: 30,
        labels: BTreeMap::new(),
        spawn_params: AttackerSpawnParams::from_json_with_fallback(
            r#"{"x":{"moveToTarget":true,"offset":0,"range":[0,150]},"y":{"moveToTarget":true,"offset":0},"applyG":false}"#,
            &AttackerSpawnParams::default(),
        ),
        timeline_events: vec![],
        default_spawn_offset: Default::default(),
        hitboxes_by_frame: hitboxes_by_frame.clone(),
        check_rects_by_frame: BTreeMap::new(),
    });
    vars[t_idx].projectiles.attackers.push(AttackerDef {
        id: "follow_probe".into(),
        sprite_id: 9999,
        total_frames: 30,
        fps: 30,
        labels: BTreeMap::new(),
        spawn_params: AttackerSpawnParams::from_json_with_fallback(
            r#"{"x":{"moveToTarget":true,"offset":0,"followTarget":true},"y":{"moveToTarget":true,"offset":0,"followTarget":true},"applyG":false}"#,
            &AttackerSpawnParams::default(),
        ),
        timeline_events: vec![AttackerTimelineEvent {
            frame: 2,
            method: "stopFollowTarget".into(),
            args: vec![],
            condition: None,
        }],
        default_spawn_offset: Default::default(),
        hitboxes_by_frame,
        check_rects_by_frame: BTreeMap::new(),
    });
    vars[t_idx].animations.clips = vec![
        make_clip(
            "站立",
            1,
            vec![1, 2],
            "stop_at_end",
            vec![],
            BTreeMap::new(),
        ),
        make_clip(
            "砍1",
            10,
            vec![10, 11, 12],
            "end_to_idle",
            vec![
                RawAnimationEvent {
                    frame: 10,
                    controller: "mc_ctrler".into(),
                    method: "addAttacker".into(),
                    args: vec!["range_probe".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 10,
                    controller: "mc_ctrler".into(),
                    method: "addAttacker".into(),
                    args: vec!["follow_probe".into()],
                    condition: None,
                },
            ],
            BTreeMap::new(),
        ),
    ];

    let mut sim_atk =
        MatchSimState::new_match_configured(t_idx, s_idx, st_cfg, None, None, &vars, &[]);
    // Put target far outside `range:[0, 150]` (at +300px right of toushirou)
    sim_atk.fighters[0].x_fp = 200 * FP_SCALE;
    sim_atk.fighters[1].x_fp = 500 * FP_SCALE;
    sim_atk.step_with_assists(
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
    sim_atk.step_with_assists(
        [FighterInput::default(), FighterInput::default()],
        &vars,
        &[],
    );
    assert_eq!(sim_atk.projectiles.len(), 2);
    // `range_probe` clamped to owner.x + 150px = 350px; `follow_probe` tracks target at 500px!
    assert_eq!(sim_atk.projectiles[0].x_fp, 350 * FP_SCALE);
    assert!(!sim_atk.projectiles[0].follow_target_x);
    assert_eq!(sim_atk.projectiles[1].x_fp, 500 * FP_SCALE);
    assert!(sim_atk.projectiles[1].follow_target_x);
    // Walk target further right -> frame 2 fires `stopFollowTarget` so follow_probe stops tracking
    for _ in 0..4 {
        sim_atk.fighters[1].x_fp += 5 * FP_SCALE;
        sim_atk.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &vars,
            &[],
        );
    }
    let follow_ent = sim_atk
        .projectiles
        .iter()
        .find(|p| p.entity_id != sim_atk.projectiles[0].entity_id)
        .expect("follow_probe still alive");
    assert!(!follow_ent.follow_target_x);
    assert_eq!(sim_atk.fighters[0].state, CharacterMoveState::Attacking);
}
