//! Phase 6A-5.1D: First-Batch Tier-4 Fighters (7 New Variants / 50 Total Native Variants),
//! `doWanKai` Chains (17/19 Edges), `select.xml` Hierarchy, `Random` Filters & Asset Fingerprints.

use bvn_native::animation::{EventCategory, TypedAnimationEvent};
use bvn_native::app_state::{CharGridSlot, MenuSelectionSession};
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{
    classify_select_role, resolve_random_character_id, select_xml_submenu_parent, GameModeKind,
    MatchConfig, RosterSelectRole, RoundRulesConfig,
};
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::input::{NetInput, BTN_DOWN, BTN_WANKAI};
use bvn_native::netcode::lan_session::{scripted_net_inputs, LanPlayerRole};
use bvn_native::netcode::rollback::{BvnGgrsConfig, RollbackRoundState, RollbackSnapshot};
use bvn_native::simulation::{FighterInput, MatchSimState, StageSimConfig, MATCH_STATE_VERSION};
use bvn_native::stage::StageRegistry;
use bvn_native::ui::sanitize_ui_name;
use ggrs::{GgrsRequest, SessionBuilder};
use std::collections::BTreeSet;
use std::path::Path;

const SEVEN_NEW_TIER4_VARIANTS: [(&str, RosterSelectRole); 7] = [
    ("byakuya_bankai", RosterSelectRole::DualListed),
    ("ichigo_vizored_half", RosterSelectRole::SubmenuOnly),
    ("itachi_old", RosterSelectRole::LegacyOldVariant),
    ("aizen", RosterSelectRole::RootGrid),
    ("kenpachi", RosterSelectRole::RootGrid),
    ("orihime", RosterSelectRole::RootGrid),
    ("lee", RosterSelectRole::RootGrid),
];

#[test]
fn seven_tier4_batch1_bundles_events_and_50_variant_smoke_determinism() {
    let chars_dir = Path::new("generated/characters");
    for (cid, _) in SEVEN_NEW_TIER4_VARIANTS {
        if !chars_dir.join(cid).join("character.json").is_file() {
            return;
        }
    }

    let chars = CharacterRegistry::load_default(chars_dir).expect("load all 50 chars");
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).expect("assists");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("stages");
    assert!(chars.variants.len() >= 50);

    let mut session = MenuSelectionSession::default();
    session.build_character_slots(&chars.summaries);
    assert!(session.char_slots.len() >= 53); // 50+ fighters + 3 Random selectors

    for (cid, expected_role) in SEVEN_NEW_TIER4_VARIANTS {
        let idx = chars.index_of(cid).expect(cid);
        let loaded = chars.get(idx).unwrap();
        assert!(!loaded.animations.clips.is_empty(), "{cid} clips");
        assert_eq!(loaded.character.gameplay_fingerprint_sha256.len(), 64);

        for clip in &loaded.animations.clips {
            for ev in &clip.events {
                let typed = TypedAnimationEvent::from_raw(ev);
                assert_ne!(
                    typed.category(),
                    EventCategory::Unsupported,
                    "unsupported event on {cid}::{}: {:?}",
                    clip.label,
                    ev
                );
            }
        }

        let slot = session
            .char_slots
            .iter()
            .find(|s| matches!(s, CharGridSlot::Character { id, .. } if id == cid))
            .expect("slot present");
        if let CharGridSlot::Character {
            select_role, name, ..
        } = slot
        {
            assert_eq!(*select_role, expected_role, "{cid} select_role");
            let ui_lbl = sanitize_ui_name(cid, name);
            assert!(
                !ui_lbl.is_empty() && ui_lbl.is_ascii(),
                "{cid} ascii ui label"
            );
        }
    }

    // Smoke-run ALL 50 native variants deterministically (`240f` dual-run check)
    let stage_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);
    let h_inputs = scripted_net_inputs(LanPlayerRole::Host, 240);
    let g_inputs = scripted_net_inputs(LanPlayerRole::Guest, 240);
    let opp_idx = chars.index_of("ichigo").unwrap();

    for (v_idx, var) in chars.variants.iter().enumerate() {
        let mut sim_a = MatchSimState::new_match_configured(
            v_idx,
            opp_idx,
            stage_cfg.clone(),
            Some(0),
            Some(1 % assists.assists.len()),
            &chars.variants,
            &assists.assists,
        );
        let mut sim_b = sim_a.clone();
        let mut prev0 = NetInput::default();
        let mut prev1 = NetInput::default();
        for t in 0..240usize {
            let n0 = h_inputs[t];
            let n1 = g_inputs[t];
            let f0 = n0.to_fighter_input(prev0);
            let f1 = n1.to_fighter_input(prev1);
            prev0 = n0;
            prev1 = n1;
            sim_a.step_with_assists([f0, f1], &chars.variants, &assists.assists);
            sim_b.step_with_assists([f0, f1], &chars.variants, &assists.assists);
        }
        assert_eq!(
            sim_a.state_hash(),
            sim_b.state_hash(),
            "240f deterministic smoke hash mismatch on {}",
            var.character.id
        );
    }
}

#[test]
fn select_xml_50_variant_hierarchy_and_random_filters_exclude_unlinked_and_submenu() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("lee/character.json").is_file() {
        return;
    }
    let chars = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
    assert!(chars.summaries.len() >= 50);

    // Hierarchy checks
    assert_eq!(
        classify_select_role("byakuya_bankai", &chars.summaries),
        RosterSelectRole::DualListed
    );
    assert_eq!(select_xml_submenu_parent("byakuya_bankai"), Some("byakuya"));
    assert_eq!(
        classify_select_role("ichigo_vizored_half", &chars.summaries),
        RosterSelectRole::SubmenuOnly
    );
    assert_eq!(
        select_xml_submenu_parent("ichigo_vizored_half"),
        Some("ichigo")
    );
    assert_eq!(
        classify_select_role("itachi_old", &chars.summaries),
        RosterSelectRole::LegacyOldVariant
    );
    assert_eq!(select_xml_submenu_parent("itachi_old"), Some("itachi"));

    // Excluded internal / unlinked SWFs MUST remain absent
    for forbidden in ["minato", "form_susanoo"] {
        assert!(
            chars.index_of(forbidden).is_none(),
            "internal/unlinked `{forbidden}` must not enter selectable roster"
        );
    }

    // Random never picks SubmenuOnly or LegacyOldVariant, and CAN pick DualListed & RootGrid
    let mut seen_random = BTreeSet::new();
    for seed in 1u64..=400 {
        let pick = resolve_random_character_id(&chars.summaries, None, seed).expect("random pick");
        let role = classify_select_role(&pick, &chars.summaries);
        assert!(
            role.is_root_playable(),
            "random picked non-eligible `{pick}` with role {role:?}"
        );
        seen_random.insert(pick);
    }
    assert!(!seen_random.contains("ichigo_vizored_half"));
    assert!(!seen_random.contains("itachi_old"));
    assert!(!seen_random.contains("lee_domen"));
}

#[test]
fn batch1_wankai_transformation_chains_and_rollback_across_wankai_verify() {
    let chars_dir = Path::new("generated/characters");
    for req in [
        "byakuya",
        "byakuya_bankai",
        "ichigo",
        "ichigo_vizored_half",
        "ichigo_vizored",
        "lee",
        "lee_domen",
    ] {
        if !chars_dir.join(req).join("character.json").is_file() {
            return;
        }
    }

    let mut reg_a = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
    reg_a.ensure_loaded_closure("byakuya").unwrap();
    reg_a.ensure_loaded_closure("ichigo").unwrap();
    reg_a.ensure_loaded_closure("lee").unwrap();

    // Fingerprint invariance across opposite load order
    let mut reg_b = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
    reg_b.ensure_loaded_closure("lee").unwrap();
    reg_b.ensure_loaded_closure("ichigo").unwrap();
    reg_b.ensure_loaded_closure("byakuya").unwrap();

    let cfg = MatchConfig {
        schema_version: MATCH_STATE_VERSION,
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: "ichigo".into(),
        p2_character_id: "byakuya".into(),
        p1_assist_id: Some("kon".into()),
        p2_assist_id: Some("uryuu".into()),
        stage_id: "shuangji".into(),
        round_rules: RoundRulesConfig::default(),
        seed: 0x6A51_1719,
        asset_fingerprint: 0,
    };
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let val_a = cfg
        .validate_against_catalog(&reg_a.summaries, &stages, &assists)
        .unwrap();
    let val_b = cfg
        .validate_against_catalog(&reg_b.summaries, &stages, &assists)
        .unwrap();
    assert_eq!(val_a.expected_fingerprint, val_b.expected_fingerprint);

    // 1. Verify 2-step Ichigo chain: `ichigo` -> `ichigo_vizored_half` -> `ichigo_vizored`,
    //    AND `byakuya` -> `byakuya_bankai` inside SyncTest rollback (`dist=4`)
    let i_ichigo = reg_a.index_of("ichigo").unwrap();
    let i_half = reg_a.index_of("ichigo_vizored_half").unwrap();
    let i_full = reg_a.index_of("ichigo_vizored").unwrap();
    let i_bya = reg_a.index_of("byakuya").unwrap();
    let i_bya_bk = reg_a.index_of("byakuya_bankai").unwrap();

    let mut linear = MatchSimState::new_match(i_ichigo, i_bya);
    linear.fighters[0].qi = 300;
    linear.fighters[1].qi = 300;

    let mut session = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .unwrap()
        .with_input_delay(0)
        .with_max_prediction_window(8)
        .with_check_distance(4)
        .start_synctest_session()
        .unwrap();
    let mut ggrs_snap = RollbackSnapshot::new(linear.clone(), RollbackRoundState::default());

    let mut saw_half = false;
    let mut saw_full = false;
    let mut saw_bya_bk = false;
    let mut prev0 = NetInput::default();
    let mut prev1 = NetInput::default();

    for t in 0..560usize {
        let mut b0 = 0u16;
        let mut b1 = 0u16;
        if t == 10 {
            b0 |= BTN_DOWN | BTN_WANKAI; // `万解S` -> `ichigo_vizored_half`
        } else if t == 320 {
            b0 |= BTN_WANKAI; // `万解` -> `ichigo_vizored`
        }
        if t == 20 {
            b1 |= BTN_WANKAI;
        }
        let n0 = NetInput { buttons: b0 };
        let n1 = NetInput { buttons: b1 };
        let f0 = n0.to_fighter_input(prev0);
        let f1 = n1.to_fighter_input(prev1);
        prev0 = n0;
        prev1 = n1;
        linear.step([f0, f1], &reg_a.variants);
        if linear.fighters[0].variant_index == i_half {
            saw_half = true;
            linear.fighters[0].qi = 300;
        }
        if linear.fighters[0].variant_index == i_full {
            saw_full = true;
        }
        if linear.fighters[1].variant_index == i_bya_bk {
            saw_bya_bk = true;
        }

        session.add_local_input(0, n0).unwrap();
        session.add_local_input(1, n1).unwrap();
        let reqs = session.advance_frame().unwrap();
        for req in reqs {
            match req {
                GgrsRequest::SaveGameState { cell, frame } => {
                    cell.save(frame, Some(ggrs_snap.clone()), None);
                }
                GgrsRequest::LoadGameState { cell, .. } => {
                    ggrs_snap = cell.load().unwrap();
                }
                GgrsRequest::AdvanceFrame { inputs } => {
                    let p0 = NetInput {
                        buttons: ggrs_snap.prev_buttons[0],
                    };
                    let p1 = NetInput {
                        buttons: ggrs_snap.prev_buttons[1],
                    };
                    let df0 = inputs[0].0.to_fighter_input(p0);
                    let df1 = inputs[1].0.to_fighter_input(p1);
                    ggrs_snap.prev_buttons = [inputs[0].0.buttons, inputs[1].0.buttons];
                    ggrs_snap.sim.step([df0, df1], &reg_a.variants);
                    if ggrs_snap.sim.fighters[0].variant_index == i_half {
                        ggrs_snap.sim.fighters[0].qi = 300;
                    }
                }
            }
        }
    }
    assert!(saw_half, "ichigo must transform into ichigo_vizored_half");
    assert!(
        saw_full,
        "ichigo_vizored_half must chain into ichigo_vizored"
    );
    assert!(saw_bya_bk, "byakuya must transform into byakuya_bankai");
    assert_eq!(ggrs_snap.sim.state_hash(), linear.state_hash());
    let mut linear_snap = RollbackSnapshot::new(linear, RollbackRoundState::default());
    linear_snap.prev_buttons = [prev0.buttons, prev1.buttons];
    assert_eq!(
        compute_rollback_checksum(&ggrs_snap),
        compute_rollback_checksum(&linear_snap)
    );

    // 2. Verify `lee` -> `lee_domen`
    let i_lee = reg_a.index_of("lee").unwrap();
    let i_domen = reg_a.index_of("lee_domen").unwrap();
    let mut lee_sim = MatchSimState::new_match(i_lee, i_bya);
    lee_sim.fighters[0].qi = 300;
    lee_sim.step(
        [
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg_a.variants,
    );
    for _ in 0..80 {
        lee_sim.step(
            [FighterInput::default(), FighterInput::default()],
            &reg_a.variants,
        );
    }
    assert_eq!(
        lee_sim.fighters[0].variant_index, i_domen,
        "lee doWanKai must transition into lee_domen"
    );
}
