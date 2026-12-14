//! Phase 6A-4.1F: Tier-3 Pilots Multi-Distance GGRS SyncTest & 3600-Frame Rollback Determinism.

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

fn run_pilot_synctest(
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
        seed: 0x6A41_F001,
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
    if p1_id == "naruto_hermit" && frames >= 3600 {
        sim.fighters[0].qi = 300;
    }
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
    let mut max_qi = 0i32;

    for t in 0..frames {
        let b1 = match t % 180 {
            0..=8 => BTN_RIGHT,
            10..=16 => BTN_ATTACK,
            24..=30 => BTN_ATTACK,
            38..=44 => BTN_DOWN | BTN_ATTACK,
            52..=58 => BTN_SKILL,
            72..=78 => BTN_UP | BTN_SKILL,
            92..=96 => BTN_JUMP,
            100..=104 => BTN_SKILL,             // aerial skill
            106..=110 if t >= 260 => BTN_BISHA, // air bisha cancel path after transform
            120..=126 => BTN_DOWN | BTN_SKILL,
            138..=144 if t >= 260 => BTN_UP | BTN_BISHA,
            152..=156 if t >= 260 => BTN_ASSIST,
            // Two doWanKai windows (t=164, t=344): v13 level-triggered assists let P2's uryuu
            // (summoned t=69) keep P1 in hurt through the first window.
            164..=178 if t < 440 => BTN_WANKAI,
            164..=170 if t >= 440 => BTN_DOWN | BTN_BISHA,
            _ => 0,
        };
        let b2 = match (t + 45) % 150 {
            0..=10 => BTN_LEFT,
            18..=24 => BTN_ATTACK,
            38..=43 => BTN_DOWN | BTN_SKILL,
            62..=68 => BTN_UP | BTN_BISHA,
            88..=93 => BTN_DASH | BTN_LEFT,
            110..=114 => BTN_ASSIST,
            120..=145 => BTN_DOWN,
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
                    assert!(!rec.duplicate_ids_found, "duplicate entity id at f={t}");
                    assert_eq!(snap.sim.fighters.len(), 2);
                    peak_entities =
                        peak_entities.max(snap.sim.projectiles.len() + snap.sim.assists.len());
                    if snap.sim.fighters[0].variant_index != p1_i {
                        saw_transformed = true;
                    }
                    max_qi = max_qi.max(snap.sim.fighters[0].qi);
                    advance_deterministic_round_state(&mut snap);
                }
            }
        }
    }

    assert!(max_qi >= 0);
    if p1_id == "naruto_hermit" && frames >= 3600 {
        assert!(
            saw_transformed,
            "expected naruto_hermit -> naruto_kurama doWanKai transform during 3600f (max_qi={max_qi})"
        );
    }

    (
        snap.sim.state_hash(),
        compute_rollback_checksum(&snap),
        peak_entities,
        saw_transformed,
    )
}

#[test]
fn tier3_pilots_ggrs_rollback_determinism_up_to_dist8_and_3600_frames() {
    if !Path::new("generated/characters/naruto_kurama/character.json").is_file() {
        return;
    }

    // 1. Short/mid checkpoints (`300`, `1800` frames) across `dist = 2, 4, 6, 8`
    for (p1, p2, st, frames) in [
        ("grimmjow", "renji", "shuangji", 300),
        ("deidara", "deidara_old", "desert", 300),
        ("naruto_hermit", "grimmjow", "shuangji", 1800),
    ] {
        let mut ref_res = None;
        for dist in [2usize, 4, 6, 8] {
            let res = run_pilot_synctest(p1, p2, st, "kon", "uryuu", dist, frames);
            match ref_res {
                None => ref_res = Some(res),
                Some(r) => {
                    assert_eq!(
                        res.0, r.0,
                        "{p1} vs {p2} f={frames} dist={dist} hash mismatch"
                    );
                    assert_eq!(
                        res.1, r.1,
                        "{p1} vs {p2} f={frames} dist={dist} checksum mismatch"
                    );
                }
            }
        }
    }

    // 2. Full 3600-frame Tier-3 rollback runs across `dist = 2, 4, 6, 8`:
    // (a) `naruto_hermit` vs `renji` exercises `doWanKai` -> `naruto_kurama` + `justHit` + `getTargetState`
    let mut ref_3600 = None;
    for dist in [2usize, 4, 6, 8] {
        let res = run_pilot_synctest(
            "naruto_hermit",
            "renji",
            "shuangji",
            "kon",
            "uryuu",
            dist,
            3600,
        );
        assert!(
            res.3,
            "expected naruto_hermit -> naruto_kurama doWanKai transform during 3600f rollout"
        );
        match ref_3600 {
            None => ref_3600 = Some(res),
            Some(r) => {
                assert_eq!(res.0, r.0, "3600f naruto_hermit dist={dist} hash mismatch");
                assert_eq!(
                    res.1, r.1,
                    "3600f naruto_hermit dist={dist} checksum mismatch"
                );
            }
        }
    }

    // (b) `deidara` vs `grimmjow` exercises projectiles + attackers + `targetInRange` + `setBishaAIR` across 3600f
    let mut ref_deidara = None;
    for dist in [2usize, 4, 6, 8] {
        let res = run_pilot_synctest("deidara", "grimmjow", "desert", "kon", "uryuu", dist, 3600);
        assert!(
            res.2 > 0,
            "expected active projectile/attacker/assist entities for deidara vs grimmjow"
        );
        match ref_deidara {
            None => ref_deidara = Some(res),
            Some(r) => {
                assert_eq!(res.0, r.0, "3600f deidara dist={dist} hash mismatch");
                assert_eq!(res.1, r.1, "3600f deidara dist={dist} checksum mismatch");
            }
        }
    }
}
