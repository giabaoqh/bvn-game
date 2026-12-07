//! Phase 6A-5.2B: `SetAllAct`, `SpeedUp` (60Hz Buff + Clean Expiry),
//! Timeline Variables (`yh`, `dist`, `loops`, `Loop_num`), `MoveOnceScaledVar` & `FighterEnergyCmp`.

use bvn_native::animation::TypedAnimationEvent;
use bvn_native::assets::{
    AnimationClipData, CmpOp, ConditionExpr, LoadedCharacterAssets, RawAnimationEvent,
};
use bvn_native::character::CharacterRegistry;
use bvn_native::simulation::{FighterInput, MatchSimState, FP_SCALE};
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

fn special_move_variants() -> Vec<LoadedCharacterAssets> {
    let reg = CharacterRegistry::discover_metadata_only(Path::new("generated/characters"))
        .expect("discover");
    let mut sub = CharacterRegistry::from_summaries(reg.summaries);
    sub.ensure_loaded("ichigo").unwrap();
    let mut base = sub.variants.into_iter().next().unwrap();

    base.animations
        .clips
        .retain(|c| c.label != "招1" && c.label != "招2");
    base.animations.clips.push(make_clip(
        "招1",
        vec![10, 11, 12],
        "end_to_idle",
        vec![
            RawAnimationEvent {
                frame: 10,
                controller: "buff_ctrler".into(),
                method: "speedUp".into(),
                args: vec!["1.5".into(), "0.5".into()], // 0.5s = 30 ticks at 60Hz
                condition: None,
            },
            RawAnimationEvent {
                frame: 10,
                controller: "mc_ctrler".into(),
                method: "setAllAct".into(),
                args: vec![],
                condition: None,
            },
            RawAnimationEvent {
                frame: 11,
                controller: "timeline".into(),
                method: "setTimelineVar".into(),
                args: vec!["dist".into(), "-3".into()],
                condition: None,
            },
            RawAnimationEvent {
                frame: 11,
                controller: "timeline".into(),
                method: "addTimelineVar".into(),
                args: vec!["dist".into(), "-3".into()],
                condition: None,
            },
            RawAnimationEvent {
                frame: 12,
                controller: "fighter_ctrler".into(),
                method: "moveOnceScaledVar".into(),
                args: vec!["dist".into(), "20".into(), "3".into(), "0".into()], // (-6 * 20 / 3) = -40px
                condition: Some(ConditionExpr::VarCmp {
                    name: "dist".into(),
                    op: CmpOp::Eq,
                    value: -6,
                }),
            },
        ],
    ));

    vec![base.clone(), base]
}

#[test]
fn speed_up_expires_cleanly_at_60hz_set_all_act_unlocks_and_scaled_var_moves_exact() {
    if !Path::new("generated/characters/ichigo/character.json").is_file() {
        return;
    }
    let vars = special_move_variants();
    let mut sim = MatchSimState::new_match(0, 1);
    sim.fighters[0].x_fp = 300 * FP_SCALE;
    sim.fighters[0].facing_right = true;
    let base_speed = vars[0].character.movement.speed;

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
    assert!(sim.fighters[0].speed_buff_active);
    assert_eq!(sim.fighters[0].speed_buff_delta_fp, 384); // 1.5 * 256
    assert_eq!(
        sim.fighters[0].effective_speed_fp(&vars[0].character.movement),
        base_speed + 384
    );
    assert!(sim.fighters[0].cancel_windows.bisha.is_some());
    assert!(sim.fighters[0].cancel_windows.zhao3);
    assert!(sim.fighters[0].cancel_windows.attack.is_some());

    // Advance past frame 12: dist = -6 -> MoveOnceScaledVar(-6 * 20 / 3 = -40px)
    for _ in 0..4 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert_eq!(sim.fighters[0].x_fp, (300 - 40) * FP_SCALE);

    // Advance remaining ticks until 30-tick 60Hz SpeedUp expires cleanly
    for _ in 0..28 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(!sim.fighters[0].speed_buff_active);
    assert_eq!(
        sim.fighters[0].effective_speed_fp(&vars[0].character.movement),
        base_speed
    );
}

#[test]
fn real_karin_and_kakashi_kamui_timeline_vars_and_set_all_act_verify() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("karin/character.json").is_file()
        || !chars_dir.join("kakashi_kamui/character.json").is_file()
    {
        return;
    }
    let reg = CharacterRegistry::load_default(chars_dir).unwrap();
    let karin = reg.get(reg.index_of("karin").unwrap()).unwrap();
    let has_all_act = karin.animations.clips.iter().any(|c| {
        c.events.iter().any(|ev| {
            matches!(
                TypedAnimationEvent::from_raw(ev),
                TypedAnimationEvent::SetAllAct
            )
        })
    });
    assert!(has_all_act, "karin must extract SetAllAct");

    let kamui = reg.get(reg.index_of("kakashi_kamui").unwrap()).unwrap();
    let has_scaled = kamui.animations.clips.iter().any(|c| {
        c.events.iter().any(|ev| {
            matches!(
                TypedAnimationEvent::from_raw(ev),
                TypedAnimationEvent::MoveOnceScaledVar { .. }
            )
        })
    });
    assert!(has_scaled, "kakashi_kamui must extract MoveOnceScaledVar");
}
