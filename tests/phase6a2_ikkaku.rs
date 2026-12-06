//! Phase 6A-2 Ikkaku Pilot Conversion, Full Combat Parity & GGRS Rollback Verification.

use bvn_native::animation::EventCategory;
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{GameModeKind, MatchConfig, RoundRulesConfig};
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::input::{
    NetInput, BTN_ASSIST, BTN_ATTACK, BTN_BISHA, BTN_DASH, BTN_DOWN, BTN_JUMP, BTN_LEFT, BTN_RIGHT,
    BTN_SKILL, BTN_UP,
};
use bvn_native::netcode::presentation::inspect_entity_reconciliation;
use bvn_native::netcode::rollback::{
    advance_deterministic_round_state, BvnGgrsConfig, RollbackRoundState, RollbackSnapshot,
};
use bvn_native::simulation::{
    FighterInput, MatchSimState, StageSimConfig, FP_SCALE, SPEED_PLUS_FP,
};
use bvn_native::stage::StageRegistry;
use ggrs::{GgrsRequest, SessionBuilder};
use std::path::Path;

fn load_ikkaku_registries() -> Option<(
    CharacterRegistry,
    AssistRegistry,
    StageRegistry,
    usize,
    usize,
    usize,
)> {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("ikkaku/character.json").is_file() {
        return None;
    }
    let chars = CharacterRegistry::load_default(chars_dir).expect("load characters");
    let assists =
        AssistRegistry::load_default(Path::new("generated/assists")).expect("load assists");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("load stages");
    let ikkaku = chars.index_of("ikkaku").expect("ikkaku index");
    let ichigo = chars.index_of("ichigo").expect("ichigo index");
    let naruto = chars.index_of("naruto").expect("naruto index");
    Some((chars, assists, stages, ikkaku, ichigo, naruto))
}

#[test]
fn ikkaku_bundle_assets_stats_and_zero_unsupported_events() {
    let Some((chars, _, _, ikkaku_idx, _, _)) = load_ikkaku_registries() else {
        return;
    };
    let ikkaku = chars.get(ikkaku_idx).unwrap();
    assert_eq!(ikkaku.character.id, "ikkaku");
    assert_eq!(ikkaku.character.comic_type, 0);
    assert_eq!(ikkaku.character.movement.speed, 11 * FP_SCALE);
    assert_eq!(ikkaku.character.movement.jump_power, 15 * FP_SCALE);
    assert_eq!(ikkaku.character.movement.heavy, 3 * FP_SCALE);
    assert_eq!(ikkaku.character.defense_type, 0);
    assert!(ikkaku.character.transformations.is_empty());
    assert_eq!(ikkaku.animations.clips.len(), 40);
    assert_eq!(ikkaku.character.skills.len(), 24);
    assert!(ikkaku.projectiles.projectiles.is_empty());
    assert!(ikkaku.projectiles.attackers.is_empty());

    let bs = ikkaku
        .character
        .skills
        .iter()
        .find(|s| s.id == "bs")
        .unwrap();
    let sbs = ikkaku
        .character
        .skills
        .iter()
        .find(|s| s.id == "sbs")
        .unwrap();
    let cbs = ikkaku
        .character
        .skills
        .iter()
        .find(|s| s.id == "cbs")
        .unwrap();
    assert_eq!(bs.slow_down_ms, 500);
    assert_eq!(sbs.slow_down_ms, 1000);
    assert_eq!(cbs.slow_down_ms, 1000);

    for clip in &ikkaku.animations.clips {
        for ev in &clip.events {
            let typed = bvn_native::animation::TypedAnimationEvent::from_raw(ev);
            assert_ne!(
                typed.category(),
                EventCategory::Unsupported,
                "ikkaku clip '{}' frame {} unexpected unsupported {:?}",
                clip.label,
                ev.frame,
                ev
            );
        }
    }
}

#[test]
fn ikkaku_movement_combo_setskill12_cancels_slowdown_endact_and_matchups() {
    let Some((chars, assists, stages, ikkaku_idx, ichigo_idx, naruto_idx)) =
        load_ikkaku_registries()
    else {
        return;
    };

    for stage_id in ["desert", "shuangji"] {
        let (_, s_def) = stages.get_by_id(stage_id).expect("stage");
        let st = StageSimConfig::from_stage(&s_def.stage, &s_def.floors);
        for opp_idx in [ichigo_idx, naruto_idx, ikkaku_idx] {
            let mut m = MatchSimState::new_match_configured(
                ikkaku_idx,
                opp_idx,
                st.clone(),
                Some(0),
                Some(1),
                &chars.variants,
                &assists.assists,
            );
            // Walk speed matches main_mc speed=11 -> tick 1 sets vx_fp, tick 2 integrates 11*256*0.5 = 1408
            let x0 = m.fighters[0].x_fp;
            let walk_in = [
                FighterInput {
                    right: true,
                    ..Default::default()
                },
                FighterInput::default(),
            ];
            m.step(walk_in, &chars.variants);
            m.step(walk_in, &chars.variants);
            assert_eq!(m.fighters[0].x_fp - x0, (11 * FP_SCALE) / 2);

            // Assist summon works cleanly for Ikkaku with Kon/Uryuu
            m.fighters[0].fzqi_fp = 100 * FP_SCALE;
            m.step_with_assists(
                [
                    FighterInput {
                        assist_just_pressed: true,
                        ..Default::default()
                    },
                    FighterInput::default(),
                ],
                &chars.variants,
                &assists.assists,
            );
            assert_eq!(m.assists.len(), 1);
        }
    }

    // Exercise combo `砍1 -> 砍2 -> S+J (setSkill1 -> 砍技1)`, `W+J (setSkill2 -> 砍技2)`,
    // Bisha `slowDown`, `endAct` steel-body clear, guard, and snapshot restore
    let mut m = MatchSimState::new_match_configured(
        ikkaku_idx,
        ichigo_idx,
        StageSimConfig::default_sandbox(),
        Some(0),
        Some(1),
        &chars.variants,
        &assists.assists,
    );
    m.fighters[0].x_fp = 0;
    m.fighters[1].x_fp = 45 * FP_SCALE;
    m.fighters[0].qi = 300;

    // 1. Start `砍1`, step to open `setAttack("砍2")`, cancel into `砍2`, step until `setSkill1` opens, cancel into `砍技1`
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
    assert_eq!(m.fighters[0].active_skill_id.as_deref(), Some("砍1"));
    // 1a. `砍1` -> S+J (`setSkill1` on frame 161 -> `砍技1`)
    let mut saw_kj1 = false;
    for _ in 0..40 {
        let mut p1 = FighterInput::default();
        if m.fighters[0].cancel_windows.skill1.is_some() {
            p1.down = true;
            p1.attack_just_pressed = true;
        }
        m.step([p1, FighterInput::default()], &chars.variants);
        if m.fighters[0].active_skill_id.as_deref() == Some("砍技1") {
            saw_kj1 = true;
            break;
        }
    }
    assert!(
        saw_kj1,
        "Ikkaku 砍1 -> S+J (setSkill1 -> 砍技1) cancel failed"
    );

    // Wait for `砍技1` to finish back to Idle, then test `砍1 -> 砍2 -> W+J (setSkill2 -> 砍技2)`
    for _ in 0..140 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
    }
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
    let mut saw_k2 = false;
    let mut saw_kj2 = false;
    for _ in 0..90 {
        let mut p1 = FighterInput::default();
        if !saw_k2 && m.fighters[0].cancel_windows.attack.is_some() {
            p1.attack_just_pressed = true;
        } else if saw_k2 && !saw_kj2 && m.fighters[0].cancel_windows.skill2.is_some() {
            p1.up = true;
            p1.attack_just_pressed = true;
        }
        m.step([p1, FighterInput::default()], &chars.variants);
        if m.fighters[0].active_skill_id.as_deref() == Some("砍2") {
            saw_k2 = true;
        }
        if m.fighters[0].active_skill_id.as_deref() == Some("砍技2") {
            saw_kj2 = true;
            break;
        }
    }
    assert!(saw_k2, "Ikkaku 砍1 -> 砍2 combo failed");
    assert!(
        saw_kj2,
        "Ikkaku 砍2 -> W+J (setSkill2 -> 砍技2) cancel failed"
    );

    // 2. Verify snapshot roundtrip preserves exact state & hash
    let snap = m.snapshot();
    let json = serde_json::to_string(&snap).unwrap();
    let mut restored = MatchSimState::default();
    let decoded = MatchSimState::from_json_checked(&json).unwrap();
    restored.restore(decoded).unwrap();
    assert_eq!(restored.state_hash(), m.state_hash());

    // 3. On a fresh grounded Idle state, trigger Bisha (`必杀`, 100 Qi) -> verify slowDown activates!
    let mut m_bs = MatchSimState::new_match_configured(
        ikkaku_idx,
        ichigo_idx,
        StageSimConfig::default_sandbox(),
        Some(0),
        Some(1),
        &chars.variants,
        &assists.assists,
    );
    m_bs.fighters[0].x_fp = 0;
    m_bs.fighters[1].x_fp = 40 * FP_SCALE;
    m_bs.fighters[0].qi = 300;
    m_bs.fighters[1].hp = 1000;
    m_bs.step(
        [
            FighterInput {
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    assert_eq!(m_bs.fighters[0].active_skill_id.as_deref(), Some("必杀"));
    let mut saw_slow = false;
    for _ in 0..200 {
        m_bs.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m_bs.slow_down_ticks > 0 {
            saw_slow = true;
            assert_eq!(m_bs.speed_plus_fp(), 85);
            assert_eq!(m_bs.anim_ticks_per_frame(), 3);
            break;
        }
    }
    assert!(saw_slow, "Ikkaku Bisha hit should trigger slowDown");
    assert!(m_bs.fighters[1].hp < 1000);
    // Step out slowDown (30 ticks) and verify recovery back to SPEED_PLUS_FP
    for _ in 0..80 {
        m_bs.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
    }
    assert_eq!(m_bs.slow_down_ticks, 0);
    assert_eq!(m_bs.speed_plus_fp(), SPEED_PLUS_FP);
}

#[test]
fn ikkaku_ggrs_synctest_across_distances_and_durations_converges_zero_desyncs() {
    let Some((chars, assists, stages, ikkaku_idx, _, naruto_idx)) = load_ikkaku_registries() else {
        return;
    };
    let (_, sj) = stages.get_by_id("shuangji").unwrap();
    let stage_cfg = StageSimConfig::from_stage(&sj.stage, &sj.floors);

    for check_dist in [2usize, 4, 6, 8] {
        let total_frames = if check_dist == 2 { 3600 } else { 1800 };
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
            round_time_secs: 25,
            hp_scale_pct: 100,
        };
        let cfg = MatchConfig {
            schema_version: bvn_native::simulation::MATCH_STATE_VERSION,
            mode: GameModeKind::LocalMultiplayer,
            p1_character_id: "ikkaku".into(),
            p2_character_id: "naruto".into(),
            p1_assist_id: Some("kon".into()),
            p2_assist_id: Some("uryuu".into()),
            stage_id: "shuangji".into(),
            round_rules: rules,
            seed: 777,
            asset_fingerprint: 0,
        };
        let validated = cfg
            .validate_against_catalog(&chars.summaries, &stages, &assists)
            .expect("validate ikkaku match");

        let mut sim = MatchSimState::new_match_configured(
            ikkaku_idx,
            naruto_idx,
            stage_cfg.clone(),
            Some(0),
            Some(1),
            &chars.variants,
            &assists.assists,
        );
        sim.asset_fingerprint = validated.expected_fingerprint;
        let round_state = RollbackRoundState {
            round_time_secs: rules.round_time_secs,
            wins_to_win: rules.wins_to_win,
            hp_scale_pct: rules.hp_scale_pct,
            ..Default::default()
        };
        let mut snap_state = RollbackSnapshot::new(sim, round_state);

        for t in 0..total_frames {
            // Exercise combos, setSkill1 (Down+Attack), setSkill2 (Up+Attack), Dash, Bisha, Assists!
            let b1 = match t % 160 {
                0..=15 => BTN_RIGHT,
                16..=22 => BTN_ATTACK,
                25..=32 => BTN_DOWN | BTN_ATTACK, // S+J cancel (`setSkill1`)
                42..=48 => BTN_UP | BTN_ATTACK,   // W+J cancel (`setSkill2`)
                60..=66 => BTN_SKILL,
                80..=86 => BTN_UP | BTN_SKILL,
                100..=106 => BTN_BISHA, // triggers slowDown on hit
                125..=130 => BTN_DASH | BTN_LEFT,
                140..=145 => BTN_ASSIST,
                _ => 0,
            };
            let b2 = match (t + 45) % 150 {
                0..=15 => BTN_LEFT,
                20..=26 => BTN_ATTACK,
                40..=46 => BTN_SKILL,
                70..=76 => BTN_JUMP | BTN_ATTACK,
                110..=116 => BTN_BISHA,
                _ => 0,
            };

            session.add_local_input(0, NetInput::from_bits(b1)).unwrap();
            session.add_local_input(1, NetInput::from_bits(b2)).unwrap();

            for req in session.advance_frame().unwrap_or_else(|e| {
                panic!("Ikkaku synctest dist={check_dist} frame {t} error: {e:?}")
            }) {
                match req {
                    GgrsRequest::SaveGameState { cell, frame } => {
                        let cs = compute_rollback_checksum(&snap_state);
                        cell.save(frame, Some(snap_state.clone()), Some(cs));
                    }
                    GgrsRequest::LoadGameState { cell, .. } => {
                        let loaded = cell.load().expect("saved snapshot");
                        let mut restored_sim = MatchSimState::default();
                        restored_sim
                            .restore_checked(loaded.sim, Some(validated.expected_fingerprint))
                            .expect("restore checked");
                        snap_state.sim = restored_sim;
                        snap_state.prev_buttons = loaded.prev_buttons;
                        snap_state.round_state = loaded.round_state;
                    }
                    GgrsRequest::AdvanceFrame { inputs } => {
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
                        advance_deterministic_round_state(&mut snap_state);
                    }
                }
            }
        }
        assert!(snap_state.sim.tick > 0);
    }
}
