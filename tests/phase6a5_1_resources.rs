//! Phase 6A-5.1D: `addHpPercent`, `loseHp`, `loseEnergy`, `$fighter_ctrler.hp` Predicate & Rollback Determinism.

use bvn_native::animation::{EventCategory, TypedAnimationEvent};
use bvn_native::assets::{
    AnimationClipData, CmpOp, ConditionExpr, LoadedCharacterAssets, RawAnimationEvent,
};
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::input::{NetInput, BTN_DOWN, BTN_SKILL};
use bvn_native::netcode::rollback::{
    BvnGgrsConfig, RollbackGameHost, RollbackRoundState, RollbackSnapshot,
};
use bvn_native::simulation::{CharacterMoveState, FighterInput, MatchSimState, FP_SCALE};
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

fn resource_test_variants() -> Vec<LoadedCharacterAssets> {
    let reg = CharacterRegistry::discover_metadata_only(Path::new("generated/characters"))
        .expect("discover");
    let mut sub = CharacterRegistry::from_summaries(reg.summaries);
    sub.ensure_loaded("ichigo").unwrap();
    sub.ensure_loaded("naruto").unwrap();
    let mut vars = sub.variants;

    // Variant 0: `招1` heals `addHpPercent(0.005)` (5_000 ppm -> +5 HP on 1000 hpMax);
    //            `上招` checks `parent.$fighter_ctrler.hp > 300` before `loseHp(200)` and fires `loseEnergy(45)`.
    vars[0].animations.clips = vec![
        make_clip("站立", vec![1, 2], "loop_from_start", vec![]),
        make_clip(
            "招1",
            vec![10, 11, 12, 13],
            "once",
            vec![
                RawAnimationEvent {
                    frame: 11,
                    controller: "fighter_ctrler".into(),
                    method: "addHpPercent".into(),
                    args: vec!["0.005".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 12,
                    controller: "mc_ctrler".into(),
                    method: "endAct".into(),
                    args: vec![],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 13,
                    controller: "mc_ctrler".into(),
                    method: "idle".into(),
                    args: vec![],
                    condition: None,
                },
            ],
        ),
        make_clip(
            "招3",
            vec![20, 21, 22, 23, 24],
            "once",
            vec![
                RawAnimationEvent {
                    frame: 21,
                    controller: "fighter_ctrler".into(),
                    method: "loseHp".into(),
                    args: vec!["200".into()],
                    condition: Some(ConditionExpr::FighterHpCmp {
                        op: CmpOp::Gt,
                        value: 300,
                    }),
                },
                RawAnimationEvent {
                    frame: 22,
                    controller: "fighter_ctrler".into(),
                    method: "loseEnergy".into(),
                    args: vec!["45".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 23,
                    controller: "mc_ctrler".into(),
                    method: "endAct".into(),
                    args: vec![],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 24,
                    controller: "mc_ctrler".into(),
                    method: "idle".into(),
                    args: vec![],
                    condition: None,
                },
            ],
        ),
    ];

    vars
}

#[test]
fn add_hp_percent_exact_integer_clamps_skips_dead_and_rolls_back_once() {
    let vars = resource_test_variants();

    // 1. Exact integer ppm (`0.005 * 1000 == +5`), plus near-max clamp & dead guard
    let mut sim = MatchSimState::new_match(0, 1);
    sim.fighters[0].hp = 400;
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
    for _ in 0..8 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert_eq!(
        sim.fighters[0].hp, 405,
        "addHpPercent(0.005) on 1000 hpMax must add +5"
    );

    // Near max clamping (`998 + 5 -> 1000`)
    sim.fighters[0].hp = 998;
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
    for _ in 0..8 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert_eq!(
        sim.fighters[0].hp, 1000,
        "heal must clamp cleanly at hp_max"
    );

    // Dead fighter cannot heal
    sim.fighters[0].hp = 0;
    sim.fighters[0].state = CharacterMoveState::Dead;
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
    for _ in 0..4 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert_eq!(sim.fighters[0].hp, 0, "dead fighter must not heal");

    // 2. Rollback SyncTest across heal frame: heals ONCE per frame (never double-heals on rollback)
    let mut linear = MatchSimState::new_match(0, 1);
    linear.fighters[0].hp = 500;
    let mut session = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .unwrap()
        .with_input_delay(0)
        .with_max_prediction_window(8)
        .with_check_distance(4)
        .start_synctest_session()
        .unwrap();
    let mut host = RollbackGameHost::new(RollbackSnapshot::new(
        linear.clone(),
        RollbackRoundState::default(),
    ));
    let mut prev0 = NetInput::default();
    let mut prev1 = NetInput::default();
    for f in 0..20u32 {
        let n0 = if f == 2 {
            NetInput { buttons: BTN_SKILL }
        } else {
            NetInput::default()
        };
        let n1 = if f == 3 {
            NetInput { buttons: BTN_DOWN }
        } else {
            NetInput::default()
        };
        linear.step(
            [n0.to_fighter_input(prev0), n1.to_fighter_input(prev1)],
            &vars,
        );
        prev0 = n0;
        prev1 = n1;

        session.add_local_input(0, n0).unwrap();
        session.add_local_input(1, n1).unwrap();
        let reqs = session.advance_frame().unwrap();
        host.process_requests(reqs, &vars, &[]);
    }
    assert_eq!(host.snapshot.sim.fighters[0].hp, 505);
    assert_eq!(host.snapshot.sim.state_hash(), linear.state_hash());
}

#[test]
fn lose_hp_conditional_gate_and_lose_energy_overload_semantics() {
    let vars = resource_test_variants();

    // Case 1: `hp = 500 > 300` -> `loseHp(200)` fires (`500 -> 300`), and `loseEnergy(45)` sets `energy_fp = 55 * FP_SCALE`
    let mut sim = MatchSimState::new_match(0, 1);
    sim.fighters[0].hp = 500;
    sim.fighters[0].energy_fp = 100 * FP_SCALE;
    sim.step(
        [
            FighterInput {
                up: true,
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    for _ in 0..10 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert_eq!(sim.fighters[0].hp, 300);
    assert!(sim.fighters[0].energy_fp < 70 * FP_SCALE);

    // Case 2: `hp = 300` (NOT > 300) -> `loseHp(200)` is gated out; `loseEnergy(45)` against `30 * FP_SCALE` triggers `energy_overload`
    sim.fighters[0].hp = 300;
    sim.fighters[0].energy_fp = 30 * FP_SCALE;
    sim.fighters[0].energy_overload = false;
    sim.step(
        [
            FighterInput {
                up: true,
                skill_just_pressed: true,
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
        sim.fighters[0].hp, 300,
        "when hp <= 300, FighterHpCmp(Gt, 300) must skip loseHp"
    );
    assert!(
        sim.fighters[0].energy_overload,
        "loseEnergy below 0 must set energy_overload per FighterMain.as:650-659"
    );
}

#[test]
fn real_orihime_16x_heal_and_lee_hp_gate_bundles_execute() {
    let chars_dir = Path::new("generated/characters");
    if chars_dir.join("orihime/character.json").is_file() {
        let mut reg = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
        let ori_idx = reg.ensure_loaded("orihime").unwrap();
        let dummy_idx = reg.ensure_loaded("ichigo").unwrap();
        let add_hp_count: usize = reg.variants[ori_idx]
            .animations
            .clips
            .iter()
            .flat_map(|c| c.events.iter())
            .filter(|ev| {
                let t = TypedAnimationEvent::from_raw(ev);
                assert_ne!(t.category(), EventCategory::Unsupported);
                matches!(t, TypedAnimationEvent::AddHpPercent { percent_ppm: 5000 })
            })
            .count();
        assert_eq!(
            add_hp_count, 16,
            "real orihime bundle must extract all 16 AddHpPercent(5000ppm) events"
        );

        // Execute `orihime` healing skill (`上必杀` = up + bisha, 16x addHpPercent(0.005))
        let mut sim = MatchSimState::new_match(ori_idx, dummy_idx);
        sim.fighters[0].hp = 500;
        sim.fighters[0].qi = 300;
        sim.step(
            [
                FighterInput {
                    up: true,
                    bisha_just_pressed: true,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &reg.variants,
        );
        for _ in 0..200 {
            sim.step(
                [FighterInput::default(), FighterInput::default()],
                &reg.variants,
            );
        }
        assert_eq!(
            sim.fighters[0].hp, 580,
            "real orihime `上必杀` must heal 16x5 = +80 HP via AddHpPercent (`hp`={})",
            sim.fighters[0].hp
        );
    }

    if chars_dir.join("lee/character.json").is_file() {
        let mut reg = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
        let lee_idx = reg.ensure_loaded("lee").unwrap();
        let dummy_idx = reg.ensure_loaded("ichigo").unwrap();
        let mut saw_lose_hp_with_gate = false;
        for clip in &reg.variants[lee_idx].animations.clips {
            for ev in &clip.events {
                if let TypedAnimationEvent::Conditional { event, .. } =
                    TypedAnimationEvent::from_raw(ev)
                {
                    if matches!(*event, TypedAnimationEvent::LoseHp { .. }) {
                        saw_lose_hp_with_gate = true;
                    }
                }
            }
        }
        assert!(
            saw_lose_hp_with_gate,
            "real lee bundle must preserve conditional `loseHp` gated by FighterHpCmp"
        );

        // `超必杀` (down + bisha): when hp=800 > 300, `loseHp(200)` fires (`800 -> 600`).
        let mut sim = MatchSimState::new_match(lee_idx, dummy_idx);
        sim.fighters[0].qi = 300;
        sim.fighters[0].hp = 800;
        sim.step(
            [
                FighterInput {
                    down: true,
                    bisha_just_pressed: true,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &reg.variants,
        );
        for _ in 0..180 {
            sim.step(
                [FighterInput::default(), FighterInput::default()],
                &reg.variants,
            );
        }
        assert_eq!(
            sim.fighters[0].hp, 600,
            "real lee `超必杀` at hp=800 (>300) must deduct 200 HP"
        );

        // When hp=300 (<= 300), `FighterHpCmp(Gt, 300)` gates out `loseHp(200)`.
        let mut sim_low = MatchSimState::new_match(lee_idx, dummy_idx);
        sim_low.fighters[0].qi = 300;
        sim_low.fighters[0].hp = 300;
        sim_low.step(
            [
                FighterInput {
                    down: true,
                    bisha_just_pressed: true,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &reg.variants,
        );
        for _ in 0..180 {
            sim_low.step(
                [FighterInput::default(), FighterInput::default()],
                &reg.variants,
            );
        }
        assert_eq!(
            sim_low.fighters[0].hp, 300,
            "real lee `超必杀` at hp=300 (<=300) must NOT deduct HP"
        );
    }
}
