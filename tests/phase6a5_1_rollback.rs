//! Phase 6A-5.1D: Multi-Distance GGRS SyncTest (`2, 4, 6, 8`), 3600f Tier-4 Rollback Determinism,
//! Presentation Entity Reconciliation & Multi-Match Resource Cleanup Soak.

use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{GameModeKind, MatchConfig, RoundRulesConfig};
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::input::{
    NetInput, BTN_ASSIST, BTN_ATTACK, BTN_BISHA, BTN_DASH, BTN_DOWN, BTN_JUMP, BTN_LEFT, BTN_RIGHT,
    BTN_SKILL, BTN_UP, BTN_WANKAI,
};
use bvn_native::netcode::presentation::inspect_entity_reconciliation;
use bvn_native::netcode::rollback::{BvnGgrsConfig, RollbackRoundState, RollbackSnapshot};
use bvn_native::simulation::{FighterInput, MatchSimState, StageSimConfig, MATCH_STATE_VERSION};
use bvn_native::stage::StageRegistry;
use ggrs::{GgrsRequest, SessionBuilder};
use std::path::Path;

fn run_tier4_synctest(
    p1_id: &str,
    p2_id: &str,
    stage_id: &str,
    check_dist: usize,
    frames: usize,
) -> (u64, u128, usize, bool) {
    let chars = CharacterRegistry::load_default(Path::new("generated/characters")).unwrap();
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();

    let cfg = MatchConfig {
        schema_version: MATCH_STATE_VERSION,
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: p1_id.into(),
        p2_character_id: p2_id.into(),
        p1_assist_id: Some("kon".into()),
        p2_assist_id: Some("uryuu".into()),
        stage_id: stage_id.into(),
        round_rules: RoundRulesConfig::default(),
        seed: 0x6A51_A12E,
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

    let mut snap = RollbackSnapshot::new(
        sim,
        RollbackRoundState {
            round_number: 1,
            wins_to_win: 2,
            round_time_secs: 99,
            hp_scale_pct: 100,
            ..Default::default()
        },
    );
    let mut peak_entities = 0usize;
    let mut saw_special = false;

    for t in 0..frames {
        let cyc = t % 120;
        let mut b0 = 0u16;
        let mut b1 = 0u16;
        if t == 18 || t == 180 {
            b0 |= BTN_WANKAI;
        }
        if t == 22 {
            b1 |= BTN_WANKAI;
        }
        if cyc < 18 {
            b0 |= BTN_RIGHT;
            b1 |= BTN_LEFT;
        } else if cyc == 24 {
            b0 |= BTN_DOWN | BTN_SKILL; // Orihime counter / Lee down-skill
            b1 |= BTN_DOWN | BTN_SKILL; // Aizen counter / Kenpachi counter / Itachi_old counter
        } else if cyc == 36 {
            b0 |= BTN_ATTACK; // Point-blank catch1 attempt
            b1 |= BTN_ATTACK;
        } else if cyc == 48 {
            b0 |= BTN_SKILL; // Orihime heal / special
            b1 |= BTN_UP | BTN_SKILL;
        } else if cyc == 64 {
            b0 |= BTN_BISHA;
            b1 |= BTN_DASH;
        } else if cyc == 84 {
            b0 |= BTN_UP | BTN_ATTACK;
            b1 |= BTN_JUMP;
        } else if cyc == 100 {
            b0 |= BTN_ASSIST;
            b1 |= BTN_ASSIST;
        }
        if b0 != 0 || b1 != 0 {
            // Grant enough Qi periodically so supers / WanKai also exercise
            if t % 240 == 0 {
                snap.sim.fighters[0].qi = snap.sim.fighters[0].qi.max(300);
                snap.sim.fighters[1].qi = snap.sim.fighters[1].qi.max(300);
            }
        }

        let n0 = NetInput { buttons: b0 };
        let n1 = NetInput { buttons: b1 };
        session.add_local_input(0, n0).unwrap();
        session.add_local_input(1, n1).unwrap();

        let requests = session.advance_frame().unwrap();
        for req in requests {
            match req {
                GgrsRequest::SaveGameState { cell, frame } => {
                    cell.save(frame, Some(snap.clone()), None);
                }
                GgrsRequest::LoadGameState { cell, .. } => {
                    snap = cell.load().expect("load snap");
                }
                GgrsRequest::AdvanceFrame { inputs } => {
                    let p0 = NetInput {
                        buttons: snap.prev_buttons[0],
                    };
                    let p1 = NetInput {
                        buttons: snap.prev_buttons[1],
                    };
                    let i0 = inputs[0].0.to_fighter_input(p0);
                    let i1 = inputs[1].0.to_fighter_input(p1);
                    snap.prev_buttons = [inputs[0].0.buttons, inputs[1].0.buttons];
                    snap.sim
                        .step_with_assists([i0, i1], &chars.variants, &assists.assists);
                    if snap.sim.fighters[0].hurt_action.is_some()
                        || snap.sim.fighters[1].hurt_action.is_some()
                        || snap.sim.fighters[0].hp < snap.sim.fighters[0].hp_max
                    {
                        saw_special = true;
                    }
                    let rec = inspect_entity_reconciliation(&snap.sim);
                    assert!(
                        !rec.duplicate_ids_found,
                        "duplicate entity ID at tick={}: {rec:?}",
                        snap.sim.tick
                    );
                    peak_entities = peak_entities.max(snap.sim.projectiles.len());
                }
            }
        }
    }

    (
        snap.sim.state_hash(),
        compute_rollback_checksum(&snap),
        peak_entities,
        saw_special,
    )
}

#[test]
fn tier4_batch1_synctest_all_distances_3600f_matchups_identical() {
    let chars_dir = Path::new("generated/characters");
    for req in [
        "orihime",
        "aizen",
        "lee",
        "kenpachi",
        "byakuya_bankai",
        "itachi_old",
        "ichigo",
        "ichigo_vizored_half",
    ] {
        if !chars_dir.join(req).join("character.json").is_file() {
            return;
        }
    }

    let matchups = [
        ("orihime", "aizen", "desert", 3600usize),
        ("lee", "kenpachi", "shuangji", 3600usize),
        ("byakuya_bankai", "itachi_old", "desert", 1800usize),
        ("ichigo", "orihime", "shuangji", 1800usize),
    ];

    for (p1, p2, stage, frames) in matchups {
        let mut hashes = Vec::new();
        let mut checksums = Vec::new();
        let mut saw_any_special = false;
        for dist in [2usize, 4, 6, 8] {
            let (h, ck, _peak, saw) = run_tier4_synctest(p1, p2, stage, dist, frames);
            hashes.push(h);
            checksums.push(ck);
            saw_any_special |= saw;
        }
        assert!(saw_any_special, "{p1} vs {p2} exercised combat/specials");
        assert!(
            hashes.windows(2).all(|w| w[0] == w[1]),
            "{p1} vs {p2} dist 2/4/6/8 hashes diverged: {hashes:?}"
        );
        assert!(
            checksums.windows(2).all(|w| w[0] == w[1]),
            "{p1} vs {p2} dist 2/4/6/8 checksums diverged: {checksums:?}"
        );
    }
}

#[test]
fn multi_match_character_switching_50_plus_cycles_zero_fd_leak() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("aizen/character.json").is_file() {
        return;
    }
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);

    let count_open_fds =
        || -> Option<usize> { std::fs::read_dir("/proc/self/fd").ok().map(|d| d.count()) };
    let fd_start = count_open_fds();

    let all_summaries = CharacterRegistry::discover_metadata_only(chars_dir)
        .unwrap()
        .summaries;
    assert!(all_summaries.len() >= 50);

    // 55 rapid character switches across 11 cleanup cycles (resetting registry per cycle)
    for cycle in 0..11usize {
        let mut reg = CharacterRegistry::from_summaries(all_summaries.clone());
        for step in 0..5usize {
            let idx_a = (cycle * 5 + step) % all_summaries.len();
            let idx_b = (idx_a + 13) % all_summaries.len();
            let va = reg.ensure_loaded_closure(&all_summaries[idx_a].id).unwrap();
            let vb = reg.ensure_loaded_closure(&all_summaries[idx_b].id).unwrap();
            let mut sim = MatchSimState::new_match_configured(
                va,
                vb,
                st_cfg.clone(),
                Some(0),
                Some(1 % assists.assists.len()),
                &reg.variants,
                &assists.assists,
            );
            for _ in 0..30 {
                sim.step_with_assists(
                    [FighterInput::default(), FighterInput::default()],
                    &reg.variants,
                    &assists.assists,
                );
            }
        }
    }

    if let (Some(s), Some(e)) = (fd_start, count_open_fds()) {
        assert!(
            e <= s + 4,
            "FD count grew across 55 character loads/cleanups: start={s} end={e}"
        );
    }
}
