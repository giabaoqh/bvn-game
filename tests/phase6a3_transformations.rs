//! Phase 6A-3B Naruto Four-Tail Conversion, Full Transformation Chain & Rollback Tests.

use bvn_native::animation::EventCategory;
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{GameModeKind, MatchConfig, RoundRulesConfig};
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::input::{
    NetInput, BTN_ATTACK, BTN_BISHA, BTN_DOWN, BTN_LEFT, BTN_RIGHT, BTN_SKILL, BTN_UP, BTN_WANKAI,
};
use bvn_native::netcode::presentation::inspect_entity_reconciliation;
use bvn_native::netcode::rollback::{
    advance_deterministic_round_state, BvnGgrsConfig, RollbackRoundState, RollbackSnapshot,
};
use bvn_native::simulation::{
    CharacterMoveState, FighterInput, MatchSimState, SkillEntityKind, StageSimConfig, FP_SCALE,
    SPEED_PLUS_FP,
};
use bvn_native::stage::StageRegistry;
use ggrs::{GgrsRequest, SessionBuilder};
use std::path::Path;

fn load_naruto_test_registries() -> Option<(
    CharacterRegistry,
    AssistRegistry,
    StageRegistry,
    usize,
    usize,
    usize,
    usize,
)> {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("naruto_fourTail/character.json").is_file() {
        return None;
    }
    let chars = CharacterRegistry::load_default(chars_dir).expect("load chars");
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).expect("assists");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("stages");
    let naruto = chars.index_of("naruto").expect("naruto");
    let one_tail = chars.index_of("naruto_oneTail").expect("naruto_oneTail");
    let four_tail = chars.index_of("naruto_fourTail").expect("naruto_fourTail");
    let ichigo_bankai = chars.index_of("ichigo_bankai").expect("ichigo_bankai");
    Some((
        chars,
        assists,
        stages,
        naruto,
        one_tail,
        four_tail,
        ichigo_bankai,
    ))
}

#[test]
fn naruto_fourtail_bundle_stats_attackers_projectiles_and_zero_unsupported() {
    let Some((chars, _, _, _, _, four_tail, _)) = load_naruto_test_registries() else {
        return;
    };
    let n4 = chars.get(four_tail).unwrap();
    assert_eq!(n4.character.id, "naruto_fourTail");
    assert_eq!(n4.character.comic_type, 1);
    assert_eq!(n4.character.movement.speed, 10 * FP_SCALE);
    assert_eq!(n4.character.movement.jump_power, 15 * FP_SCALE);
    assert_eq!(n4.character.movement.heavy, 5 * FP_SCALE);
    assert_eq!(n4.character.defense_type, 1);
    assert_eq!(n4.animations.clips.len(), 38);
    assert_eq!(n4.character.skills.len(), 23);
    assert!(n4.character.transformations.is_empty());

    let proj_ids: Vec<&str> = n4
        .projectiles
        .projectiles
        .iter()
        .map(|p| p.id.as_str())
        .collect();
    assert_eq!(proj_ids, vec!["zh1atm", "bsatm", "bs1atm"]);
    let atk_ids: Vec<&str> = n4
        .projectiles
        .attackers
        .iter()
        .map(|a| a.id.as_str())
        .collect();
    assert_eq!(atk_ids, vec!["shou", "zhua"]);

    let shou = &n4.projectiles.attackers[0];
    assert!(shou.spawn_params.move_to_target_x);
    assert!(!shou.spawn_params.move_to_target_y);
    assert!(shou.spawn_params.has_offset_y);
    assert!((shou.spawn_params.offset_y - 0.0).abs() < f32::EPSILON);

    for clip in &n4.animations.clips {
        for ev in &clip.events {
            let typed = bvn_native::animation::TypedAnimationEvent::from_raw(ev);
            assert_ne!(
                typed.category(),
                EventCategory::Unsupported,
                "naruto_fourTail clip '{}' frame {} unsupported {:?}",
                clip.label,
                ev.frame,
                ev
            );
        }
    }
}

#[test]
fn naruto_full_transformation_chain_conditions_state_combat_and_snapshot_restore() {
    let Some((chars, assists, stages, naruto_idx, one_idx, four_idx, bankai_idx)) =
        load_naruto_test_registries()
    else {
        return;
    };
    let (_, sj) = stages.get_by_id("shuangji").unwrap();
    let stage_cfg = StageSimConfig::from_stage(&sj.stage, &sj.floors);

    let mut m = MatchSimState::new_match_configured(
        naruto_idx,
        bankai_idx,
        stage_cfg.clone(),
        Some(0),
        Some(1),
        &chars.variants,
        &assists.assists,
    );
    m.fighters[0].x_fp = 120 * FP_SCALE;
    m.fighters[1].x_fp = 320 * FP_SCALE;
    m.fighters[0].facing_right = true;

    // 1. Invalid transformation: Qi < 300 must not transform
    m.fighters[0].qi = 299;
    m.step(
        [
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    assert_eq!(m.fighters[0].variant_index, naruto_idx);
    assert_eq!(m.fighters[0].qi, 299);
    assert_ne!(m.fighters[0].state, CharacterMoveState::WanKai);

    // 2. Save snapshot before transform #1, then transform `naruto -> naruto_oneTail`
    m.fighters[0].qi = 300;
    let snap_before_t1 = m.snapshot();
    m.step(
        [
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    assert_eq!(m.fighters[0].state, CharacterMoveState::WanKai);
    assert!(!m.fighters[0].is_allow_be_hit); // Invulnerable during transformation
    assert_eq!(m.fighters[0].qi, 0);

    for _ in 0..520 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
    }
    assert_eq!(m.fighters[0].variant_index, one_idx);
    assert_eq!(m.fighters[0].state, CharacterMoveState::Idle);
    assert_eq!(m.fighters[0].x_fp, 120 * FP_SCALE);
    assert!(m.fighters[0].facing_right);
    assert!(m.fighters[0].is_allow_be_hit);

    // Restoring pre-transform snapshot must revert cleanly back to base Naruto
    let mut reverted = MatchSimState::default();
    reverted.restore(snap_before_t1).expect("restore pre-t1");
    assert_eq!(reverted.fighters[0].variant_index, naruto_idx);
    assert_eq!(reverted.fighters[0].qi, 300);

    // 3. Invalid transform while Attacking must not trigger
    m.fighters[0].qi = 300;
    m.step(
        [
            FighterInput {
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    assert_eq!(m.fighters[0].state, CharacterMoveState::Attacking);
    m.step(
        [
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    assert_eq!(m.fighters[0].variant_index, one_idx);
    assert_eq!(m.fighters[0].qi, 300);

    // Return to Idle, then trigger transformation #2: `naruto_oneTail -> naruto_fourTail`
    for _ in 0..80 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
    }
    let x_before_t2 = m.fighters[0].x_fp;
    let snap_before_t2 = m.snapshot();
    m.step(
        [
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    assert_eq!(m.fighters[0].state, CharacterMoveState::WanKai);
    assert_eq!(m.fighters[0].qi, 0);
    let mut saw_t2_audio = !m.tick_audio_events.is_empty();
    for _ in 0..180 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if !m.tick_audio_events.is_empty() {
            saw_t2_audio = true;
        }
    }
    assert_eq!(m.fighters[0].variant_index, four_idx);
    assert_eq!(m.fighters[0].state, CharacterMoveState::Idle);
    assert_eq!(m.fighters[0].x_fp, x_before_t2);
    assert!(m.fighters[0].facing_right);
    assert!(saw_t2_audio);

    // Further `J+K` on terminal `naruto_fourTail` does nothing (safe ceiling)
    m.fighters[0].qi = 300;
    m.step(
        [
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    assert_eq!(m.fighters[0].variant_index, four_idx);
    assert_eq!(m.fighters[0].qi, 300);

    // Snapshot restore across transformation #2 reverts cleanly to One-Tail
    let mut rev2 = MatchSimState::default();
    rev2.restore(snap_before_t2).expect("restore pre-t2");
    assert_eq!(rev2.fighters[0].variant_index, one_idx);

    // 4. Exercise `naruto_fourTail` combat mechanics:
    // 4a. `招1` (`BTN_SKILL` neutral -> fires `zh1atm` projectile)
    let mut m4 = MatchSimState::new_match_configured(
        four_idx,
        bankai_idx,
        StageSimConfig::default_sandbox(),
        Some(0),
        Some(1),
        &chars.variants,
        &assists.assists,
    );
    m4.fighters[0].x_fp = 0;
    m4.fighters[1].x_fp = 220 * FP_SCALE;
    m4.fighters[1].hp = 1000;
    m4.step(
        [
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_zh1 = false;
    for _ in 0..80 {
        m4.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m4
            .projectiles
            .iter()
            .any(|p| p.kind == SkillEntityKind::Projectile && p.projectile_id == "zh1atm")
        {
            saw_zh1 = true;
        }
    }
    assert!(saw_zh1, "naruto_fourTail 招1 must spawn zh1atm projectile");
    assert!(
        m4.fighters[1].hp < 1000,
        "zh1atm projectile must damage opponent"
    );

    // 4b. `砍技2` (`up + attack` -> spawns `zhua` attacker at target position)
    for _ in 0..80 {
        m4.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
    }
    let opp_hp_pre = m4.fighters[1].hp;
    m4.fighters[0].x_fp = 0;
    m4.fighters[1].x_fp = 260 * FP_SCALE;
    m4.step(
        [
            FighterInput {
                up: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_zhua = false;
    for _ in 0..60 {
        m4.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if let Some(zh) = m4
            .projectiles
            .iter()
            .find(|p| p.kind == SkillEntityKind::Attacker && p.projectile_id == "zhua")
        {
            saw_zhua = true;
            assert!(
                (zh.x_fp - m4.fighters[1].x_fp).abs() <= 40 * FP_SCALE,
                "zhua must moveToTarget near opponent"
            );
        }
    }
    assert!(saw_zhua, "naruto_fourTail 砍技2 must spawn zhua attacker");
    assert!(
        m4.fighters[1].hp < opp_hp_pre,
        "zhua attacker must deal hit"
    );

    // 4c. `砍技1` (`down + attack` -> `moveToTarget(-150, 0, true)` + `slowDown(0.5)`)
    for _ in 0..90 {
        m4.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
    }
    m4.fighters[0].x_fp = -200 * FP_SCALE;
    m4.fighters[1].x_fp = 200 * FP_SCALE;
    m4.step(
        [
            FighterInput {
                down: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    assert_eq!(m4.fighters[0].active_skill_id.as_deref(), Some("砍技1"));
    let mut saw_kj1_slow = false;
    for _ in 0..120 {
        m4.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m4.slow_down_ticks > 0 {
            saw_kj1_slow = true;
            assert!(m4.speed_plus_fp() < SPEED_PLUS_FP);
            break;
        }
    }
    assert!(
        saw_kj1_slow,
        "naruto_fourTail 砍技1 must trigger slowDown(0.5)"
    );
    assert!(
        m4.fighters[0].x_fp > -100 * FP_SCALE,
        "moveToTarget(-150, 0, true) must reposition fighter near target"
    );

    // 4d. `上必杀` (`up + bisha` -> `setSteelBody(true, true)`)
    for _ in 0..120 {
        m4.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
    }
    m4.fighters[0].qi = 300;
    m4.step(
        [
            FighterInput {
                up: true,
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    assert_eq!(m4.fighters[0].active_skill_id.as_deref(), Some("上必杀"));
    let mut saw_sbs_steel = false;
    for _ in 0..90 {
        m4.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m4.fighters[0].is_steel_body {
            saw_sbs_steel = true;
            break;
        }
    }
    assert!(
        saw_sbs_steel,
        "naruto_fourTail 上必杀 must enable setSteelBody(true, true)"
    );
}

#[test]
fn naruto_chain_ggrs_synctest_repeated_rollbacks_across_both_transformations() {
    let Some((chars, assists, stages, naruto_idx, _, _, bankai_idx)) =
        load_naruto_test_registries()
    else {
        return;
    };
    let (_, sj) = stages.get_by_id("shuangji").unwrap();
    let stage_cfg = StageSimConfig::from_stage(&sj.stage, &sj.floors);

    for check_dist in [2usize, 4, 6, 8] {
        let mut session = SessionBuilder::<BvnGgrsConfig>::new()
            .with_num_players(2)
            .expect("num_players")
            .with_max_prediction_window(8usize.max(check_dist + 1))
            .with_check_distance(check_dist)
            .with_input_delay(2)
            .start_synctest_session()
            .expect("start synctest");

        let rules = RoundRulesConfig {
            wins_to_win: 2,
            round_time_secs: 60,
            hp_scale_pct: 100,
        };
        let cfg = MatchConfig {
            schema_version: bvn_native::simulation::MATCH_STATE_VERSION,
            mode: GameModeKind::LocalMultiplayer,
            p1_character_id: "naruto".into(),
            p2_character_id: "ichigo_bankai".into(),
            p1_assist_id: Some("kon".into()),
            p2_assist_id: Some("uryuu".into()),
            stage_id: "shuangji".into(),
            round_rules: rules,
            seed: 9001,
            asset_fingerprint: 0,
        };
        let validated = cfg
            .validate_against_catalog(&chars.summaries, &stages, &assists)
            .expect("validate");

        let mut sim = MatchSimState::new_match_configured(
            naruto_idx,
            bankai_idx,
            stage_cfg.clone(),
            Some(0),
            Some(1),
            &chars.variants,
            &assists.assists,
        );
        sim.asset_fingerprint = validated.expected_fingerprint;
        sim.fighters[0].qi = 300;
        let round_state = RollbackRoundState {
            round_time_secs: rules.round_time_secs,
            wins_to_win: rules.wins_to_win,
            hp_scale_pct: rules.hp_scale_pct,
            ..Default::default()
        };
        let mut snap_state = RollbackSnapshot::new(sim, round_state);
        let mut reached_four_tail = false;
        let four_idx = chars.index_of("naruto_fourTail").unwrap();

        for t in 0..1200usize {
            // Trigger transformation #1 early (~t=5, takes ~496t), grant Qi deterministically before #2 (~t=510), trigger #2 (~t=520, takes ~158t), then fight as Four-Tail!
            let mut b1 = match t {
                5..=10 => BTN_WANKAI,
                520..=530 => BTN_WANKAI,
                700..=1199 => match (t - 700) % 140 {
                    0..=10 => BTN_RIGHT,
                    15..=22 => BTN_ATTACK,
                    30..=36 => BTN_UP | BTN_ATTACK, // zhua attacker
                    50..=56 => BTN_SKILL,           // zh1atm projectile
                    75..=81 => BTN_DOWN | BTN_SKILL,
                    100..=106 => BTN_UP | BTN_BISHA, // moveToTarget + slowDown
                    _ => 0,
                },
                _ => 0,
            };
            if t == 510 {
                b1 |= BTN_LEFT;
            }
            let b2 = match t % 120 {
                20..=26 => BTN_ATTACK,
                60..=66 => BTN_LEFT,
                _ => 0,
            };

            session.add_local_input(0, NetInput::from_bits(b1)).unwrap();
            session.add_local_input(1, NetInput::from_bits(b2)).unwrap();

            for req in session.advance_frame().unwrap_or_else(|e| {
                panic!("Naruto chain synctest dist={check_dist} frame={t} error: {e:?}")
            }) {
                match req {
                    GgrsRequest::SaveGameState { cell, frame } => {
                        let cs = compute_rollback_checksum(&snap_state);
                        cell.save(frame, Some(snap_state.clone()), Some(cs));
                    }
                    GgrsRequest::LoadGameState { cell, .. } => {
                        let loaded = cell.load().expect("saved snapshot");
                        let mut restored = MatchSimState::default();
                        restored
                            .restore_checked(loaded.sim, Some(validated.expected_fingerprint))
                            .expect("restore checked");
                        snap_state.sim = restored;
                        snap_state.prev_buttons = loaded.prev_buttons;
                        snap_state.round_state = loaded.round_state;
                    }
                    GgrsRequest::AdvanceFrame { inputs } => {
                        // Deterministic test Qi recharge right before transformation #2 and #up-bisha (safe under rollback since tick-driven)
                        if snap_state.sim.tick == 510 {
                            snap_state.sim.fighters[0].qi = 300;
                        }
                        if snap_state.sim.tick == 740 {
                            snap_state.sim.fighters[0].qi = 300;
                        }
                        let i0 = inputs[0]
                            .0
                            .to_fighter_input(NetInput::from_bits(snap_state.prev_buttons[0]));
                        let i1 = inputs[1]
                            .0
                            .to_fighter_input(NetInput::from_bits(snap_state.prev_buttons[1]));
                        snap_state.prev_buttons = [inputs[0].0.buttons, inputs[1].0.buttons];
                        snap_state.sim.step_with_assists(
                            [i0, i1],
                            &chars.variants,
                            &assists.assists,
                        );
                        let rec = inspect_entity_reconciliation(&snap_state.sim);
                        assert!(!rec.duplicate_ids_found);
                        assert_eq!(snap_state.sim.fighters.len(), 2);
                        if snap_state.sim.fighters[0].variant_index == four_idx {
                            reached_four_tail = true;
                        }
                        advance_deterministic_round_state(&mut snap_state);
                    }
                }
            }
        }
        assert!(
            reached_four_tail,
            "dist={check_dist} failed to reach naruto_fourTail"
        );
    }
}
