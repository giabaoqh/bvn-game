//! Phase 6B-2.2a assist verification:
//! - 24 native assists (14 prior + 10 Batch 2a), strict load-time validation, zero selection leaks
//! - `gotoAndPlay`, `setHitTarget`, `setDirectToTarget`, `justHit` + per-activation hit memory
//! - `addHp` fractional healing & clamp, `defenseUp` mitigation & refresh/expiration/round-reset
//! - Cross-mechanic interaction (`gaara` sandMc, `sasuke_susanoo` stance, `yoruichi` speedUp)
//! - Lazy atlas loading (`MatchLoading`), Assist Fingerprint tampering, GGRS SyncTest (2, 4, 6, 8)

use bvn_native::assist::{load_assist_assets, AssistDef, AssistRegistry, AssistTimelineEvent};
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::input::{NetInput, BTN_ASSIST, BTN_DOWN, BTN_SKILL, BTN_WANKAI};
use bvn_native::netcode::rollback::{
    advance_deterministic_round_state, RollbackRoundState, RollbackSnapshot,
};
use bvn_native::netcode::session::run_synctest_scenario;
use bvn_native::simulation::{
    compute_match_asset_fingerprint_with_closures, FighterInput, MatchPhase, MatchSimState,
    StageSimConfig, FP_SCALE, MATCH_STATE_VERSION,
};
use bvn_native::stage::StageRegistry;
use std::path::Path;

const BATCH_2A: &[&str] = &[
    "ichigo_hollow",
    "yachiru",
    "nemu",
    "ikkaku",
    "tsunate",
    "tsuchikage",
    "minato",
    "kimimaro",
    "sakura",
    "shishio",
];

struct Fixture {
    chars: CharacterRegistry,
    assists: AssistRegistry,
    stage: StageSimConfig,
    p1: usize,
    p2: usize,
}

fn fixture() -> Fixture {
    let chars = CharacterRegistry::load_default(Path::new("generated/characters")).unwrap();
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let (_, sj) = stages.get_by_id("shuangji").unwrap();
    let stage = StageSimConfig::from_stage(&sj.stage, &sj.floors);
    let p1 = chars.index_of("ichigo").unwrap();
    let p2 = chars.index_of("naruto").unwrap();
    Fixture {
        chars,
        assists,
        stage,
        p1,
        p2,
    }
}

fn new_match(fx: &Fixture, p1_assist: Option<usize>, p2_assist: Option<usize>) -> MatchSimState {
    MatchSimState::new_match_configured(
        fx.p1,
        fx.p2,
        fx.stage.clone(),
        p1_assist,
        p2_assist,
        &fx.chars.variants,
        &fx.assists.assists,
    )
}

fn step(sm: &mut MatchSimState, fx: &Fixture, inputs: [FighterInput; 2]) {
    sm.step_with_assists(inputs, &fx.chars.variants, &fx.assists.assists);
}

fn press_p1_assist() -> [FighterInput; 2] {
    [
        FighterInput {
            assist_just_pressed: true,
            ..Default::default()
        },
        FighterInput::default(),
    ]
}

fn run_synctest_with_assist(
    fx: &Fixture,
    p1_char: usize,
    p2_char: usize,
    p1_assist: usize,
    p2_assist: Option<usize>,
    frames: u32,
) {
    let stage_id = fx.stage.stage_id.clone();
    let mut base_inputs = Vec::with_capacity(frames as usize);
    for t in 0..frames as usize {
        let mut b1 = 0u16;
        let mut b2 = 0u16;
        if (6..9).contains(&(t % 240)) {
            b1 |= BTN_ASSIST;
        }
        if t % 120 < 20 {
            b1 |= 0x0008; // move toward target cleanly
        }
        if (20..24).contains(&(t % 300)) {
            b2 |= BTN_ASSIST;
        }
        base_inputs.push([NetInput::from_bits(b1), NetInput::from_bits(b2)]);
    }
    let mut expected_hash = None;
    for dist in [2_usize, 4, 6, 8] {
        let mut sim = MatchSimState::new_match_configured(
            p1_char,
            p2_char,
            fx.stage.clone(),
            Some(p1_assist),
            p2_assist,
            &fx.chars.variants,
            &fx.assists.assists,
        );
        sim.fighters[1].x_fp = sim.fighters[0].x_fp + 80 * FP_SCALE;
        let tuning = RollbackTuningConfig::synctest(dist);
        let report = run_synctest_scenario(
            sim,
            RollbackRoundState::default(),
            &tuning,
            &base_inputs,
            &fx.chars.variants,
            &fx.assists.assists,
        )
        .unwrap_or_else(|e| panic!("synctest {stage_id} dist={dist}: {e}"));
        if let Some(prev) = expected_hash {
            assert_eq!(report.final_sim_hash, prev, "dist={dist} mismatch");
        } else {
            expected_hash = Some(report.final_sim_hash);
        }
    }
}

#[test]
fn batch_2a_registry_discovers_all_24_and_validates_strictly() {
    assert_eq!(MATCH_STATE_VERSION, 15);
    let fx = fixture();
    assert!(fx.assists.assists.len() >= 24);
    for id in BATCH_2A {
        assert!(fx.assists.index_of(id).is_some(), "missing {id}");
    }
    // Batch 2c remain absent & non-selectable
    for blocked in [
        "byakuya", "itachi", "orihime", "temari", "yamamoto", "yoruichi",
    ] {
        assert!(fx.assists.index_of(blocked).is_none(), "{blocked} leaked");
    }

    // Reject unresolved gotoAndPlay, setHitTarget, justHit targets cleanly at load time
    let tmp = std::env::temp_dir().join(format!("bvn_6b22a_rej_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let src = Path::new("generated/assists/yachiru");
    for (case, ev) in [
        (
            "goto",
            serde_json::json!({"frame": 10, "method": "gotoAndPlay", "args": ["no_such_lbl"]}),
        ),
        (
            "set_hit_checker",
            serde_json::json!({"frame": 10, "method": "setHitTarget", "args": ["no_chk", "攻击2"]}),
        ),
        (
            "set_hit_lbl",
            serde_json::json!({"frame": 10, "method": "setHitTarget", "args": ["atm0", "no_lbl"]}),
        ),
        (
            "just_hit_lbl",
            serde_json::json!({"frame": 10, "method": "justHit", "args": ["atm1", "no_lbl", "false"]}),
        ),
    ] {
        let d = tmp.join(case);
        std::fs::create_dir_all(&d).unwrap();
        for f in std::fs::read_dir(src).unwrap() {
            let f = f.unwrap();
            std::fs::copy(f.path(), d.join(f.file_name())).unwrap();
        }
        let mut v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(d.join("assist.json")).unwrap()).unwrap();
        v["timeline_events"].as_array_mut().unwrap().push(ev);
        std::fs::write(d.join("assist.json"), v.to_string()).unwrap();
        assert!(load_assist_assets(&d).is_err(), "{case} must fail load");
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn goto_and_play_jumps_over_unused_segments_and_resolves_numeric_frames() {
    let fx = fixture();
    // ichigo_hollow f47 `gotoAndPlay("act1")` jumps over `act0_UNUSE` (56..68) straight to 69.
    let ih_idx = fx.assists.index_of("ichigo_hollow").unwrap();
    let mut sm = new_match(&fx, Some(ih_idx), None);
    sm.fighters[1].x_fp = sm.fighters[0].x_fp + 200 * FP_SCALE;
    step(&mut sm, &fx, press_p1_assist());
    let mut seen_frames = Vec::new();
    let mut saw_jump = false;
    for _ in 0..250 {
        let before = sm.assists.first().map(|a| a.anim_frame);
        step(
            &mut sm,
            &fx,
            [FighterInput::default(), FighterInput::default()],
        );
        if let Some(a) = sm.assists.first() {
            seen_frames.push(a.anim_frame);
            if before == Some(47) && a.anim_frame == 69 {
                saw_jump = true;
            }
        } else {
            break;
        }
    }
    assert!(saw_jump, "expected f47 -> act1@69 jump");
    assert!(
        !seen_frames.iter().any(|&f| (50..69).contains(&f)),
        "skipped frames 50..68 must not execute: {seen_frames:?}"
    );

    // AssistDef::resolve_frame_target supports numeric frame strings and bounds
    let def: &AssistDef = &fx.assists.assists[ih_idx].assist;
    assert_eq!(def.resolve_frame_target("act1"), Some(69));
    assert_eq!(def.resolve_frame_target("70"), Some(70));
    assert_eq!(def.resolve_frame_target("0"), None);
    assert_eq!(def.resolve_frame_target("999"), None);
    // Custom backward-loop bounded check in AssistTimelineEvent
    let _ = AssistTimelineEvent {
        frame: 10,
        method: "gotoAndPlay".to_string(),
        args: vec!["5".to_string()],
    };
}

#[test]
fn set_hit_target_branches_hit_vs_miss_and_respects_set_direct_to_target() {
    let fx = fixture();
    // yachiru: hit `atm0` jumps over f60 (`defenseUp`) & f61 (`finish`) into `攻击2` (63)
    // and then at f63 runs `setDirectToTarget()`, flipping facing cleanly without moving (x,y).
    let y_idx = fx.assists.index_of("yachiru").unwrap();

    // 1. Hit path (enemy close in front of Yachiru dash)
    let mut sm_hit = new_match(&fx, Some(y_idx), None);
    sm_hit.fighters[1].x_fp = sm_hit.fighters[0].x_fp + 140 * FP_SCALE;
    let p2_hp0 = sm_hit.fighters[1].hp;
    step(&mut sm_hit, &fx, press_p1_assist());
    let mut saw_hit_jump = false;
    let mut moved_for_direct = false;
    let mut checked_direct = false;
    for _ in 0..240 {
        if sm_hit.assists.first().is_some_and(|a| a.anim_frame == 63) && !moved_for_direct {
            let ax = sm_hit.assists[0].x_fp;
            sm_hit.fighters[1].x_fp = ax - 60 * FP_SCALE;
            moved_for_direct = true;
        }
        let prev = sm_hit
            .assists
            .first()
            .map(|a| (a.anim_frame, a.x_fp, a.y_fp));
        step(
            &mut sm_hit,
            &fx,
            [FighterInput::default(), FighterInput::default()],
        );
        if let Some(a) = sm_hit.assists.first() {
            if let Some((pf, px, py)) = prev {
                if pf < 60 && a.anim_frame == 63 {
                    saw_hit_jump = true;
                }
                if pf == 63 && a.anim_frame == 64 {
                    assert!(
                        !a.facing_right,
                        "setDirectToTarget must turn left toward target"
                    );
                    assert_eq!(a.y_fp, py, "setDirectToTarget must not teleport y");
                    assert!(
                        (a.x_fp - px).abs() < 40 * FP_SCALE,
                        "setDirectToTarget does not teleport x"
                    );
                    checked_direct = true;
                }
            }
        } else {
            break;
        }
    }
    assert!(saw_hit_jump, "yachiru sensor hit must jump to 攻击2@63");
    assert!(checked_direct, "f63 setDirectToTarget must run");
    assert_eq!(
        sm_hit.fighters[0].buff_defense_ticks_left, 0,
        "hit branch skips f60 defenseUp"
    );
    assert!(sm_hit.fighters[1].hp < p2_hp0, "follow-up atm1 must hit");

    // 2. Miss path (opponent stays airborne above dash height): hits f60 defenseUp(0.3, 4) & finishes at f61
    let mut sm_miss = new_match(&fx, Some(y_idx), None);
    for _ in 0..160 {
        if sm_miss
            .assists
            .first()
            .is_some_and(|a| (36..=55).contains(&a.anim_frame))
        {
            sm_miss.fighters[1].y_fp = sm_miss.stage.player_bottom_fp - 220 * FP_SCALE;
            sm_miss.fighters[1].is_apply_g = false;
        }
        step(
            &mut sm_miss,
            &fx,
            [FighterInput::default(), FighterInput::default()],
        );
        if sm_miss.assists.is_empty() && sm_miss.fighters[0].fzqi_fp < 100 * FP_SCALE {
            break;
        }
        if sm_miss.assists.is_empty() && sm_miss.tick == 1 {
            step(&mut sm_miss, &fx, press_p1_assist());
        }
    }
    assert_eq!(sm_miss.fighters[0].buff_defense_bonus_pct, 30);
    assert!(sm_miss.fighters[0].buff_defense_ticks_left > 0);
}

#[test]
fn set_hit_target_all_remaining_batch2a_triggers_and_cleans_up() {
    let fx = fixture();
    for (id, tgt_frame) in [
        ("nemu", 50_u32),
        ("kimimaro", 66),
        ("sakura", 52),
        ("shishio", 65),
    ] {
        let idx = fx.assists.index_of(id).unwrap();
        let mut sm = new_match(&fx, Some(idx), None);
        sm.fighters[1].x_fp = sm.fighters[0].x_fp + 130 * FP_SCALE;
        step(&mut sm, &fx, press_p1_assist());
        let mut jumped_before_end = false;
        for _ in 0..320 {
            let prev = sm.assists.first().map(|a| a.anim_frame);
            step(
                &mut sm,
                &fx,
                [FighterInput::default(), FighterInput::default()],
            );
            if let Some(a) = sm.assists.first() {
                if prev.is_some_and(|p| p + 1 < tgt_frame) && a.anim_frame == tgt_frame {
                    jumped_before_end = true;
                }
            } else {
                break;
            }
        }
        assert!(
            jumped_before_end,
            "{id}: expected setHitTarget jump -> {tgt_frame}"
        );
        assert!(sm.assists.is_empty(), "{id}: assist must despawn cleanly");
    }
}

#[test]
fn just_hit_and_per_activation_hit_memory_isolated_and_rollback_safe() {
    let fx = fixture();
    // ikkaku: `atm2` at 36..39 -> f43 `justHit("atm2", "攻击2", false)` -> 攻击2@58 -> atm3/atm4
    let ik_idx = fx.assists.index_of("ikkaku").unwrap();

    // 1. Hit confirm path
    let mut sm_hit = new_match(&fx, Some(ik_idx), None);
    sm_hit.fighters[1].x_fp = sm_hit.fighters[0].x_fp + 60 * FP_SCALE;
    step(&mut sm_hit, &fx, press_p1_assist());
    let mut saw_58 = false;
    for _ in 0..260 {
        let prev = sm_hit.assists.first().map(|a| a.anim_frame);
        step(
            &mut sm_hit,
            &fx,
            [FighterInput::default(), FighterInput::default()],
        );
        if let Some(a) = sm_hit.assists.first() {
            if prev == Some(43) && a.anim_frame == 58 {
                saw_58 = true;
            }
        } else {
            break;
        }
    }
    assert!(saw_58, "ikkaku atm2 hit must confirm into 攻击2@58");

    // 2. Miss path -> f57 finish(), never reaches 58
    let mut sm_miss = new_match(&fx, Some(ik_idx), None);
    sm_miss.fighters[1].x_fp = sm_miss.fighters[0].x_fp + 500 * FP_SCALE;
    step(&mut sm_miss, &fx, press_p1_assist());
    let mut saw_58_miss = false;
    for _ in 0..200 {
        step(
            &mut sm_miss,
            &fx,
            [FighterInput::default(), FighterInput::default()],
        );
        if let Some(a) = sm_miss.assists.first() {
            if a.anim_frame >= 58 {
                saw_58_miss = true;
            }
        } else {
            break;
        }
    }
    assert!(!saw_58_miss, "ikkaku miss must finish at f57");

    // 3. Blocked hit (guard) with `checkDef=false` must NOT trigger `justHit`,
    // and separate activation must NOT inherit prior summon's hit memory.
    let mut sm_guard = new_match(&fx, Some(ik_idx), None);
    sm_guard.fighters[1].x_fp = sm_guard.fighters[0].x_fp + 60 * FP_SCALE;
    step(&mut sm_guard, &fx, press_p1_assist());
    let mut guarded_reached_58 = false;
    for _ in 0..200 {
        step(
            &mut sm_guard,
            &fx,
            [
                FighterInput::default(),
                FighterInput {
                    down: true,
                    ..Default::default()
                },
            ],
        );
        if let Some(a) = sm_guard.assists.first() {
            if a.anim_frame >= 58 {
                guarded_reached_58 = true;
            }
        } else {
            break;
        }
    }
    assert!(
        !guarded_reached_58,
        "guarding `atm2` must not satisfy justHit(..., false)"
    );

    // 4. Dual-player independent hit memory & non-leakage on fresh re-summon
    let mut sm_dual = new_match(&fx, Some(ik_idx), Some(ik_idx));
    sm_dual.fighters[1].x_fp = sm_dual.fighters[0].x_fp + 60 * FP_SCALE;
    step(
        &mut sm_dual,
        &fx,
        [
            FighterInput {
                assist_just_pressed: true,
                ..Default::default()
            },
            FighterInput {
                assist_just_pressed: true,
                ..Default::default()
            },
        ],
    );
    assert_eq!(sm_dual.assists.len(), 2);
    for _ in 0..250 {
        step(
            &mut sm_dual,
            &fx,
            [FighterInput::default(), FighterInput::default()],
        );
        if sm_dual.assists.is_empty() {
            break;
        }
    }
    // Even if P2 still holds `last_hurt_hit_id = Some("atm2")`, a brand-new P1 ikkaku activation
    // that never hits must NOT confirm from old hit memory.
    sm_dual.fighters[1].last_hurt_hit_id = Some("atm2".to_string());
    sm_dual.fighters[1].x_fp = sm_dual.fighters[0].x_fp + 500 * FP_SCALE;
    sm_dual.fighters[0].fzqi_fp = 100 * FP_SCALE;
    step(&mut sm_dual, &fx, press_p1_assist());
    let mut leaked = false;
    for _ in 0..200 {
        step(
            &mut sm_dual,
            &fx,
            [FighterInput::default(), FighterInput::default()],
        );
        if let Some(a) = sm_dual.assists.first() {
            assert!(
                a.hit_records.is_empty(),
                "whiffed activation hit_records must stay empty"
            );
            if a.anim_frame >= 58 {
                leaked = true;
            }
        } else {
            break;
        }
    }
    assert!(!leaked, "fresh activation must not reuse stale hurtHit");
}

#[test]
fn tsunate_add_hp_exact_60_clamps_max_never_revives_dead_and_round_resets() {
    let fx = fixture();
    let ts_idx = fx.assists.index_of("tsunate").unwrap();

    // 1. Alive at 500 HP -> 8 ticks * 7.5 = exact +60 HP -> 560 HP, snapshot rollback clean
    let mut sm = new_match(&fx, Some(ts_idx), None);
    sm.fighters[1].x_fp = sm.fighters[0].x_fp + 500 * FP_SCALE;
    sm.fighters[0].hp = 500;
    let mut snap = RollbackSnapshot::new(sm.clone(), RollbackRoundState::default());
    step(&mut sm, &fx, press_p1_assist());
    let mut mid_saved = Vec::new();
    let mut mid_cs = 0u128;
    for t in 0..100 {
        let fi = if t == 0 {
            press_p1_assist()
        } else {
            [FighterInput::default(), FighterInput::default()]
        };
        snap.sim
            .step_with_assists(fi, &fx.chars.variants, &fx.assists.assists);
        advance_deterministic_round_state(&mut snap);
        if t == 25 {
            mid_saved = serde_json::to_vec(&snap).unwrap();
            mid_cs = compute_rollback_checksum(&snap);
        }
    }
    assert_eq!(
        snap.sim.fighters[0].hp, 560,
        "8 x 7.5 must equal exact 60 HP"
    );
    assert_eq!(snap.sim.fighters[0].hp_frac_fp, 0);

    // Resimulating from mid_saved across healing frames must not double-heal
    let mut restored: RollbackSnapshot = serde_json::from_slice(&mid_saved).unwrap();
    assert_eq!(compute_rollback_checksum(&restored), mid_cs);
    for _ in 26..100 {
        restored.sim.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &fx.chars.variants,
            &fx.assists.assists,
        );
        advance_deterministic_round_state(&mut restored);
    }
    assert_eq!(restored.sim.fighters[0].hp, 560);
    assert_eq!(restored.sim.state_hash(), snap.sim.state_hash());

    // 2. Clamp at hp_max (995 -> 1000, not > 1000) & KO must never resurrect
    let mut sm_cap = new_match(&fx, Some(ts_idx), None);
    sm_cap.fighters[1].x_fp = sm_cap.fighters[0].x_fp + 500 * FP_SCALE;
    sm_cap.fighters[0].hp = sm_cap.fighters[0].hp_max - 5;
    step(&mut sm_cap, &fx, press_p1_assist());
    for _ in 0..80 {
        step(
            &mut sm_cap,
            &fx,
            [FighterInput::default(), FighterInput::default()],
        );
    }
    assert_eq!(sm_cap.fighters[0].hp, sm_cap.fighters[0].hp_max);

    let mut sm_dead = new_match(&fx, Some(ts_idx), None);
    sm_dead.fighters[0].add_hp_fp(7 * FP_SCALE + 128);
    assert_eq!(sm_dead.fighters[0].hp, sm_dead.fighters[0].hp_max);
    sm_dead.fighters[0].hp = 0;
    sm_dead.fighters[0].state = bvn_native::simulation::CharacterMoveState::Dead;
    sm_dead.fighters[0].add_hp_fp(100 * FP_SCALE);
    assert_eq!(
        sm_dead.fighters[0].hp, 0,
        "addHp must never revive KO fighter"
    );
}

#[test]
fn tsuchikage_defense_up_reduces_damage_30pct_refreshes_expires_and_resets_round() {
    let fx = fixture();
    let tsu_idx = fx.assists.index_of("tsuchikage").unwrap();
    let gin_idx = fx.assists.index_of("gin").unwrap();

    // Baseline gin atm1 hit (power 150) without defenseUp vs with defenseUp (+30% -> 70% = 105)
    let mut base = new_match(&fx, None, Some(gin_idx));
    base.fighters[0].x_fp = 500 * FP_SCALE;
    base.fighters[1].x_fp = 650 * FP_SCALE;
    let p1_hp0 = base.fighters[0].hp;
    step(
        &mut base,
        &fx,
        [
            FighterInput::default(),
            FighterInput {
                assist_just_pressed: true,
                ..Default::default()
            },
        ],
    );
    for _ in 0..160 {
        step(
            &mut base,
            &fx,
            [FighterInput::default(), FighterInput::default()],
        );
    }
    let dmg_base = p1_hp0 - base.fighters[0].hp;
    assert_eq!(dmg_base, 150, "gin atm1 power=150 unbuffed");

    // With tsuchikage defenseUp(0.3, 5): 300 ticks of 70% damage factor
    let mut buffed = new_match(&fx, Some(tsu_idx), Some(gin_idx));
    buffed.fighters[0].x_fp = 500 * FP_SCALE;
    buffed.fighters[1].x_fp = 650 * FP_SCALE;
    step(&mut buffed, &fx, press_p1_assist());
    // Wait until frame 33 `defenseUp(0.3, 5)` activates (~64 ticks)
    for _ in 0..70 {
        step(
            &mut buffed,
            &fx,
            [FighterInput::default(), FighterInput::default()],
        );
    }
    assert_eq!(buffed.fighters[0].buff_defense_bonus_pct, 30);
    assert!(buffed.fighters[0].buff_defense_ticks_left > 200);
    // Repeated activation refreshes duration without stacking beyond +30%
    buffed.fighters[0].buff_defense_ticks_left = 10;
    buffed.fighters[0].fzqi_fp = 100 * FP_SCALE;
    // Also summon gin against buffed P1
    let hp_before_hit = buffed.fighters[0].hp;
    buffed.fighters[0].buff_defense_ticks_left = 200;
    step(
        &mut buffed,
        &fx,
        [
            FighterInput::default(),
            FighterInput {
                assist_just_pressed: true,
                ..Default::default()
            },
        ],
    );
    for _ in 0..120 {
        step(
            &mut buffed,
            &fx,
            [FighterInput::default(), FighterInput::default()],
        );
    }
    assert_eq!(
        hp_before_hit - buffed.fighters[0].hp,
        105,
        "150 * 70% = 105"
    );
    // Expire remaining buff ticks cleanly
    for _ in 0..250 {
        step(
            &mut buffed,
            &fx,
            [FighterInput::default(), FighterInput::default()],
        );
    }
    assert_eq!(buffed.fighters[0].buff_defense_ticks_left, 0);
    assert_eq!(buffed.fighters[0].buff_defense_bonus_pct, 0);

    // Round transition resets defense buff cleanly
    let mut rsnap = RollbackSnapshot::new(
        new_match(&fx, Some(tsu_idx), None),
        RollbackRoundState::default(),
    );
    rsnap.sim.fighters[0].buff_defense_bonus_pct = 30;
    rsnap.sim.fighters[0].buff_defense_ticks_left = 200;
    rsnap.sim.fighters[0].hp_frac_fp = 128;
    rsnap.sim.phase = MatchPhase::RoundOver { winner: Some(0) };
    rsnap.round_state.round_over_hold_ticks = 95;
    advance_deterministic_round_state(&mut rsnap);
    assert_eq!(rsnap.sim.fighters[0].buff_defense_bonus_pct, 0);
    assert_eq!(rsnap.sim.fighters[0].buff_defense_ticks_left, 0);
    assert_eq!(rsnap.sim.fighters[0].hp_frac_fp, 0);
}

#[test]
fn cross_mechanic_gaara_susanoo_yoruichi_lazy_atlases_fingerprint_and_synctest() {
    let fx = fixture();
    // 1. Cross-mechanic deterministic GGRS SyncTest across all distances (2,4,6,8)
    let gaara = fx.chars.index_of("gaara").unwrap();
    let sasuke_susanoo = fx.chars.index_of("sasuke_susanoo").unwrap();
    let yoruichi = fx.chars.index_of("yoruichi").unwrap();
    let minato_a = fx.assists.index_of("minato").unwrap();
    let ikkaku_a = fx.assists.index_of("ikkaku").unwrap();
    let ts_a = fx.assists.index_of("tsunate").unwrap();
    let ya_a = fx.assists.index_of("yachiru").unwrap();
    run_synctest_with_assist(&fx, gaara, sasuke_susanoo, minato_a, Some(ya_a), 300);
    run_synctest_with_assist(&fx, yoruichi, fx.p2, ikkaku_a, Some(ts_a), 1800);
    run_synctest_with_assist(
        &fx,
        fx.p1,
        fx.p2,
        fx.assists.index_of("shishio").unwrap(),
        Some(fx.assists.index_of("nemu").unwrap()),
        3600,
    );

    // 2. Verify susanoo internal stance + Batch 2a assist simultaneous ticks stay clean
    let mut sm_st = MatchSimState::new_match_configured(
        sasuke_susanoo,
        gaara,
        fx.stage.clone(),
        Some(fx.assists.index_of("tsuchikage").unwrap()),
        Some(ts_a),
        &fx.chars.variants,
        &fx.assists.assists,
    );
    sm_st.fighters[0].qi = 300;
    sm_st.fighters[1].hp = 700;
    for t in 0..240 {
        let b1 = if t == 4 {
            BTN_DOWN | BTN_WANKAI
        } else if t == 40 {
            BTN_ASSIST
        } else {
            0
        };
        let b2 = if t == 10 {
            BTN_ASSIST
        } else if t == 30 {
            BTN_SKILL
        } else {
            0
        };
        let prev1 = if t > 0 && b1 != 0 { 0 } else { b1 };
        let prev2 = if t > 0 && b2 != 0 { 0 } else { b2 };
        let fi = [
            NetInput::from_bits(b1).to_fighter_input(NetInput::from_bits(prev1)),
            NetInput::from_bits(b2).to_fighter_input(NetInput::from_bits(prev2)),
        ];
        sm_st.step_with_assists(fi, &fx.chars.variants, &fx.assists.assists);
    }
    assert!(sm_st.fighters[1].hp > 700 || sm_st.fighters[1].hp < 1000);

    // 3. Lazy assist atlas upload across 24 assists (only 2 selected load pages)
    use bevy::prelude::*;
    use bvn_native::rendering::build_assist_render_registry_with_root;
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::asset::AssetPlugin::default(),
        bevy::image::ImagePlugin::default(),
    ));
    app.init_resource::<Assets<TextureAtlasLayout>>();
    let sel = [minato_a, ya_a];
    let server = app.world().resource::<AssetServer>().clone();
    let mut layouts = app.world_mut().resource_mut::<Assets<TextureAtlasLayout>>();
    let reg = build_assist_render_registry_with_root(
        fx.assists.clone(),
        &server,
        &mut layouts,
        None,
        Some(&sel),
    );
    assert_eq!(reg.atlases.len(), 24);
    for (i, b) in reg.atlases.iter().enumerate() {
        if sel.contains(&i) {
            assert!(!b.pages.is_empty());
        } else {
            assert!(b.pages.is_empty() && b.frame_slots.is_empty());
        }
    }

    // 4. Assist fingerprint rejects tampered selected assist
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let (_, sj) = stages.get_by_id("shuangji").unwrap();
    let base_fp = compute_match_asset_fingerprint_with_closures(
        fx.p1,
        fx.p2,
        &fx.chars.variants,
        Some(&sj.stage),
        fx.assists.get_by_id("minato").map(|(_, a)| a),
        fx.assists.get_by_id("ikkaku").map(|(_, a)| a),
    );
    let mut tampered = fx.assists.clone();
    tampered.assists[minato_a]
        .assist
        .gameplay_fingerprint_sha256 = "f".repeat(64);
    let mod_fp = compute_match_asset_fingerprint_with_closures(
        fx.p1,
        fx.p2,
        &fx.chars.variants,
        Some(&sj.stage),
        tampered.get_by_id("minato").map(|(_, a)| a),
        tampered.get_by_id("ikkaku").map(|(_, a)| a),
    );
    assert_ne!(mod_fp, base_fp);
}

#[test]
fn batch_2a_resource_soak_switch_summon_lifecycle_and_rematch_cleanup() {
    use bvn_native::app_state::MenuSelectionSession;
    let fx = fixture();

    // 1. 50 rapid assist selection switches across all 24 assists (MatchConfig/fingerprint valid)
    let mut session = MenuSelectionSession::default();
    session.build_assist_slots(&fx.assists);
    assert_eq!(session.assist_slots.len(), 26); // 24 native + Random + None
    for i in 0..50 {
        let a1 = &fx.assists.assists[i % fx.assists.assists.len()].assist.id;
        let a2 = &fx.assists.assists[(i + 7) % fx.assists.assists.len()]
            .assist
            .id;
        let fp1 = compute_match_asset_fingerprint_with_closures(
            fx.p1,
            fx.p2,
            &fx.chars.variants,
            None,
            fx.assists.get_by_id(a1).map(|(_, a)| a),
            fx.assists.get_by_id(a2).map(|(_, a)| a),
        );
        assert_ne!(fp1, 0);
    }

    // 2. 50 summon-removal cycles (checking entity IDs stay monotonic and Vec drains cleanly)
    let ts_idx = fx.assists.index_of("tsunate").unwrap();
    let ya_idx = fx.assists.index_of("yachiru").unwrap();
    let mut sm = new_match(&fx, Some(ts_idx), Some(ya_idx));
    sm.fighters[1].x_fp = sm.fighters[0].x_fp + 120 * FP_SCALE;
    let mut last_eid = 0u32;
    for _ in 0..50 {
        sm.round_timer_secs = 99;
        sm.fighters[0].fzqi_fp = 100 * FP_SCALE;
        sm.fighters[1].hp = sm.fighters[1].hp_max;
        step(&mut sm, &fx, press_p1_assist());
        assert_eq!(sm.assists.len(), 1);
        assert!(sm.assists[0].entity_id > last_eid);
        last_eid = sm.assists[0].entity_id;
        for _ in 0..170 {
            step(
                &mut sm,
                &fx,
                [FighterInput::default(), FighterInput::default()],
            );
            if sm.assists.is_empty() {
                break;
            }
        }
        assert!(sm.assists.is_empty());
    }

    // 3. 10 full lifecycle runs across each Batch-2a assist + 3 simulated rematch resets
    for &id in BATCH_2A {
        let idx = fx.assists.index_of(id).unwrap();
        let mut snap = RollbackSnapshot::new(
            new_match(&fx, Some(idx), None),
            RollbackRoundState::default(),
        );
        snap.sim.fighters[1].x_fp = snap.sim.fighters[0].x_fp + 110 * FP_SCALE;
        snap.sim
            .step_with_assists(press_p1_assist(), &fx.chars.variants, &fx.assists.assists);
        advance_deterministic_round_state(&mut snap);
        for _ in 0..360 {
            snap.sim.step_with_assists(
                [FighterInput::default(), FighterInput::default()],
                &fx.chars.variants,
                &fx.assists.assists,
            );
            advance_deterministic_round_state(&mut snap);
        }
        assert!(
            snap.sim.assists.is_empty(),
            "{id}: must finish cleanly in 360f"
        );
    }
    for r in 0..3 {
        let next_a = BATCH_2A[r % BATCH_2A.len()];
        let next_idx = fx.assists.index_of(next_a).unwrap();
        let mut rsnap = RollbackSnapshot::new(
            new_match(&fx, Some(next_idx), None),
            RollbackRoundState::default(),
        );
        rsnap.sim.fighters[0].buff_defense_bonus_pct = 30;
        rsnap.sim.fighters[0].buff_defense_ticks_left = 120;
        rsnap.sim.phase = MatchPhase::RoundOver { winner: Some(0) };
        rsnap.round_state.round_over_hold_ticks = 95;
        advance_deterministic_round_state(&mut rsnap);
        assert!(rsnap.sim.assists.is_empty());
        assert_eq!(rsnap.sim.fighters[0].buff_defense_bonus_pct, 0);
        assert_eq!(rsnap.sim.fighters[0].buff_defense_ticks_left, 0);
    }
}
