//! Phase 6A-5.2B: `SetTargetVelocity`, `SetTargetDamping`, `HurtFly`,
//! `AddTargetQi`, `TransferTargetQiToSelf` & `DefineHitVo` (`HitVoOverride`).

use bvn_native::animation::TypedAnimationEvent;
use bvn_native::assets::{
    AnimationClipData, ConditionExpr, LoadedCharacterAssets, RawAnimationEvent,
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

fn target_ctrl_variants() -> Vec<LoadedCharacterAssets> {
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
                controller: "fighter_ctrler".into(),
                method: "setTargetVelocity".into(),
                args: vec!["4".into(), "-3".into()],
                condition: None,
            },
            RawAnimationEvent {
                frame: 10,
                controller: "fighter_ctrler".into(),
                method: "setTargetDamping".into(),
                args: vec!["0.5".into(), "0.25".into()],
                condition: None,
            },
            RawAnimationEvent {
                frame: 11,
                controller: "fighter_ctrler".into(),
                method: "addTargetQi".into(),
                args: vec!["-3".into()],
                condition: Some(ConditionExpr::TargetQiCmp {
                    op: bvn_native::assets::CmpOp::Ge,
                    value: 3,
                }),
            },
            RawAnimationEvent {
                frame: 12,
                controller: "fighter_ctrler".into(),
                method: "transferTargetQiToSelf".into(),
                args: vec![],
                condition: None,
            },
        ],
    ));
    base.animations.clips.push(make_clip(
        "招2",
        vec![20, 21, 22],
        "end_to_idle",
        vec![RawAnimationEvent {
            frame: 20,
            controller: "mc_ctrler".into(),
            method: "hurtFly".into(),
            args: vec!["-15".into(), "-5".into()],
            condition: None,
        }],
    ));

    vec![base.clone(), base]
}

#[test]
fn target_velocity_damping_qi_transfer_and_hurt_fly_semantics() {
    if !Path::new("generated/characters/ichigo/character.json").is_file() {
        return;
    }
    let vars = target_ctrl_variants();
    let mut sim = MatchSimState::new_match(0, 1);
    sim.fighters[0].facing_right = false; // Confirm SetTargetVelocity ignores caster facing (matches FighterCtrler.as)
    sim.fighters[0].qi = 10;
    sim.fighters[1].qi = 5;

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
    // Tick 1 executes frame 10: setTargetVelocity(4, -3) & setTargetDamping(0.5, 0.25)
    assert_eq!(sim.fighters[1].damping_x_fp, 128);
    assert_eq!(sim.fighters[1].damping_y_fp, 64);

    // Run remaining ticks of `招1`: frame 11 drains 3 qi (`5 -> 2`), frame 12 transfers remaining `2` qi to P0 (`10 -> 12`, P1 -> `0`)
    for _ in 0..8 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert_eq!(sim.fighters[1].qi, 0);
    assert_eq!(sim.fighters[0].qi, 12);

    // Fresh grounded match for P1 executing `招2`: `hurtFly(-15, -5)` -> launches P1 into HurtFlying with facing velocity!
    let mut sim_hf = MatchSimState::new_match(0, 1);
    sim_hf.fighters[1].qi = 100;
    sim_hf.fighters[1].facing_right = true;
    sim_hf.step(
        [
            FighterInput::default(),
            FighterInput {
                skill_just_pressed: true,
                down: true,
                ..Default::default()
            },
        ],
        &vars,
    );
    for _ in 0..2 {
        if sim_hf.fighters[1].state == CharacterMoveState::HurtFlying {
            break;
        }
        sim_hf.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert_eq!(sim_hf.fighters[1].state, CharacterMoveState::HurtFlying);
    assert_eq!(sim_hf.fighters[1].vx_fp, -15 * FP_SCALE);
    assert_eq!(sim_hf.fighters[1].vy_fp, -5 * FP_SCALE);
}

#[test]
fn real_naruto_hurt_fly_and_uryuu_qi_define_action_bundles() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("naruto/character.json").is_file()
        || !chars_dir
            .join("uryuu_ginreigojiaku/character.json")
            .is_file()
    {
        return;
    }
    let reg = CharacterRegistry::load_default(chars_dir).unwrap();
    let nar = reg.get(reg.index_of("naruto").unwrap()).unwrap();
    let has_hurt_fly = nar.animations.clips.iter().any(|c| {
        c.events.iter().any(|ev| {
            matches!(
                TypedAnimationEvent::from_raw(ev),
                TypedAnimationEvent::HurtFly { vx_fp, vy_fp }
                    if vx_fp == -15 * FP_SCALE && vy_fp == -5 * FP_SCALE
            )
        })
    });
    assert!(has_hurt_fly, "naruto bundle must encode HurtFly(-15, -5)");

    let urg = reg
        .get(reg.index_of("uryuu_ginreigojiaku").unwrap())
        .unwrap();
    let has_define_zh2 = urg.animations.clips.iter().any(|c| {
        c.events.iter().any(|ev| {
            matches!(
                TypedAnimationEvent::from_raw(ev),
                TypedAnimationEvent::Conditional { event, .. }
                    if matches!(event.as_ref(), TypedAnimationEvent::DefineHitVo { hit_id, .. } if hit_id == "zh2")
            )
        })
    });
    assert!(
        has_define_zh2,
        "uryuu_ginreigojiaku must encode conditional DefineHitVo(\"zh2\")"
    );
}
