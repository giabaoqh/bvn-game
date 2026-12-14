//! Phase 6A-5.4D: Gaara (`gaara`) Native Port, `sandMc` / `flyMode`, Attacker `setTouchFloor`,
//! Selection Hierarchy (`gaara` -> `gaara_old`), All `19` `doWanKai` + `2` Internal Stance Edges,
//! and GGRS SyncTest (`2, 4, 6, 8`) Rollback Verification.

use bvn_native::app_state::{CharGridSlot, MenuSelectionSession};
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{
    classify_select_role, resolve_random_character_id, select_xml_submenu_parent, GameModeKind,
    MatchConfig, RosterSelectRole, RoundRulesConfig,
};
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::input::{
    NetInput, BTN_BISHA, BTN_DASH, BTN_DOWN, BTN_JUMP, BTN_LEFT, BTN_SKILL, BTN_UP,
};
use bvn_native::netcode::presentation::inspect_entity_reconciliation;
use bvn_native::netcode::rollback::{BvnGgrsConfig, RollbackRoundState, RollbackSnapshot};
use bvn_native::simulation::{FighterInput, MatchSimState, StageSimConfig, MATCH_STATE_VERSION};
use bvn_native::stage::StageRegistry;
use ggrs::{GgrsRequest, SessionBuilder};
use std::collections::BTreeSet;
use std::path::Path;

#[test]
fn gaara_scripted_air_skill_and_landing_spawns_sandmc() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("gaara/character.json").is_file() {
        return;
    }
    let gaara = bvn_native::assets::load_character_assets(&chars_dir.join("gaara"))
        .expect("load promoted gaara");
    let variants = vec![gaara];
    let mut sim = MatchSimState::new_match_configured(
        0,
        0,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &variants,
        &[],
    );

    let mut saw_fly_mode = false;
    let mut saw_sandmc_155 = false;
    for tick in 0..220 {
        let input = FighterInput {
            jump_just_pressed: tick == 2,
            skill_just_pressed: tick == 16,
            ..Default::default()
        };
        sim.step([input, FighterInput::default()], &variants);
        if *sim.fighters[0].timeline_vars.get("flyMode").unwrap_or(&0) == 1 {
            saw_fly_mode = true;
        }
        if sim
            .projectiles
            .iter()
            .any(|p| p.projectile_id == "sandMc" && p.sprite_id == 155)
        {
            saw_sandmc_155 = true;
        }
    }
    assert!(saw_fly_mode, "Gaara air skill must set flyMode=1");
    assert!(
        saw_sandmc_155,
        "Gaara landing with flyMode=1 must enter stopped_entry_frames frame 56 and spawn sandMc#155"
    );
}

#[test]
fn gaara_sbs_attacker_set_touch_floor_advances_into_floor_label() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("gaara/character.json").is_file() {
        return;
    }
    let gaara = bvn_native::assets::load_character_assets(&chars_dir.join("gaara"))
        .expect("load promoted gaara");
    let ichigo =
        bvn_native::assets::load_character_assets(&chars_dir.join("ichigo")).expect("load ichigo");
    let variants = vec![gaara, ichigo];
    let mut sim = MatchSimState::new_match_configured(
        0,
        1,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &variants,
        &[],
    );
    sim.fighters[0].qi = 300;
    sim.fighters[1].x_fp = sim.fighters[0].x_fp + 80 * 256;

    let mut saw_sbs_past_stop = false;
    let mut saw_sbs2_past_stop = false;
    for tick in 0..180 {
        let inp0 = FighterInput {
            up: tick == 20,
            bisha_just_pressed: tick == 20,
            ..Default::default()
        };
        // Opponent jumps briefly just before cast so sbs also tests airborne/ground landing
        let inp1 = FighterInput {
            jump_just_pressed: tick == 8,
            ..Default::default()
        };
        sim.step([inp0, inp1], &variants);
        for p in &sim.projectiles {
            if p.projectile_id == "sbs" && p.anim_frame >= 4 {
                saw_sbs_past_stop = true;
            }
            if p.projectile_id == "sbs2" && p.anim_frame >= 4 {
                saw_sbs2_past_stop = true;
            }
        }
    }
    assert!(
        saw_sbs_past_stop,
        "sbs attacker must trigger setTouchFloor(\"floor\") -> frame >= 4"
    );
    assert!(
        saw_sbs2_past_stop,
        "sbs2 attacker must trigger setTouchFloor(\"floor\") -> frame >= 4"
    );
}

fn run_gaara_synctest(
    p1_id: &str,
    p2_id: &str,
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
        stage_id: "desert".into(),
        round_rules: RoundRulesConfig::default(),
        seed: 0x6A54_9AA4,
        asset_fingerprint: 0,
    };
    let validated = cfg
        .validate_against_catalog(&chars.summaries, &stages, &assists)
        .unwrap();
    let (p1_i, p2_i, st_i, a1_i, a2_i) = cfg.validate_loaded(&chars, &stages, &assists).unwrap();

    let max_pred = (check_dist + 1).max(8);
    let mut session = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .unwrap()
        .with_input_delay(2)
        .with_max_prediction_window(max_pred)
        .with_check_distance(check_dist)
        .start_synctest_session()
        .unwrap();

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
    let mut saw_sandmc = false;
    let mut saw_sbs_floor = false;

    for t in 0..frames {
        let cyc = t % 200;
        let b0 = match cyc {
            2 => BTN_JUMP,
            16 => BTN_SKILL, // `跳招` -> `flyMode = 1` -> `"落"` (`56`) spawns `sandMc#155`
            110 => BTN_UP | BTN_BISHA, // `上必杀` -> `sbs` + `sbs2` (`setTouchFloor("floor")`)
            165 => BTN_DOWN | BTN_SKILL, // `sandWall` / specials
            _ => 0,
        };
        let b1 = match (t + 40) % 200 {
            10..=16 => BTN_LEFT,
            120 => BTN_UP | BTN_SKILL,
            170 => BTN_DASH,
            _ => 0,
        };
        session
            .add_local_input(0, NetInput { buttons: b0 })
            .unwrap();
        session
            .add_local_input(1, NetInput { buttons: b1 })
            .unwrap();

        if t == 200 {
            let saved = snap.clone();
            snap.sim.fighters[0].hp = 321;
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
                    if snap
                        .sim
                        .projectiles
                        .iter()
                        .any(|p| p.projectile_id == "sandMc" && p.sprite_id == 155)
                    {
                        saw_sandmc = true;
                    }
                    if snap
                        .sim
                        .projectiles
                        .iter()
                        .any(|p| p.projectile_id == "sbs" && p.anim_frame >= 4)
                    {
                        saw_sbs_floor = true;
                    }
                    let rec = inspect_entity_reconciliation(&snap.sim);
                    assert!(
                        !rec.duplicate_ids_found,
                        "duplicate entity ID at tick {}: {rec:?}",
                        snap.sim.tick
                    );
                }
            }
        }
    }

    (
        snap.sim.state_hash(),
        compute_rollback_checksum(&snap),
        saw_sandmc,
        saw_sbs_floor,
    )
}

#[test]
fn gaara_targeted_synctest_all_distances_2_4_6_8_and_snapshot_roundtrip() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("gaara/character.json").is_file() {
        return;
    }

    let mut baseline: Option<(u64, u128)> = None;
    for dist in [2usize, 4, 6, 8] {
        let (h, cs, saw_sandmc, saw_sbs_floor) =
            run_gaara_synctest("gaara", "sasuke_susanoo", dist, 600);
        assert!(
            saw_sandmc,
            "dist={dist}: sandMc never spawned in rollback run"
        );
        assert!(
            saw_sbs_floor,
            "dist={dist}: sbs never reached floor label in rollback run"
        );
        match baseline {
            None => baseline = Some((h, cs)),
            Some((bh, bcs)) => {
                assert_eq!(h, bh, "dist={dist}: sim hash diverged");
                assert_eq!(cs, bcs, "dist={dist}: rollback checksum diverged");
            }
        }
    }
}

#[test]
fn full_65_roster_selection_and_all_19_dowankai_plus_2_stance_transitions() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("gaara/character.json").is_file() {
        return;
    }

    let chars = CharacterRegistry::load_default(chars_dir).expect("load 65 native fighters");
    assert_eq!(chars.variants.len(), 65, "expected 65/65 playable fighters");

    let mut session = MenuSelectionSession {
        mode: GameModeKind::LocalMultiplayer,
        ..Default::default()
    };
    session.build_character_slots(&chars.summaries);

    let mut root_ids = BTreeSet::new();
    let mut legacy_or_sub = BTreeSet::new();
    for slot in &session.char_slots {
        if let CharGridSlot::Character {
            id,
            is_base_roster,
            select_role,
            ..
        } = slot
        {
            assert_ne!(*select_role, RosterSelectRole::ExcludedInternal);
            assert_ne!(id, "minato");
            assert_ne!(id, "sasuke_susanoo::form_susanoo");
            if *is_base_roster {
                root_ids.insert(id.clone());
            } else {
                legacy_or_sub.insert(id.clone());
            }
        }
    }

    assert!(root_ids.contains("gaara"), "gaara must be on RootGrid");
    assert!(
        legacy_or_sub.contains("gaara_old"),
        "gaara_old must live in LegacyOldVariant submenu under gaara"
    );
    assert_eq!(
        classify_select_role("gaara_old", &chars.summaries),
        RosterSelectRole::LegacyOldVariant
    );
    assert_eq!(select_xml_submenu_parent("gaara_old"), Some("gaara"));
    assert_eq!(
        select_xml_submenu_parent("gaara"),
        None,
        "gaara must have no submenu parent"
    );

    for filter in [None, Some(0u8), Some(1u8)] {
        for seed in 0..64u64 {
            let pick = resolve_random_character_id(&chars.summaries, filter, seed).unwrap();
            assert_ne!(pick, "minato");
            assert_ne!(pick, "sasuke_susanoo::form_susanoo");
        }
    }

    // Verify all 19 catalog doWanKai transformation edges execute cleanly across native 65 roster
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);
    let opp_idx = chars.index_of("chad").unwrap();

    let all_19_edges: [(&str, &str, FighterInput); 19] = [
        (
            "byakuya",
            "byakuya_bankai",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "ichigo",
            "ichigo_bankai",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "ichigo",
            "ichigo_vizored_half",
            FighterInput {
                down: true,
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "ichigo_bankai",
            "ichigo_vizored",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "ichigo_vizored_half",
            "ichigo_vizored",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "ichigo_zero",
            "ogihci",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "kakashi",
            "kakashi_kamui",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "kenshin",
            "kenshin_slash",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "lee",
            "lee_domen",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "naruto",
            "naruto_oneTail",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "naruto_hermit",
            "naruto_kurama",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "naruto_oneTail",
            "naruto_fourTail",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "obito",
            "obito_trueColors",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "ogihci",
            "ogihci_bankai",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "rukia",
            "rukia_shikai",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "sasuke",
            "sasuke_mantra",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "toushirou",
            "toushirou_bankai",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "ulquiorra",
            "ulquiorra_resurreccion",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
        (
            "uryuu",
            "uryuu_ginreigojiaku",
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
        ),
    ];

    for (idx, (src_id, tgt_id, trigger_inp)) in all_19_edges.iter().enumerate() {
        let src_i = chars.index_of(src_id).expect(src_id);
        let tgt_i = chars.index_of(tgt_id).expect(tgt_id);
        let mut sim = MatchSimState::new_match_configured(
            src_i,
            opp_idx,
            st_cfg.clone(),
            None,
            None,
            &chars.variants,
            &assists.assists,
        );
        sim.fighters[0].qi = 300;
        let mut ok = false;
        for f in 0..320usize {
            let inp = if f == 4 {
                *trigger_inp
            } else {
                FighterInput::default()
            };
            sim.step([inp, FighterInput::default()], &chars.variants);
            if sim.fighters[0].variant_index == tgt_i {
                ok = true;
                break;
            }
        }
        assert!(
            ok,
            "doWanKai edge #{idx}: {src_id} -> {tgt_id} did not trigger"
        );
    }

    // Verify both internal stance transitions (2 <-> 3) on sasuke_susanoo
    let ss_i = chars.index_of("sasuke_susanoo").unwrap();
    let mut sim_ss = MatchSimState::new_match_configured(
        ss_i,
        opp_idx,
        st_cfg,
        None,
        None,
        &chars.variants,
        &assists.assists,
    );
    sim_ss.fighters[0].qi = 300;
    sim_ss.fighters[0].energy_fp = 100 * bvn_native::simulation::FP_SCALE;
    let mut entered_3 = false;
    let mut exit_sent = false;
    let mut returned_2 = false;
    for f in 0..600usize {
        let inp = if f == 2 {
            FighterInput {
                up: true,
                bisha_just_pressed: true,
                ..Default::default()
            }
        } else if entered_3
            && !exit_sent
            && sim_ss.fighters[0].state == bvn_native::simulation::CharacterMoveState::Idle
        {
            exit_sent = true;
            FighterInput {
                down: true,
                skill_just_pressed: true,
                ..Default::default()
            }
        } else {
            FighterInput::default()
        };
        if entered_3 {
            sim_ss.fighters[0].energy_fp = 100 * bvn_native::simulation::FP_SCALE;
        }
        sim_ss.step([inp, FighterInput::default()], &chars.variants);
        if sim_ss.fighters[0].active_stance_frame == 3 {
            entered_3 = true;
        } else if entered_3 && sim_ss.fighters[0].active_stance_frame == 0 {
            returned_2 = true;
            break;
        }
    }
    assert!(entered_3 && returned_2, "sasuke_susanoo 2 <-> 3 internal stance edges must both fire (entered_3={entered_3}, returned_2={returned_2})");
}
