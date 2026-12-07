//! Phase 6A-4.2F: Multi-Distance GGRS SyncTest (`2, 4, 6, 8`) & 3600-Frame Rollback Determinism.

use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{GameModeKind, MatchConfig, RoundRulesConfig};
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::input::{
    NetInput, BTN_ASSIST, BTN_ATTACK, BTN_BISHA, BTN_DASH, BTN_DOWN, BTN_JUMP, BTN_LEFT, BTN_RIGHT,
    BTN_SKILL, BTN_UP, BTN_WANKAI,
};
use bvn_native::netcode::presentation::inspect_entity_reconciliation;
use bvn_native::netcode::rollback::{
    advance_deterministic_round_state, BvnGgrsConfig, RollbackRoundState, RollbackSnapshot,
};
use bvn_native::simulation::{MatchSimState, StageSimConfig, MATCH_STATE_VERSION};
use bvn_native::stage::StageRegistry;
use ggrs::{GgrsRequest, SessionBuilder};
use std::path::Path;

fn run_batch_synctest(
    p1_id: &str,
    p2_id: &str,
    stage_id: &str,
    p1_assist: &str,
    p2_assist: &str,
    check_dist: usize,
    frames: usize,
) -> (u64, u128, usize, bool) {
    let chars = CharacterRegistry::load_default(Path::new("generated/characters")).unwrap();
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();

    let cfg = MatchConfig {
        schema_version: MATCH_STATE_VERSION,
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: p1_id.to_string(),
        p2_character_id: p2_id.to_string(),
        p1_assist_id: Some(p1_assist.to_string()),
        p2_assist_id: Some(p2_assist.to_string()),
        stage_id: stage_id.to_string(),
        round_rules: RoundRulesConfig::default(),
        seed: 0x6A42_BEEF,
        asset_fingerprint: 0,
    };
    let validated = cfg
        .validate_against_catalog(&chars.summaries, &stages, &assists)
        .unwrap();
    let (p1_i, p2_i, st_i, a1_i, a2_i) = cfg.validate_loaded(&chars, &stages, &assists).unwrap();

    let max_pred = if check_dist >= 8 { check_dist + 1 } else { 8 };
    let mut session = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .unwrap()
        .with_input_delay(2)
        .with_max_prediction_window(max_pred)
        .with_check_distance(check_dist)
        .start_synctest_session()
        .expect("start synctest");

    let st_asset = stages.get(st_i).unwrap();
    let st_cfg = StageSimConfig::from_stage(&st_asset.stage, &st_asset.floors);
    let mut sim = MatchSimState::new_match_configured(
        p1_i,
        p2_i,
        st_cfg,
        a1_i,
        a2_i,
        &chars.variants,
        &assists.assists,
    );
    sim.fighters[0].qi = 300;
    sim.fighters[1].qi = 300;
    sim.asset_fingerprint = validated.expected_fingerprint;

    let rs = RollbackRoundState {
        round_number: 1,
        wins_to_win: 2,
        round_time_secs: 99,
        hp_scale_pct: 100,
        ..Default::default()
    };
    let mut snap = RollbackSnapshot::new(sim, rs);
    let mut peak_entities = 0usize;
    let mut saw_transformed = false;

    for t in 0..frames {
        let cyc = t % 120;
        let mut b0 = 0u16;
        let mut b1 = 0u16;
        if t == 18 {
            b0 |= BTN_WANKAI;
        }
        if t == 22 {
            b1 |= BTN_WANKAI;
        }
        if cyc < 18 {
            b0 |= BTN_RIGHT;
            b1 |= BTN_LEFT;
        } else if cyc == 24 {
            b0 |= BTN_ATTACK;
            b1 |= BTN_SKILL;
        } else if cyc == 42 {
            b0 |= BTN_DOWN | BTN_SKILL;
            b1 |= BTN_UP | BTN_SKILL;
        } else if cyc == 58 {
            b0 |= BTN_JUMP;
            b1 |= BTN_DASH;
        } else if cyc == 66 {
            b0 |= BTN_ATTACK;
            b1 |= BTN_ATTACK;
        } else if cyc == 84 {
            b0 |= BTN_BISHA;
            b1 |= BTN_BISHA;
        } else if cyc == 104 {
            b0 |= BTN_ASSIST;
            b1 |= BTN_ASSIST;
        }

        session.add_local_input(0, NetInput::from_bits(b0)).unwrap();
        session.add_local_input(1, NetInput::from_bits(b1)).unwrap();

        let requests = session.advance_frame().expect("advance synctest");
        for req in requests {
            match req {
                GgrsRequest::SaveGameState { cell, frame } => {
                    let cs = compute_rollback_checksum(&snap);
                    cell.save(frame, Some(snap.clone()), Some(cs));
                }
                GgrsRequest::LoadGameState { cell, .. } => {
                    let loaded = cell.load().expect("saved cell");
                    let mut restored = MatchSimState::default();
                    restored
                        .restore_checked(loaded.sim, Some(validated.expected_fingerprint))
                        .expect("restore checked");
                    snap.sim = restored;
                    snap.prev_buttons = loaded.prev_buttons;
                    snap.round_state = loaded.round_state;
                }
                GgrsRequest::AdvanceFrame { inputs } => {
                    let i0 = inputs[0]
                        .0
                        .to_fighter_input(NetInput::from_bits(snap.prev_buttons[0]));
                    let i1 = inputs[1]
                        .0
                        .to_fighter_input(NetInput::from_bits(snap.prev_buttons[1]));
                    snap.prev_buttons = [inputs[0].0.buttons, inputs[1].0.buttons];
                    snap.sim
                        .step_with_assists([i0, i1], &chars.variants, &assists.assists);
                    if snap.sim.fighters[0].variant_index != p1_i {
                        saw_transformed = true;
                    }
                    let rec = inspect_entity_reconciliation(&snap.sim);
                    assert!(
                        !rec.duplicate_ids_found,
                        "duplicate entities found at frame {t}"
                    );
                    peak_entities =
                        peak_entities.max(snap.sim.projectiles.len() + snap.sim.assists.len());
                    advance_deterministic_round_state(&mut snap);
                }
            }
        }
    }

    (
        snap.sim.state_hash(),
        compute_rollback_checksum(&snap),
        peak_entities,
        saw_transformed,
    )
}

#[test]
fn multi_distance_2_4_6_8_and_3600f_rollback_determinism_on_batch_matchups() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("sasuke_mantra/character.json").is_file() {
        return;
    }

    // 1. 1800f multi-distance rollback across `2, 4, 6, 8` (`kenshin vs ogihci @ shuangji`, triggers doWanKai + moveTarget!)
    let mut kenshin_hashes = Vec::new();
    for dist in [2usize, 4, 6, 8] {
        let (h, cs, _peak, transformed) =
            run_batch_synctest("kenshin", "ogihci", "shuangji", "kon", "uryuu", dist, 1800);
        assert!(
            transformed,
            "kenshin must transform to kenshin_slash in rollback test"
        );
        kenshin_hashes.push((h, cs));
    }
    for w in kenshin_hashes.windows(2) {
        assert_eq!(
            w[0], w[1],
            "rollback distance mismatch in kenshin vs ogihci"
        );
    }

    // 2. Full 3600-frame endurance matches on new batch pairs across both stages
    let (ht_2, cst_2, _, tr_t) =
        run_batch_synctest("toushirou", "ulquiorra", "desert", "kon", "uryuu", 2, 3600);
    let (ht_6, cst_6, _, _) =
        run_batch_synctest("toushirou", "ulquiorra", "desert", "kon", "uryuu", 6, 3600);
    assert!(tr_t, "toushirou must transform to toushirou_bankai");
    assert_eq!((ht_2, cst_2), (ht_6, cst_6));

    let (hs_2, css_2, _, tr_s) =
        run_batch_synctest("sasuke", "rukia", "shuangji", "uryuu", "kon", 2, 3600);
    let (hs_8, css_8, _, _) =
        run_batch_synctest("sasuke", "rukia", "shuangji", "uryuu", "kon", 8, 3600);
    assert!(tr_s, "sasuke must transform to sasuke_mantra");
    assert_eq!((hs_2, css_2), (hs_8, css_8));
}
