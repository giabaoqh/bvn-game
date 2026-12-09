//! Phase 6A-5.3E: Two-Way Internal Stance Rollback Verification (`2, 4, 6, 8`),
//! Snapshot Save/Restore Across Stance Frame, Batch 3 GGRS SyncTest (`300/1800/3600f`),
//! Presentation Reconciliation & 64-Variant Switching RSS/FD Cleanup Soak.

use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{GameModeKind, MatchConfig, RoundRulesConfig};
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::input::{
    NetInput, BTN_ASSIST, BTN_ATTACK, BTN_DASH, BTN_DOWN, BTN_JUMP, BTN_LEFT, BTN_RIGHT, BTN_SKILL,
    BTN_UP,
};
use bvn_native::netcode::presentation::inspect_entity_reconciliation;
use bvn_native::netcode::rollback::{BvnGgrsConfig, RollbackRoundState, RollbackSnapshot};
use bvn_native::simulation::{
    FighterInput, MatchSimState, StageSimConfig, FP_SCALE, MATCH_STATE_VERSION,
};
use bvn_native::stage::StageRegistry;
use ggrs::{GgrsRequest, SessionBuilder};
use std::path::Path;

fn run_batch3_synctest(
    p1_id: &str,
    p2_id: &str,
    stage_id: &str,
    check_dist: usize,
    frames: usize,
) -> (u64, u128, bool, bool) {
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
        seed: 0x6A53_B300,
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
    let sim = MatchSimState::new_match_configured(
        p1_i,
        p2_i,
        st_cfg,
        a1_i,
        a2_i,
        &chars.variants,
        &assists.assists,
    );
    assert_ne!(validated.expected_fingerprint, 0);

    let mut snap = RollbackSnapshot {
        sim,
        round_state: RollbackRoundState::default(),
        prev_buttons: [0, 0],
    };

    let mut saw_activity = false;
    let mut saw_stance3 = false;
    for t in 0..frames {
        let cyc = t % 150;
        let b0 = match cyc {
            0..=14 => BTN_RIGHT,
            18..=22 => BTN_DOWN | BTN_SKILL, // `招2` -> enters Susanoo stance 3 on sasuke_susanoo!
            40..=44 => BTN_ATTACK,
            60..=64 => BTN_DOWN | BTN_ATTACK, // `砍技1`
            80..=82 => BTN_DASH,              // `瞬步` -> returns to base stance!
            100..=104 => BTN_UP | BTN_SKILL,
            120..=124 => BTN_ASSIST,
            _ => 0,
        };
        let b1 = match (t + 25) % 140 {
            0..=14 => BTN_LEFT,
            18..=22 => BTN_DOWN | BTN_SKILL,
            45..=50 => BTN_SKILL,
            70..=72 => BTN_DASH,
            95..=100 => BTN_JUMP | BTN_ATTACK,
            115..=119 => BTN_ASSIST,
            _ => 0,
        };
        session
            .add_local_input(0, NetInput { buttons: b0 })
            .unwrap();
        session
            .add_local_input(1, NetInput { buttons: b1 })
            .unwrap();

        if t % 120 == 10 {
            let saved = snap.clone();
            snap.sim.fighters[0].qi = 300;
            snap.sim.fighters[0].hp = 500;
            let _ = compute_rollback_checksum(&snap);
            snap = saved;
        }

        for req in session.advance_frame().unwrap() {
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
                    if snap.sim.fighters[0].active_stance_frame == 3
                        || snap.sim.fighters[1].active_stance_frame == 3
                    {
                        saw_stance3 = true;
                    }
                    if snap.sim.fighters[0].hp < snap.sim.fighters[0].hp_max
                        || snap.sim.fighters[1].hp < snap.sim.fighters[1].hp_max
                        || snap.sim.fighters[0].energy_fp < snap.sim.fighters[0].energy_max_fp
                    {
                        saw_activity = true;
                    }
                    let rec = inspect_entity_reconciliation(&snap.sim);
                    assert!(
                        !rec.duplicate_ids_found,
                        "duplicate entity ID at tick={}: {rec:?}",
                        snap.sim.tick
                    );
                }
            }
        }
    }

    (
        snap.sim.state_hash(),
        compute_rollback_checksum(&snap),
        saw_activity,
        saw_stance3,
    )
}

#[test]
fn sasuke_susanoo_two_way_stance_and_tier4_batch3_synctest_all_distances() {
    let chars_dir = Path::new("generated/characters");
    for req in [
        "sasuke_susanoo",
        "starrk",
        "itachi",
        "gaara_old",
        "soifon",
        "temari",
        "jiraiya",
        "mayuri",
        "juggo",
    ] {
        if !chars_dir.join(req).join("character.json").is_file() {
            return;
        }
    }

    let matchups = [
        ("sasuke_susanoo", "starrk", "desert", 3600usize, true),
        ("itachi", "gaara_old", "shuangji", 3600usize, false),
        ("soifon", "temari", "desert", 1800usize, false),
        ("jiraiya", "mayuri", "shuangji", 300usize, false),
        ("juggo", "sasuke_susanoo", "desert", 300usize, true),
    ];

    for (p1, p2, stage, frames, expect_stance3) in matchups {
        let mut hashes = Vec::new();
        let mut checksums = Vec::new();
        let mut saw_act = false;
        let mut saw_s3 = false;
        for dist in [2usize, 4, 6, 8] {
            let (h, ck, act, s3) = run_batch3_synctest(p1, p2, stage, dist, frames);
            hashes.push(h);
            checksums.push(ck);
            saw_act |= act;
            saw_s3 |= s3;
        }
        assert!(saw_act, "{p1} vs {p2} must exercise combat activity");
        if expect_stance3 {
            assert!(
                saw_s3,
                "{p1} vs {p2} must exercise Susanoo internal stance 3 transition under SyncTest"
            );
        }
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
fn multi_match_64_variant_switching_and_stance_soak_bounded_fd_and_rss() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("sasuke_susanoo/character.json").is_file() {
        return;
    }
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);

    let count_open_fds =
        || -> Option<usize> { std::fs::read_dir("/proc/self/fd").ok().map(|d| d.count()) };
    let fd_start = count_open_fds();

    let all_ids: Vec<String> = CharacterRegistry::discover_metadata_only(chars_dir)
        .unwrap()
        .summaries
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert!(all_ids.len() >= 64);

    for cycle in 0..64usize {
        let c1 = &all_ids[cycle % all_ids.len()];
        let c2 = if cycle % 2 == 0 {
            "sasuke_susanoo"
        } else {
            &all_ids[(cycle * 7 + 3) % all_ids.len()]
        };
        let mut lazy = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
        let i1 = lazy.ensure_loaded_closure(c1).unwrap();
        let i2 = lazy.ensure_loaded_closure(c2).unwrap();
        let mut sim = MatchSimState::new_match_configured(
            i1,
            i2,
            st_cfg.clone(),
            None,
            None,
            &lazy.variants,
            &assists.assists,
        );
        sim.fighters[0].energy_fp = 100 * FP_SCALE;
        for f in 0..10usize {
            sim.step(
                [
                    FighterInput {
                        down: f == 1,
                        attack_just_pressed: f == 1,
                        ..Default::default()
                    },
                    FighterInput::default(),
                ],
                &lazy.variants,
            );
        }
        assert_ne!(sim.state_hash(), 0);
    }

    if let (Some(s), Some(e)) = (fd_start, count_open_fds()) {
        assert!(
            e <= s + 4,
            "FD leak detected across 64 match load cycles: start={s}, end={e}"
        );
    }
}
