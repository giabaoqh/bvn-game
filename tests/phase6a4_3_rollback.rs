//! Phase 6A-4.3D: Multi-Distance GGRS SyncTest (`2, 4, 6, 8`) & 3600-Frame Rollback Determinism Across Tier-3 Roster.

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
use bvn_native::simulation::{MatchSimState, StageSimConfig, MATCH_STATE_VERSION};
use bvn_native::stage::StageRegistry;
use ggrs::{GgrsRequest, SessionBuilder};
use std::path::Path;
use std::sync::Mutex;

// The soak samples process-wide RSS and file descriptors. Keep the SyncTest's
// registry reads outside the sampling window.
static RESOURCE_MEASUREMENT: Mutex<()> = Mutex::new(());

fn run_batch_synctest(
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
        seed: 0x6A43_BEEF,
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
            b0 |= BTN_UP | BTN_BISHA; // Obito `sbs0ckm` / directional specials
            b1 |= BTN_DOWN | BTN_SKILL; // Pain `zh2` attacker probe
        } else if cyc == 42 {
            b0 |= BTN_BISHA;
            b1 |= BTN_UP | BTN_SKILL;
        } else if cyc == 64 {
            b0 |= BTN_JUMP;
            b1 |= BTN_DASH;
        } else if cyc == 82 {
            b0 |= BTN_ATTACK;
            b1 |= BTN_ATTACK;
        } else if cyc == 104 {
            b0 |= BTN_ASSIST;
            b1 |= BTN_ASSIST;
        }

        session.add_local_input(0, NetInput::from_bits(b0)).unwrap();
        session.add_local_input(1, NetInput::from_bits(b1)).unwrap();

        for req in session.advance_frame().unwrap() {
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
                    assert!(!rec.duplicate_ids_found, "duplicate entities at frame {t}");
                    peak_entities =
                        peak_entities.max(snap.sim.projectiles.len() + snap.sim.assists.len());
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
fn synctest_convergence_across_distances_and_3600f_new_tier3_matchups() {
    let _measurement_guard = RESOURCE_MEASUREMENT.lock().unwrap();
    if !Path::new("generated/characters/obito_trueColors/character.json").is_file() {
        return;
    }

    // Multi-distance rollback convergence across `check_dist = 2, 4, 6, 8`
    let ref_hash = run_batch_synctest("obito", "pain", "shuangji", 2, 1800);
    for dist in [4usize, 6, 8] {
        let cur = run_batch_synctest("obito", "pain", "shuangji", dist, 1800);
        assert_eq!(ref_hash.0, cur.0, "sim_hash diverged at check_dist={dist}");
        assert_eq!(ref_hash.1, cur.1, "checksum diverged at check_dist={dist}");
    }
    assert!(
        ref_hash.3,
        "expected obito -> obito_trueColors transform during 1800f"
    );

    // 3600f full rollback checks across new matchups
    let m1_d2 = run_batch_synctest("ichigo_zero", "byakuya", "desert", 2, 3600);
    let m1_d6 = run_batch_synctest("ichigo_zero", "byakuya", "desert", 6, 3600);
    assert_eq!(m1_d2.0, m1_d6.0);
    assert_eq!(m1_d2.1, m1_d6.1);
    assert!(
        m1_d2.3,
        "expected ichigo_zero -> ogihci transform during 3600f"
    );

    let m2_d2 = run_batch_synctest("sasuke_susanoo_old", "lee_domen", "shuangji", 2, 3600);
    let m2_d6 = run_batch_synctest("sasuke_susanoo_old", "lee_domen", "shuangji", 6, 3600);
    assert_eq!(m2_d2.0, m2_d6.0);
    assert_eq!(m2_d2.1, m2_d6.1);
}

#[cfg(target_os = "linux")]
fn sample_linux_proc_metrics() -> (u64, usize) {
    let rss_kib = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse::<u64>().ok())
        })
        .unwrap_or(0);
    let fd_count = std::fs::read_dir("/proc/self/fd")
        .map(|rd| rd.count())
        .unwrap_or(0);
    (rss_kib, fd_count)
}

#[test]
fn multi_cycle_resource_soak_and_rss_plateau() {
    let _measurement_guard = RESOURCE_MEASUREMENT.lock().unwrap();
    if !Path::new("generated/characters/obito_trueColors/character.json").is_file() {
        return;
    }

    let chars = CharacterRegistry::load_default(Path::new("generated/characters")).unwrap();
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let st_cfg = StageSimConfig::from_stage(
        &stages.get(0).unwrap().stage,
        &stages.get(0).unwrap().floors,
    );

    let total_variants = chars.variants.len();
    assert!(total_variants >= 43);

    let mut rss_samples = Vec::new();
    let mut fd_samples = Vec::new();
    let mut total_char_switches = 0usize;

    for cycle in 1usize..=10 {
        // 5 character switches + 120f simulation per cycle => 50 switches total across 10 cycles
        for step in 0..5usize {
            let p1_i = (cycle * 7 + step) % total_variants;
            let p2_i = (p1_i + 13) % total_variants;
            let a1_i = Some(step % assists.assists.len());
            let a2_i = Some((step + 1) % assists.assists.len());
            let mut sim = MatchSimState::new_match_configured(
                p1_i,
                p2_i,
                st_cfg.clone(),
                a1_i,
                a2_i,
                &chars.variants,
                &assists.assists,
            );
            for t in 0..120 {
                let b0 = if t % 30 < 8 { BTN_ATTACK } else { BTN_RIGHT };
                let b1 = if t % 40 < 6 { BTN_SKILL } else { BTN_LEFT };
                let i0 = NetInput::from_bits(b0).to_fighter_input(NetInput::default());
                let i1 = NetInput::from_bits(b1).to_fighter_input(NetInput::default());
                sim.step_with_assists([i0, i1], &chars.variants, &assists.assists);
            }
            total_char_switches += 1;
        }

        // Encrypted / UDP socket bind & drop cycle to verify zero socket FD leaks
        {
            let h_sock = std::net::UdpSocket::bind("127.0.0.1:0").expect("bind host");
            let g_sock = std::net::UdpSocket::bind("127.0.0.1:0").expect("bind guest");
            let g_addr = g_sock.local_addr().unwrap();
            let _ = h_sock.send_to(b"BVN_SOAK_PING", g_addr);
            drop(h_sock);
            drop(g_sock);
        }

        #[cfg(target_os = "linux")]
        if matches!(cycle, 1 | 5 | 10) {
            let (rss, fds) = sample_linux_proc_metrics();
            rss_samples.push((cycle, rss));
            fd_samples.push((cycle, fds));
            eprintln!(
                "[soak-cycle-{cycle}] switches={total_char_switches} VmRSS={rss} KiB fds={fds}"
            );
        }
    }

    assert!(total_char_switches >= 50);
    #[cfg(target_os = "linux")]
    {
        assert_eq!(rss_samples.len(), 3);
        let (_c1, rss1) = rss_samples[0];
        let (_c5, rss5) = rss_samples[1];
        let (_c10, rss10) = rss_samples[2];
        let (_f1, fd1) = fd_samples[0];
        let (_f5, fd5) = fd_samples[1];
        let (_f10, fd10) = fd_samples[2];
        // Once registries are hot, RSS across cycles 1 -> 5 -> 10 must plateau within <= 8 MiB
        assert!(
            rss10.saturating_sub(rss1) <= 8192 && rss10.saturating_sub(rss5) <= 4096,
            "RSS did not plateau: c1={rss1} KiB c5={rss5} KiB c10={rss10} KiB"
        );
        // Zero leaked UDP sockets or asset file handles
        assert_eq!(fd1, fd5, "FD drift between cycle 1 and cycle 5");
        assert_eq!(fd5, fd10, "FD drift between cycle 5 and cycle 10");
    }
}
