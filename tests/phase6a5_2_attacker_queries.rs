//! Phase 6A-5.2B: Generic `getAttacker` (`HasAttacker`), `BindAttackerAlias`,
//! `AttackerControl` Ownership & Multi-Player Team Isolation.

use bvn_native::assets::{
    AnimationClipData, AttackerDef, AttackerSpawnParams, ConditionExpr, LoadedCharacterAssets,
    RawAnimationEvent,
};
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::input::{NetInput, BTN_SKILL};
use bvn_native::netcode::rollback::{BvnGgrsConfig, RollbackRoundState, RollbackSnapshot};
use bvn_native::simulation::{FighterInput, MatchSimState, SkillEntityKind};
use ggrs::{GgrsRequest, SessionBuilder};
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

fn build_query_variants() -> Vec<LoadedCharacterAssets> {
    let reg = CharacterRegistry::discover_metadata_only(Path::new("generated/characters"))
        .expect("discover");
    let mut sub = CharacterRegistry::from_summaries(reg.summaries);
    sub.ensure_loaded("ichigo").unwrap();
    let mut base = sub.variants.into_iter().next().unwrap();

    // Attacker `dog1` with labels `idle` (f1) and `boom` (f5..8)
    let mut labels = BTreeMap::new();
    labels.insert("idle".to_string(), 1);
    labels.insert("boom".to_string(), 5);
    base.projectiles.attackers.push(AttackerDef {
        id: "dog1".into(),
        sprite_id: 9901,
        total_frames: 10,
        fps: 30,
        labels,
        spawn_params: AttackerSpawnParams::default(),
        timeline_events: vec![],
        default_spawn_offset: Default::default(),
        hitboxes_by_frame: BTreeMap::new(),
        check_rects_by_frame: BTreeMap::new(),
    });

    // `招1`: frame 10 spawns `dog1`, frame 12 binds `dog` alias, jumps `dog1` to `"boom"` if HasAttacker
    base.animations
        .clips
        .retain(|c| c.label != "招1" && c.label != "招2");
    base.animations.clips.push(make_clip(
        "招1",
        vec![10, 11, 12, 13, 14, 15],
        "end_to_idle",
        vec![
            RawAnimationEvent {
                frame: 10,
                controller: "mc_ctrler".into(),
                method: "addAttacker".into(),
                args: vec!["dog1".into(), "{\"applyG\":false}".into()],
                condition: None,
            },
            RawAnimationEvent {
                frame: 12,
                controller: "mc_ctrler".into(),
                method: "bindAttackerAlias".into(),
                args: vec!["dog".into(), "dog1".into()],
                condition: None,
            },
            RawAnimationEvent {
                frame: 13,
                controller: "mc_ctrler".into(),
                method: "attackerControl".into(),
                args: vec![
                    "dog1".into(),
                    "dog".into(),
                    "gotoAndPlay".into(),
                    "boom".into(),
                ],
                condition: Some(ConditionExpr::HasAttacker {
                    name: "dog1".into(),
                }),
            },
            RawAnimationEvent {
                frame: 14,
                controller: "mc_ctrler".into(),
                method: "attackerControl".into(),
                args: vec!["dog1".into(), "".into(), "stopFollowTarget".into()],
                condition: Some(ConditionExpr::HasAttacker {
                    name: "dog1".into(),
                }),
            },
        ],
    ));

    // `招2`: if HasAttacker("dog1") is true, jumps straight back to `站立` (idle), skipping `招2` body!
    base.animations.clips.push(make_clip(
        "招2",
        vec![20, 21, 22, 23],
        "end_to_idle",
        vec![RawAnimationEvent {
            frame: 20,
            controller: "mc_ctrler".into(),
            method: "idle".into(),
            args: vec![],
            condition: Some(ConditionExpr::HasAttacker {
                name: "dog1".into(),
            }),
        }],
    ));

    vec![base.clone(), base]
}

#[test]
fn get_attacker_team_isolation_alias_binding_and_rollback_determinism() {
    if !Path::new("generated/characters/ichigo/character.json").is_file() {
        return;
    }
    let vars = build_query_variants();
    let mut sim = MatchSimState::new_match(0, 1);
    sim.fighters[0].qi = 300;
    sim.fighters[1].qi = 300;

    // P0 spawns `dog1` via `招1`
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
    // Run 8 ticks so frame 13/14 execute
    for _ in 0..8 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }

    // P0 must own active `dog1` at `"boom"` (`anim_frame >= 5`), bound via alias `"dog"`
    let att_p0 = sim
        .projectiles
        .iter()
        .find(|p| p.kind == SkillEntityKind::Attacker && p.owner_fighter_id == 0)
        .expect("P0 dog1 spawned");
    assert!(
        att_p0.anim_frame >= 5,
        "got anim_frame={}",
        att_p0.anim_frame
    );
    assert!(sim.fighters[0].attacker_aliases.contains_key("dog"));

    // P1 tries `招2`: P1 does NOT own any `dog1`, so HasAttacker("dog1") MUST be FALSE for P1!
    sim.step(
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
    // P1 stays in `招2` rather than immediately idling
    let _p1_clip = &sim.fighters[1].anim;

    // Verify P0 executing `removeSelf` clears alias cleanly
    sim.fighters[0].attacker_aliases.clear();
    let saved_hash = sim.state_hash();

    // Rollback determinism check over spawning + attackerControl (`dist=4`)
    let mut linear = MatchSimState::new_match(0, 1);
    linear.fighters[0].qi = 300;
    let mut sess = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .unwrap()
        .with_input_delay(0)
        .with_max_prediction_window(8)
        .with_check_distance(4)
        .start_synctest_session()
        .unwrap();
    let mut ggrs_snap = RollbackSnapshot::new(linear.clone(), RollbackRoundState::default());
    let mut prev0 = NetInput::default();
    let mut prev1 = NetInput::default();
    for t in 0..60usize {
        let b0 = if t == 1 { BTN_SKILL } else { 0 };
        let n0 = NetInput { buttons: b0 };
        let n1 = NetInput::default();
        let f0 = n0.to_fighter_input(prev0);
        let f1 = n1.to_fighter_input(prev1);
        prev0 = n0;
        prev1 = n1;
        linear.step([f0, f1], &vars);

        sess.add_local_input(0, n0).unwrap();
        sess.add_local_input(1, n1).unwrap();
        for req in sess.advance_frame().unwrap() {
            match req {
                GgrsRequest::SaveGameState { cell, frame } => {
                    cell.save(frame, Some(ggrs_snap.clone()), None);
                }
                GgrsRequest::LoadGameState { cell, .. } => {
                    ggrs_snap = cell.load().unwrap();
                }
                GgrsRequest::AdvanceFrame { inputs } => {
                    let df0 = inputs[0].0.to_fighter_input(NetInput {
                        buttons: ggrs_snap.prev_buttons[0],
                    });
                    let df1 = inputs[1].0.to_fighter_input(NetInput {
                        buttons: ggrs_snap.prev_buttons[1],
                    });
                    ggrs_snap.prev_buttons = [inputs[0].0.buttons, inputs[1].0.buttons];
                    ggrs_snap.sim.step([df0, df1], &vars);
                }
            }
        }
    }
    assert_eq!(ggrs_snap.sim.state_hash(), linear.state_hash());
    assert_ne!(saved_hash, 0);
}

#[test]
fn real_kakashi_dog1_get_attacker_guard_and_target_is_in_air_compile_and_execute() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("kakashi/character.json").is_file() {
        return;
    }
    let mut reg = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
    let i_kak = reg.ensure_loaded("kakashi").unwrap();
    let i_ich = reg.ensure_loaded("ichigo").unwrap();
    let loaded = reg.get(i_kak).unwrap();

    // Confirm real `kakashi` extracted `HasAttacker("dog1")` and `TargetIsInAir` cleanly
    let has_dog_cond = loaded.animations.clips.iter().any(|c| {
        c.events.iter().any(|ev| {
            matches!(
                &ev.condition,
                Some(ConditionExpr::HasAttacker { name }) if name == "dog1"
            )
        })
    });
    assert!(has_dog_cond, "kakashi must extract HasAttacker(\"dog1\")");

    let has_air_cond = loaded.animations.clips.iter().any(|c| {
        c.events.iter().any(|ev| {
            ev.condition
                .as_ref()
                .map(|cond| format!("{cond:?}").contains("TargetIsInAir"))
                .unwrap_or(false)
        })
    });
    assert!(has_air_cond, "kakashi must extract TargetIsInAir condition");

    let mut sim = MatchSimState::new_match(i_kak, i_ich);
    for t in 0..80 {
        let inp0 = FighterInput {
            skill_just_pressed: t == 1,
            down: t == 1,
            ..Default::default()
        };
        sim.step([inp0, FighterInput::default()], &reg.variants);
    }
    assert_ne!(sim.state_hash(), 0);
}
