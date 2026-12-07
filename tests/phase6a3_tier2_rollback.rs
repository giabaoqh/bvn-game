//! Phase 6A-3G Tier-2 Multi-Matchup Matrix & GGRS Rollback Verification Suite.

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

fn run_matchup_synctest(
    p1_id: &str,
    p2_id: &str,
    stage_id: &str,
    p1_assist: &str,
    p2_assist: &str,
    check_dist: usize,
    frames: usize,
) -> (u64, u128) {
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
        seed: 0x6A3D_0001,
        asset_fingerprint: 0,
    };
    let validated = cfg
        .validate_against_catalog(&chars.summaries, &stages, &assists)
        .unwrap();
    let (p1_i, p2_i, st_i, a1_i, a2_i) = cfg.validate_loaded(&chars, &stages, &assists).unwrap();

    let mut session = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .unwrap()
        .with_input_delay(2)
        .with_max_prediction_window(8)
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
    sim.asset_fingerprint = validated.expected_fingerprint;

    let rs = RollbackRoundState {
        round_number: 1,
        wins_to_win: 2,
        round_time_secs: 60,
        hp_scale_pct: 100,
        ..Default::default()
    };
    let mut snap = RollbackSnapshot::new(sim, rs);

    for t in 0..frames {
        let mut b1 = match t % 160 {
            0..=15 => BTN_RIGHT,
            18..=25 => BTN_ATTACK,
            35..=41 => BTN_DOWN | BTN_ATTACK,
            55..=61 => BTN_SKILL,
            75..=80 => BTN_UP | BTN_SKILL,
            95..=100 => BTN_JUMP | BTN_SKILL,
            110..=114 => BTN_ASSIST,
            125..=131 => BTN_BISHA,
            142..=147 => BTN_UP | BTN_BISHA,
            _ => 0,
        };
        if t == 250 || t == 480 {
            b1 |= BTN_WANKAI;
        }
        let b2 = match (t + 40) % 140 {
            0..=14 => BTN_LEFT,
            18..=24 => BTN_ATTACK,
            40..=45 => BTN_DOWN | BTN_SKILL,
            65..=70 => BTN_UP | BTN_ATTACK,
            88..=93 => BTN_DASH | BTN_LEFT,
            110..=114 => BTN_ASSIST,
            125..=130 => BTN_BISHA,
            _ => 0,
        };

        session.add_local_input(0, NetInput::from_bits(b1)).unwrap();
        session.add_local_input(1, NetInput::from_bits(b2)).unwrap();

        for req in session
            .advance_frame()
            .unwrap_or_else(|e| panic!("{p1_id} vs {p2_id} dist={check_dist} f={t} err={e:?}"))
        {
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
                    let rec = inspect_entity_reconciliation(&snap.sim);
                    assert!(!rec.duplicate_ids_found, "duplicate entity id");
                    assert_eq!(snap.sim.fighters.len(), 2);
                    advance_deterministic_round_state(&mut snap);
                }
            }
        }
    }

    (snap.sim.state_hash(), compute_rollback_checksum(&snap))
}

#[test]
fn tier2_matchup_matrix_ggrs_synctest_zero_desyncs() {
    if !Path::new("generated/characters/orochimaru/character.json").is_file() {
        return;
    }
    let matchups = [
        (
            "naruto_fourTail",
            "ichigo_bankai",
            "shuangji",
            "kon",
            "uryuu",
        ),
        ("chad", "ikkaku", "desert", "uryuu", "kon"),
        ("deidara_old", "naruto", "shuangji", "kon", "uryuu"),
        ("killerbee", "chad", "desert", "uryuu", "kon"),
        ("orochimaru", "naruto_fourTail", "shuangji", "kon", "uryuu"),
        ("chad", "chad", "desert", "kon", "kon"),
        ("killerbee", "killerbee", "shuangji", "uryuu", "uryuu"),
    ];

    for (p1, p2, st, a1, a2) in matchups {
        let (h2, c2) = run_matchup_synctest(p1, p2, st, a1, a2, 2, 420);
        let (h4, c4) = run_matchup_synctest(p1, p2, st, a1, a2, 4, 420);
        let (h7, c7) = run_matchup_synctest(p1, p2, st, a1, a2, 7, 420);
        assert_eq!(h2, h4, "{p1} vs {p2} dist 2 vs 4 sim_hash mismatch");
        assert_eq!(h2, h7, "{p1} vs {p2} dist 2 vs 7 sim_hash mismatch");
        assert_eq!(c2, c4, "{p1} vs {p2} dist 2 vs 4 checksum mismatch");
        assert_eq!(c2, c7, "{p1} vs {p2} dist 2 vs 7 checksum mismatch");
    }
}
