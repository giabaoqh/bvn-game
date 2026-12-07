//! Phase 6A-5.2B: Advanced Attacker Lifecycle (`playing`, `gotoAndPlay`/`gotoAndStop`,
//! `stop`, `allow_cross_x`/`allow_cross_bottom` via `setCrossMap`, `removeSelf`, Map Bounds).

use bvn_native::assets::{
    AnimationClipData, AttackerDef, AttackerSpawnParams, AttackerTimelineEvent,
    LoadedCharacterAssets, RawAnimationEvent,
};
use bvn_native::character::CharacterRegistry;
use bvn_native::simulation::{FighterInput, MatchSimState, SkillEntityKind, FP_SCALE};
use std::collections::BTreeMap;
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

fn lifecycle_variants(cross_map: bool) -> Vec<LoadedCharacterAssets> {
    let reg = CharacterRegistry::discover_metadata_only(Path::new("generated/characters"))
        .expect("discover");
    let mut sub = CharacterRegistry::from_summaries(reg.summaries);
    sub.ensure_loaded("ichigo").unwrap();
    let mut base = sub.variants.into_iter().next().unwrap();

    let mut labels = BTreeMap::new();
    labels.insert("idle".to_string(), 1);
    labels.insert("hold".to_string(), 5);

    let mut tl = vec![
        AttackerTimelineEvent {
            frame: 1,
            method: "move".into(),
            args: vec!["40".into(), "0".into()],
            condition: None,
        },
        AttackerTimelineEvent {
            frame: 2,
            method: "gotoAndStop".into(),
            args: vec!["hold".into()],
            condition: None,
        },
    ];
    if cross_map {
        tl.insert(
            0,
            AttackerTimelineEvent {
                frame: 1,
                method: "setCrossMap".into(),
                args: vec!["true".into()],
                condition: None,
            },
        );
    }

    base.projectiles.attackers.push(AttackerDef {
        id: "cross_orb".into(),
        sprite_id: 9902,
        total_frames: 20,
        fps: 30,
        labels,
        spawn_params: AttackerSpawnParams {
            apply_g: false,
            ..Default::default()
        },
        timeline_events: tl,
        default_spawn_offset: Default::default(),
        hitboxes_by_frame: BTreeMap::new(),
        check_rects_by_frame: BTreeMap::new(),
    });

    base.animations.clips.retain(|c| c.label != "招1");
    base.animations.clips.push(make_clip(
        "招1",
        vec![10, 11, 12],
        "end_to_idle",
        vec![RawAnimationEvent {
            frame: 10,
            controller: "mc_ctrler".into(),
            method: "addAttacker".into(),
            args: vec!["cross_orb".into(), "{\"applyG\":false}".into()],
            condition: None,
        }],
    ));

    vec![base.clone(), base]
}

#[test]
fn attacker_goto_and_stop_freezes_animation_while_cross_map_controls_stage_despawn() {
    if !Path::new("generated/characters/ichigo/character.json").is_file() {
        return;
    }

    // 1. Without `setCrossMap(true)`: GameLogic clamps attacker X at default_sandbox right wall (`400px`)
    let vars_no_cross = lifecycle_variants(false);
    let mut sim_no_cross = MatchSimState::new_match(0, 1);
    sim_no_cross.fighters[0].x_fp = 350 * FP_SCALE;
    sim_no_cross.fighters[1].x_fp = 390 * FP_SCALE;
    sim_no_cross.fighters[0].facing_right = true;
    sim_no_cross.fighters[0].qi = 200;
    sim_no_cross.step(
        [
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars_no_cross,
    );
    // Run 3 ticks: spawns & hits gotoAndStop("hold") at frame 2 -> anim_frame freezes at 5!
    for _ in 0..3 {
        sim_no_cross.step(
            [FighterInput::default(), FighterInput::default()],
            &vars_no_cross,
        );
    }
    let orb = sim_no_cross
        .projectiles
        .iter()
        .find(|p| p.kind == SkillEntityKind::Attacker)
        .expect("orb alive briefly");
    assert_eq!(orb.anim_frame, 5);
    assert!(!orb.playing, "gotoAndStop must freeze playing=false");
    let frozen_frame = orb.anim_frame;
    sim_no_cross.step(
        [FighterInput::default(), FighterInput::default()],
        &vars_no_cross,
    );
    if let Some(still) = sim_no_cross
        .projectiles
        .iter()
        .find(|p| p.kind == SkillEntityKind::Attacker)
    {
        assert_eq!(
            still.anim_frame, frozen_frame,
            "frame must not advance when playing=false"
        );
    }

    // Advance further: without `setCrossMap(true)`, GameLogic clamps X at stage right wall (`400px`)
    for _ in 0..15 {
        sim_no_cross.step(
            [FighterInput::default(), FighterInput::default()],
            &vars_no_cross,
        );
    }
    let orb_clamped = sim_no_cross
        .projectiles
        .iter()
        .find(|p| p.kind == SkillEntityKind::Attacker)
        .expect("orb remains active while paused at wall");
    assert!(
        orb_clamped.x_fp <= 400 * FP_SCALE,
        "attacker without setCrossMap(true) must clamp to stage wall 400px, got x_fp={}",
        orb_clamped.x_fp
    );

    // 2. With `setCrossMap(true)`: attacker crosses beyond stage right wall (> 400px) freely!
    let vars_cross = lifecycle_variants(true);
    let mut sim_cross = MatchSimState::new_match(0, 1);
    sim_cross.fighters[0].x_fp = 350 * FP_SCALE;
    sim_cross.fighters[1].x_fp = 390 * FP_SCALE;
    sim_cross.fighters[0].facing_right = true;
    sim_cross.fighters[0].qi = 200;
    sim_cross.step(
        [
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars_cross,
    );
    for _ in 0..12 {
        sim_cross.step(
            [FighterInput::default(), FighterInput::default()],
            &vars_cross,
        );
    }
    let orb_cross = sim_cross
        .projectiles
        .iter()
        .find(|p| p.kind == SkillEntityKind::Attacker)
        .expect("setCrossMap(true) attacker must survive beyond stage edge");
    assert!(orb_cross.allow_cross_x);
    assert!(orb_cross.allow_cross_bottom);
    assert!(
        orb_cross.x_fp > 400 * FP_SCALE,
        "setCrossMap(true) attacker must cross beyond 400px wall, got x_fp={}",
        orb_cross.x_fp
    );
    assert_eq!(orb_cross.anim_frame, 5);
}
