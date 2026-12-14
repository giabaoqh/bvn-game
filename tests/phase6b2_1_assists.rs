//! Phase 6B-2.1: catalog-driven assist batch 1 — activation, resources, lifecycle, hits,
//! original-evidence movement semantics, snapshot restoration and GGRS rollback.

use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::input::{NetInput, BTN_ASSIST};
use bvn_native::netcode::rollback::{
    advance_deterministic_round_state, RollbackRoundState, RollbackSnapshot,
};
use bvn_native::netcode::session::run_synctest_scenario;
use bvn_native::simulation::{FighterInput, MatchSimState, StageSimConfig, FP_SCALE};
use bvn_native::stage::StageRegistry;
use std::path::Path;

/// Assists promoted in Phase 6B-2.1 (see `docs/ASSIST_BATCH_1.md`).
const BATCH_1: &[&str] = &[
    "gin",
    "grimmjow",
    "halibel",
    "hinata",
    "hiruko",
    "ichigo_padipata",
    "ino",
    "jiraiya",
    "kenpachi",
    "obito_trueColors",
    "starrk",
    "suigetsu",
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

fn new_match(fx: &Fixture, p1_assist: usize, p2_assist: Option<usize>) -> MatchSimState {
    MatchSimState::new_match_configured(
        fx.p1,
        fx.p2,
        fx.stage.clone(),
        Some(p1_assist),
        p2_assist,
        &fx.chars.variants,
        &fx.assists.assists,
    )
}

fn press_assist() -> [FighterInput; 2] {
    [
        FighterInput {
            assist_just_pressed: true,
            ..Default::default()
        },
        FighterInput::default(),
    ]
}

fn step(sm: &mut MatchSimState, fx: &Fixture, inputs: [FighterInput; 2]) {
    sm.step_with_assists(inputs, &fx.chars.variants, &fx.assists.assists);
}

#[test]
fn registry_discovers_batch_and_preserves_existing_assists() {
    let fx = fixture();
    let ids = fx.assists.all_ids();
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(
        ids, sorted,
        "registry order must be stable (sorted dir names)"
    );
    for id in ["kon", "uryuu"].iter().chain(BATCH_1) {
        assert!(ids.contains(id), "missing native assist {id}");
    }
    // Every bundle on disk must be a playable `assist.xml` entry, never a random selector.
    for e in &fx.assists.manifest.assists {
        if e.id.starts_with("random") {
            assert!(!ids.contains(&e.id.as_str()));
        }
    }
    for id in &ids {
        let e = fx
            .assists
            .manifest
            .assists
            .iter()
            .find(|e| e.id == *id)
            .unwrap_or_else(|| panic!("bundle {id} not in assist.xml manifest"));
        assert!(e.has_swf_bundle, "{id}: manifest has_swf_bundle");
        let (_, a) = fx.assists.get_by_id(id).unwrap();
        assert_eq!(a.assist.gameplay_fingerprint_sha256.len(), 64);
        for hbs in a.assist.hitboxes_by_frame.values() {
            for hb in hbs {
                assert!(
                    a.assist.skills.iter().any(|s| s.id == hb.id),
                    "{id}: orphan hitbox"
                );
            }
        }
    }
}

#[test]
fn load_rejects_unsupported_timeline_methods_and_orphan_hitboxes() {
    let tmp = std::env::temp_dir().join(format!("bvn_6b21_reject_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let src = Path::new("generated/assists/gin");
    for case in ["method", "hitbox"] {
        let dir = tmp.join(case);
        std::fs::create_dir_all(&dir).unwrap();
        for f in std::fs::read_dir(src).unwrap() {
            let f = f.unwrap();
            std::fs::copy(f.path(), dir.join(f.file_name())).unwrap();
        }
        let mut v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("assist.json")).unwrap())
                .unwrap();
        if case == "method" {
            v["timeline_events"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({"frame": 20, "method": "addAttacker", "args": ["x"]}));
        } else {
            let (_, hbs) = v["hitboxes_by_frame"]
                .as_object_mut()
                .unwrap()
                .iter_mut()
                .next()
                .unwrap();
            hbs[0]["id"] = serde_json::json!("atm9");
        }
        std::fs::write(dir.join("assist.json"), v.to_string()).unwrap();
        let err = bvn_native::assist::load_assist_assets(&dir).expect_err("must reject");
        let msg = format!("{err:?}");
        assert!(
            msg.contains(if case == "method" {
                "unsupported timeline method 'addAttacker'"
            } else {
                "no defineAction HitVO"
            }),
            "{case}: {msg}"
        );
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn batch_activation_cost_spawn_lifecycle_and_hit() {
    let fx = fixture();
    for &id in BATCH_1 {
        let a_idx = fx.assists.index_of(id).unwrap();
        let def = &fx.assists.assists[a_idx].assist;
        let hit_ids: Vec<&str> = def.skills.iter().map(|s| s.id.as_str()).collect();

        // Invalid: insufficient fzqi (one unit below the `fzqi >= 100` threshold).
        let mut sm = new_match(&fx, a_idx, None);
        sm.fighters[0].fzqi_fp = 100 * FP_SCALE - 1;
        step(&mut sm, &fx, press_assist());
        assert!(sm.assists.is_empty(), "{id}: spawned with fzqi < 100");

        // Valid activation at the exact threshold; P2 placed at increasing distances until hit.
        // Hits need a non-empty `Rectangle.intersection` (`GameMainLogicCtrler.getHitObj`), so
        // edge-touching boxes miss: starrk's near HitVOs end at y=-21, exactly naruto's idle
        // `bdmn` top. A taller defender (kenpachi, `bdmn` top y=-40) is tried second.
        let mut hit_seen = false;
        let defenders = [fx.p2, fx.chars.index_of("kenpachi").unwrap()];
        for (def, dist) in defenders
            .iter()
            .flat_map(|&d| (40..=440).step_by(40).map(move |dist| (d, dist)))
        {
            let mut sm = MatchSimState::new_match_configured(
                fx.p1,
                def,
                fx.stage.clone(),
                Some(a_idx),
                None,
                &fx.chars.variants,
                &fx.assists.assists,
            );
            let owner_x = 300 * FP_SCALE;
            sm.fighters[0].x_fp = owner_x;
            sm.fighters[0].facing_right = true;
            sm.fighters[1].x_fp = owner_x + dist * FP_SCALE;
            sm.fighters[0].fzqi_fp = 100 * FP_SCALE;
            let hp0 = sm.fighters[1].hp;
            step(&mut sm, &fx, press_assist());
            assert_eq!(sm.assists.len(), 1, "{id}: spawn");
            assert_eq!(sm.fighters[0].fzqi_fp, 0, "{id}: full fzqi cost");
            let a = &sm.assists[0];
            assert_eq!(a.assist_id, id);
            assert_eq!(a.owner_fighter_id, 0);
            assert!(a.facing_right, "{id}: spawn facing = owner.direct");
            assert_eq!(a.anim_frame, 2, "{id}: goFight() -> gotoAndPlay(2)");
            let eid = a.entity_id;

            // Repeated press on the next tick must not spawn a second assist nor re-charge.
            step(&mut sm, &fx, press_assist());
            assert_eq!(sm.assists.len(), 1, "{id}: duplicate spawn");

            let mut ticks = 0;
            while !sm.assists.is_empty() {
                step(
                    &mut sm,
                    &fx,
                    [FighterInput::default(), FighterInput::default()],
                );
                assert!(sm.assists.iter().all(|x| x.entity_id == eid));
                ticks += 1;
                assert!(ticks < 2000, "{id}: assist never removed");
            }
            assert_eq!(
                sm.freeze_owner, None,
                "{id}: bisha freeze leaked past removal"
            );
            if sm.fighters[1].hp < hp0 {
                let hid = sm.fighters[1].last_hurt_hit_id.clone().unwrap_or_default();
                // `last_hurt_hit_id` may have been cleared by hurt resume; when present it
                // must be one of this assist's HitVO ids.
                assert!(
                    hid.is_empty() || hit_ids.contains(&hid.as_str()),
                    "{id}: {hid}"
                );
                hit_seen = true;
                break;
            }
        }
        assert!(hit_seen, "{id}: no HitVO connected at any tested distance");
    }
}

#[test]
fn move_to_target_respects_set_direct_flag() {
    // jiraiya f36: `moveToTarget(-150, 0, false)`; halibel f35: `moveToTarget(50, null, true)`.
    let fx = fixture();
    for (id, frame, set_direct) in [("jiraiya", 36_u32, false), ("halibel", 35, true)] {
        let a_idx = fx.assists.index_of(id).unwrap();
        let mut sm = new_match(&fx, a_idx, None);
        sm.fighters[0].x_fp = 600 * FP_SCALE;
        sm.fighters[0].facing_right = true;
        sm.fighters[1].x_fp = 900 * FP_SCALE;
        step(&mut sm, &fx, press_assist());
        let mut checked = false;
        for _ in 0..400 {
            let before = sm.assists.first().map(|a| (a.anim_frame, a.facing_right));
            let opp_x = sm.fighters[1].x_fp;
            step(
                &mut sm,
                &fx,
                [FighterInput::default(), FighterInput::default()],
            );
            let Some(a) = sm.assists.first() else { break };
            if before.map(|b| b.0) == Some(frame) && a.anim_frame == frame + 1 {
                let dir = if before.unwrap().1 { 1 } else { -1 };
                let dx = if id == "jiraiya" { -150 } else { 50 };
                // Position set from target, then this tick's velocity integrates once.
                let expected = opp_x + dx * FP_SCALE * dir;
                assert!(
                    (a.x_fp - expected).abs() <= 40 * FP_SCALE,
                    "{id}: x {} expected ~{}",
                    a.x_fp,
                    expected
                );
                if set_direct {
                    assert_eq!(a.facing_right, a.x_fp < opp_x, "{id}: re-faced to target");
                } else {
                    assert_eq!(a.facing_right, before.unwrap().1, "{id}: facing kept");
                }
                checked = true;
                break;
            }
        }
        assert!(checked, "{id}: frame {frame} not reached");
    }
}

#[test]
fn slow_down_events_trigger_global_slow_motion() {
    // suigetsu f35 `effect.slowDown(0.5)`; starrk f56 `effect.slowDown(0.5)`.
    let fx = fixture();
    for id in ["suigetsu", "starrk"] {
        let a_idx = fx.assists.index_of(id).unwrap();
        let mut sm = new_match(&fx, a_idx, None);
        step(&mut sm, &fx, press_assist());
        let mut seen = false;
        for _ in 0..400 {
            step(
                &mut sm,
                &fx,
                [FighterInput::default(), FighterInput::default()],
            );
            if sm.slow_down_ticks > 0 {
                assert_eq!(
                    sm.slow_down_rate_fp, 384,
                    "{id}: EffectCtrl.slowDown(1.5, ..)"
                );
                assert!(sm.slow_down_ticks <= 30, "{id}: 0.5s at 60 Hz");
                seen = true;
                break;
            }
            if sm.assists.is_empty() {
                break;
            }
        }
        assert!(seen, "{id}: slowDown never triggered");
    }
}

#[test]
fn same_assist_on_both_players_has_independent_ownership_and_ids() {
    let fx = fixture();
    let a_idx = fx.assists.index_of("grimmjow").unwrap();
    let mut sm = new_match(&fx, a_idx, Some(a_idx));
    step(
        &mut sm,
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
    assert_eq!(sm.assists.len(), 2, "both summoned on the same tick");
    assert_ne!(sm.assists[0].entity_id, sm.assists[1].entity_id);
    let owners: Vec<u8> = sm.assists.iter().map(|a| a.owner_fighter_id).collect();
    assert!(owners.contains(&0) && owners.contains(&1));
    assert_eq!(sm.fighters[0].fzqi_fp, 0);
    assert_eq!(sm.fighters[1].fzqi_fp, 0);
    for _ in 0..600 {
        step(
            &mut sm,
            &fx,
            [FighterInput::default(), FighterInput::default()],
        );
    }
    assert!(sm.assists.is_empty());
}

#[test]
fn snapshot_restore_mid_activation_is_bit_identical() {
    let fx = fixture();
    for &id in BATCH_1 {
        let a_idx = fx.assists.index_of(id).unwrap();
        let mut sm = new_match(&fx, a_idx, None);
        sm.fighters[1].x_fp = sm.fighters[0].x_fp + 120 * FP_SCALE;
        step(&mut sm, &fx, press_assist());
        for _ in 0..50 {
            step(
                &mut sm,
                &fx,
                [FighterInput::default(), FighterInput::default()],
            );
        }
        assert!(!sm.assists.is_empty(), "{id}: still active at checkpoint");
        let json = serde_json::to_string(&sm).unwrap();
        let mut restored = MatchSimState::from_json_checked(&json).unwrap();
        let mut cloned = sm.clone();
        for _ in 0..200 {
            step(
                &mut sm,
                &fx,
                [FighterInput::default(), FighterInput::default()],
            );
            step(
                &mut cloned,
                &fx,
                [FighterInput::default(), FighterInput::default()],
            );
            step(
                &mut restored,
                &fx,
                [FighterInput::default(), FighterInput::default()],
            );
        }
        assert_eq!(sm.state_hash(), cloned.state_hash(), "{id}: clone restore");
        assert_eq!(sm.state_hash(), restored.state_hash(), "{id}: json restore");
    }
}

/// Plain (no rollback) reference run with the same `NetInput -> FighterInput` path as the GGRS host.
fn plain_run(fx: &Fixture, sim: MatchSimState, inputs: &[[NetInput; 2]]) -> (u64, u128, u32) {
    let mut snap = RollbackSnapshot::new(sim, RollbackRoundState::default());
    let mut spawns = 0;
    for pair in inputs {
        let prev = [
            NetInput::from_bits(snap.prev_buttons[0]),
            NetInput::from_bits(snap.prev_buttons[1]),
        ];
        let fi = [
            pair[0].to_fighter_input(prev[0]),
            pair[1].to_fighter_input(prev[1]),
        ];
        snap.prev_buttons = [pair[0].buttons, pair[1].buttons];
        let before = snap.sim.assists.len();
        snap.sim
            .step_with_assists(fi, &fx.chars.variants, &fx.assists.assists);
        if snap.sim.assists.len() > before {
            spawns += (snap.sim.assists.len() - before) as u32;
        }
        advance_deterministic_round_state(&mut snap);
    }
    (
        snap.sim.state_hash(),
        compute_rollback_checksum(&snap),
        spawns,
    )
}

#[test]
fn ggrs_synctest_covers_assist_spawn_cost_and_removal_frames() {
    let fx = fixture();
    // Both players summon at frame 10 (P1) and 14 (P2); held 3 frames to probe rising-edge.
    let mut inputs = Vec::with_capacity(300);
    for t in 0..300usize {
        let b1 = if (10..13).contains(&t) { BTN_ASSIST } else { 0 };
        let b2 = if (14..17).contains(&t) { BTN_ASSIST } else { 0 };
        inputs.push([NetInput::from_bits(b1), NetInput::from_bits(b2)]);
    }
    for pair in BATCH_1.chunks(2) {
        let a1 = fx.assists.index_of(pair[0]).unwrap();
        let a2 = fx.assists.index_of(pair[pair.len() - 1]).unwrap();
        let mut base = new_match(&fx, a1, Some(a2));
        base.fighters[1].x_fp = base.fighters[0].x_fp + 160 * FP_SCALE;
        let (ref_hash, ref_ck, spawns) = plain_run(&fx, base.clone(), &inputs);
        assert_eq!(spawns, 2, "{pair:?}: exactly one spawn per player");
        for d in [2usize, 4, 6, 8] {
            let rep = run_synctest_scenario(
                base.clone(),
                RollbackRoundState::default(),
                &RollbackTuningConfig::synctest(d),
                &inputs,
                &fx.chars.variants,
                &fx.assists.assists,
            )
            .unwrap_or_else(|e| panic!("{pair:?} d={d}: {e}"));
            assert!(
                rep.rollback_count > 0,
                "{pair:?} d={d}: no rollbacks exercised"
            );
            assert_eq!(rep.max_rollback_distance as usize, d, "{pair:?} d={d}");
            assert_eq!(rep.final_sim_hash, ref_hash, "{pair:?} d={d}: resim drift");
            assert_eq!(rep.final_checksum, ref_ck, "{pair:?} d={d}: checksum drift");
            assert!(!rep.entity_report.duplicate_ids_found);
        }
    }
}

#[test]
fn v13_activation_is_level_triggered_and_allowed_while_defending() {
    // `FighterKeyCtrl.specailSkill()` = `GameInputer.special(type, 0)` (held), and
    // `FighterEventCtrl.addAssister` accepts `actionState` NORMAL (0) or DEFENCE_ING (20).
    let fx = fixture();
    let a_idx = fx.assists.index_of("gin").unwrap();

    // Holding the key while fzqi refills summons on the first legal tick (no new press needed).
    let mut sm = new_match(&fx, a_idx, None);
    sm.fighters[0].fzqi_fp = 100 * FP_SCALE - 51; // one `+0.2` animate tick short
    let held = [
        FighterInput {
            assist_held: true,
            ..Default::default()
        },
        FighterInput::default(),
    ];
    let mut spawned_at = None;
    for t in 0..10 {
        step(&mut sm, &fx, held);
        if !sm.assists.is_empty() {
            spawned_at = Some(t);
            break;
        }
    }
    assert!(
        spawned_at.is_some(),
        "held assist key must summon once fzqi reaches 100"
    );
    assert_eq!(sm.fighters[0].fzqi_fp, 0);

    // Defending owner may summon; Hurt owner may not.
    let mut sm = new_match(&fx, a_idx, None);
    sm.fighters[0].state = bvn_native::simulation::CharacterMoveState::Defending;
    step(&mut sm, &fx, held);
    assert_eq!(
        sm.assists.len(),
        1,
        "DEFENCE_ING (20) is a legal summon state"
    );
    let mut sm = new_match(&fx, a_idx, None);
    sm.fighters[0].state = bvn_native::simulation::CharacterMoveState::Hurt;
    step(&mut sm, &fx, held);
    assert!(sm.assists.is_empty(), "HURT_ING (21) must not summon");

    // NetInput round trip carries the level state.
    let ni = NetInput::from_bits(BTN_ASSIST);
    let fi = ni.to_fighter_input(ni);
    assert!(fi.assist_held && !fi.assist_just_pressed);
    assert_eq!(
        NetInput::from_fighter_input(&fi).buttons & BTN_ASSIST,
        BTN_ASSIST
    );
}

#[test]
fn v13_finish_fires_on_entering_total_frames_minus_one() {
    // `Assister.renderAnimate`: nextFrame(); if currentFrame == totalFrames - 1 -> finish(true).
    let fx = fixture();
    for id in ["kenpachi", "kon", "gin"] {
        let a_idx = fx.assists.index_of(id).unwrap();
        let total = fx.assists.assists[a_idx].assist.total_frames;
        let mut sm = new_match(&fx, a_idx, None);
        sm.fighters[1].x_fp = sm.fighters[0].x_fp + 2000 * FP_SCALE; // keep out of reach
        step(&mut sm, &fx, press_assist());
        let mut max_frame = 0;
        while let Some(a) = sm.assists.first() {
            max_frame = max_frame.max(a.anim_frame);
            step(
                &mut sm,
                &fx,
                [FighterInput::default(), FighterInput::default()],
            );
        }
        assert_eq!(
            max_frame,
            total - 1,
            "{id}: frame {total} must never be entered"
        );
    }
}

#[test]
fn v13_fzqi_persists_across_round_reset() {
    // `GameState.resetFight` only resets HP/position/direct; no fzqi write exists outside
    // `FighterEventCtrl.addAssister` (cost) and `TrainingCtrler` (training refill).
    let fx = fixture();
    let a_idx = fx.assists.index_of("gin").unwrap();
    let mut sim = new_match(&fx, a_idx, None);
    sim.fighters[0].fzqi_fp = 37 * FP_SCALE;
    sim.phase = bvn_native::simulation::MatchPhase::RoundOver { winner: Some(0) };
    let rs = RollbackRoundState::default();
    assert_eq!(rs.wins_to_win, 2);
    let mut snap = RollbackSnapshot::new(sim, rs);
    for _ in 0..2000 {
        advance_deterministic_round_state(&mut snap);
        if snap.round_state.round_number > 1 {
            break;
        }
    }
    assert!(snap.round_state.round_number > 1, "next round reached");
    assert!(snap.sim.assists.is_empty());
    assert_eq!(snap.sim.fighters[0].fzqi_fp, 37 * FP_SCALE);
}

/// Sim-level match fingerprint (`compute_match_asset_fingerprint_with_closures`, used for
/// `MatchSimState::asset_fingerprint` and `restore_checked`) must change when a selected
/// assist's gameplay data differs, and must ignore unselected assists.
/// Known gap (KNOWN_ISSUES.md): the LAN/Internet handshake compares the `MatchConfig`
/// fingerprint, which mixes assist ids only.
#[test]
fn assist_gameplay_fingerprint_changes_match_fingerprint_only_for_selected_assists() {
    use bvn_native::simulation::compute_match_asset_fingerprint_with_closures;
    let fx = fixture();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let (_, sj) = stages.get_by_id("shuangji").unwrap();
    let fp = |reg: &AssistRegistry| {
        compute_match_asset_fingerprint_with_closures(
            fx.p1,
            fx.p2,
            &fx.chars.variants,
            Some(&sj.stage),
            reg.get_by_id("starrk").map(|(_, a)| a),
            reg.get_by_id("gin").map(|(_, a)| a),
        )
    };
    let base = fp(&fx.assists);
    let mut peer = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let i = peer.index_of("starrk").unwrap();
    peer.assists[i].assist.gameplay_fingerprint_sha256 = "0".repeat(64);
    assert_ne!(
        fp(&peer),
        base,
        "selected assist data change must change the fingerprint"
    );
    let mut other = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let j = other.index_of("hiruko").unwrap();
    other.assists[j].assist.gameplay_fingerprint_sha256 = "0".repeat(64);
    assert_eq!(
        fp(&other),
        base,
        "unselected assist must not affect the fingerprint"
    );
}

#[test]
fn match_loading_uploads_only_selected_assist_atlases() {
    use bevy::prelude::*;
    use bvn_native::rendering::build_assist_render_registry_with_root;
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::asset::AssetPlugin::default(),
        bevy::image::ImagePlugin::default(),
    ));
    app.init_resource::<Assets<TextureAtlasLayout>>();
    let sel = [
        assists.index_of("ino").unwrap(),
        assists.index_of("kon").unwrap(),
    ];
    let server = app.world().resource::<AssetServer>().clone();
    let mut layouts = app.world_mut().resource_mut::<Assets<TextureAtlasLayout>>();
    let reg = build_assist_render_registry_with_root(
        assists.clone(),
        &server,
        &mut layouts,
        None,
        Some(&sel),
    );
    assert_eq!(reg.atlases.len(), assists.assists.len());
    for (i, b) in reg.atlases.iter().enumerate() {
        let want = assists.assists[i].atlas.pages.len();
        if sel.contains(&i) {
            assert_eq!(
                b.pages.len(),
                want,
                "selected assist {i} must load all pages"
            );
        } else {
            assert!(
                b.pages.is_empty() && b.frame_slots.is_empty(),
                "assist {i} must stay unloaded"
            );
        }
    }
}

#[test]
fn assist_selection_slots_follow_registry_without_hardcoded_count() {
    use bvn_native::app_state::{AssistGridSlot, MenuSelectionSession};
    let fx = fixture();
    let mut session = MenuSelectionSession::default();
    session.build_assist_slots(&fx.assists);
    // One slot per native assist in registry order, then Random, then None.
    assert_eq!(session.assist_slots.len(), fx.assists.assists.len() + 2);
    for (slot, a) in session.assist_slots.iter().zip(&fx.assists.assists) {
        assert!(
            matches!(slot, AssistGridSlot::Assist { id, playable: true, .. } if *id == a.assist.id)
        );
    }
    assert!(matches!(
        session.assist_slots[fx.assists.assists.len()],
        AssistGridSlot::Random { .. }
    ));
    assert!(matches!(
        session.assist_slots.last(),
        Some(AssistGridSlot::None)
    ));
    // Unlinked fz SWFs and random selectors are never registry entries.
    for id in [
        "aizen",
        "harribel",
        "obito",
        "soifong",
        "stake",
        "yin",
        "random",
        "random_bleach",
    ] {
        assert!(
            fx.assists.index_of(id).is_none(),
            "{id} must not be selectable"
        );
    }
}
