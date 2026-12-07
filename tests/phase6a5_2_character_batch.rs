//! Phase 6A-5.2C: Tier-4 Batch 2 Fighters (5 New Variants / 55 Total Native Variants),
//! `19/19` `doWanKai` Transformation Chains (`kakashi -> kakashi_kamui`, `uryuu -> uryuu_ginreigojiaku`),
//! `select.xml` Hierarchy, `Random` Filters & Deterministic Fingerprints.

use bvn_native::animation::{EventCategory, TypedAnimationEvent};
use bvn_native::app_state::{CharGridSlot, MenuSelectionSession};
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{
    classify_select_role, resolve_random_character_id, select_xml_submenu_parent, GameModeKind,
    MatchConfig, RosterSelectRole, RoundRulesConfig,
};
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::input::{NetInput, BTN_WANKAI};
use bvn_native::netcode::lan_session::{scripted_net_inputs, LanPlayerRole};
use bvn_native::netcode::rollback::{BvnGgrsConfig, RollbackRoundState, RollbackSnapshot};
use bvn_native::simulation::{MatchSimState, StageSimConfig, MATCH_STATE_VERSION};
use bvn_native::stage::StageRegistry;
use bvn_native::ui::sanitize_ui_name;
use ggrs::{GgrsRequest, SessionBuilder};
use std::collections::BTreeSet;
use std::path::Path;

const FIVE_NEW_TIER4_BATCH2_VARIANTS: [(&str, RosterSelectRole); 5] = [
    ("kakashi", RosterSelectRole::RootGrid),
    ("kakashi_kamui", RosterSelectRole::SubmenuOnly),
    ("karin", RosterSelectRole::RootGrid),
    ("uryuu_ginreigojiaku", RosterSelectRole::SubmenuOnly),
    ("yoruichi", RosterSelectRole::RootGrid),
];

#[test]
fn five_tier4_batch2_bundles_events_and_55_variant_smoke_determinism() {
    let chars_dir = Path::new("generated/characters");
    for (cid, _) in FIVE_NEW_TIER4_BATCH2_VARIANTS {
        if !chars_dir.join(cid).join("character.json").is_file() {
            return;
        }
    }

    let chars = CharacterRegistry::load_default(chars_dir).expect("load all 55 chars");
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).expect("assists");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("stages");
    assert!(chars.variants.len() >= 55);

    let mut session = MenuSelectionSession::default();
    session.build_character_slots(&chars.summaries);
    assert!(session.char_slots.len() >= 58); // 55 fighters + 3 Random selectors

    for (cid, expected_role) in FIVE_NEW_TIER4_BATCH2_VARIANTS {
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

    // Smoke-run ALL 55 native variants deterministically (`240f` dual-run check)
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
fn select_xml_55_variant_hierarchy_and_random_filters_preserve_exclusions() {
    let chars_dir = Path::new("generated/characters");
    for (cid, _) in FIVE_NEW_TIER4_BATCH2_VARIANTS {
        if !chars_dir.join(cid).join("character.json").is_file() {
            return;
        }
    }
    let chars = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
    assert!(chars.summaries.len() >= 55);

    assert_eq!(
        classify_select_role("kakashi", &chars.summaries),
        RosterSelectRole::RootGrid
    );
    assert_eq!(
        classify_select_role("kakashi_kamui", &chars.summaries),
        RosterSelectRole::SubmenuOnly
    );
    assert_eq!(select_xml_submenu_parent("kakashi_kamui"), Some("kakashi"));
    assert_eq!(
        classify_select_role("uryuu_ginreigojiaku", &chars.summaries),
        RosterSelectRole::SubmenuOnly
    );
    assert_eq!(
        select_xml_submenu_parent("uryuu_ginreigojiaku"),
        Some("uryuu")
    );

    // Excluded internal / unlinked SWFs MUST remain absent
    for forbidden in ["minato", "form_susanoo"] {
        assert!(
            chars.index_of(forbidden).is_none(),
            "internal/unlinked `{forbidden}` must not enter selectable roster"
        );
    }

    let mut seen_random = BTreeSet::new();
    for seed in 1u64..=450 {
        let pick = resolve_random_character_id(&chars.summaries, None, seed).expect("random pick");
        let role = classify_select_role(&pick, &chars.summaries);
        assert!(
            role.is_root_playable(),
            "random picked non-eligible `{pick}` with role {role:?}"
        );
        seen_random.insert(pick);
    }
    assert!(!seen_random.contains("kakashi_kamui"));
    assert!(!seen_random.contains("uryuu_ginreigojiaku"));
    assert!(
        seen_random.contains("kakashi")
            || seen_random.contains("karin")
            || seen_random.contains("yoruichi")
    );
}

#[test]
fn batch2_completes_all_19_wankai_chains_and_rollback_across_kakashi_and_uryuu() {
    let chars_dir = Path::new("generated/characters");
    for req in ["kakashi", "kakashi_kamui", "uryuu", "uryuu_ginreigojiaku"] {
        if !chars_dir.join(req).join("character.json").is_file() {
            return;
        }
    }

    let mut reg_a = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
    reg_a.ensure_loaded_closure("kakashi").unwrap();
    reg_a.ensure_loaded_closure("uryuu").unwrap();

    let mut reg_b = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
    reg_b.ensure_loaded_closure("uryuu").unwrap();
    reg_b.ensure_loaded_closure("kakashi").unwrap();

    let cfg = MatchConfig {
        schema_version: MATCH_STATE_VERSION,
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: "kakashi".into(),
        p2_character_id: "uryuu".into(),
        p1_assist_id: Some("kon".into()),
        p2_assist_id: Some("uryuu".into()),
        stage_id: "desert".into(),
        round_rules: RoundRulesConfig::default(),
        seed: 0x6A52_1919,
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

    let i_kak = reg_a.index_of("kakashi").unwrap();
    let i_kamui = reg_a.index_of("kakashi_kamui").unwrap();
    let i_ury = reg_a.index_of("uryuu").unwrap();
    let i_gin = reg_a.index_of("uryuu_ginreigojiaku").unwrap();

    let mut linear = MatchSimState::new_match(i_kak, i_ury);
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

    let mut saw_kamui = false;
    let mut saw_gin = false;
    let mut prev0 = NetInput::default();
    let mut prev1 = NetInput::default();

    for t in 0..240usize {
        let mut b0 = 0u16;
        let mut b1 = 0u16;
        if t == 10 {
            b0 |= BTN_WANKAI;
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
        if linear.fighters[0].variant_index == i_kamui {
            saw_kamui = true;
        }
        if linear.fighters[1].variant_index == i_gin {
            saw_gin = true;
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
                }
            }
        }
    }
    assert!(
        saw_kamui,
        "kakashi doWanKai must transition into kakashi_kamui"
    );
    assert!(
        saw_gin,
        "uryuu doWanKai must transition into uryuu_ginreigojiaku"
    );
    assert_eq!(ggrs_snap.sim.state_hash(), linear.state_hash());
    let mut linear_snap = RollbackSnapshot::new(linear, RollbackRoundState::default());
    linear_snap.prev_buttons = [prev0.buttons, prev1.buttons];
    assert_eq!(
        compute_rollback_checksum(&ggrs_snap),
        compute_rollback_checksum(&linear_snap)
    );
}
