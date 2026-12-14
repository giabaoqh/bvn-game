//! Phase 6A-5.3C/D: Tier-4 Batch 3 Fighters (9 New Variants / 64 Total Native Variants),
//! `sasuke_susanoo` Internal Stance Gameplay, `19/19` `doWanKai` Transformation Graph,
//! `2/2` Internal Stance Edges & Deterministic Smoke Coverage across All 64 Native Variants.

use bvn_native::animation::{EventCategory, TypedAnimationEvent};
use bvn_native::app_state::{CharGridSlot, MenuSelectionSession};
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{
    classify_select_role, resolve_random_character_id, select_xml_submenu_parent, GameModeKind,
    MatchConfig, RosterSelectRole, RoundRulesConfig,
};
use bvn_native::netcode::input::NetInput;
use bvn_native::netcode::lan_session::{scripted_net_inputs, LanPlayerRole};
use bvn_native::simulation::{
    FighterInput, MatchSimState, StageSimConfig, FP_SCALE, MATCH_STATE_VERSION,
};
use bvn_native::stage::StageRegistry;
use bvn_native::ui::sanitize_ui_name;
use std::path::Path;

const NINE_TIER4_BATCH3_VARIANTS: [(&str, RosterSelectRole); 9] = [
    ("soifon", RosterSelectRole::RootGrid),
    ("starrk", RosterSelectRole::RootGrid),
    ("temari", RosterSelectRole::RootGrid),
    ("jiraiya", RosterSelectRole::RootGrid),
    ("mayuri", RosterSelectRole::RootGrid),
    ("juggo", RosterSelectRole::RootGrid),
    ("itachi", RosterSelectRole::RootGrid),
    ("gaara_old", RosterSelectRole::LegacyOldVariant),
    ("sasuke_susanoo", RosterSelectRole::RootGrid),
];

#[test]
fn nine_tier4_batch3_bundles_events_and_64_variant_smoke_determinism() {
    let chars_dir = Path::new("generated/characters");
    for (cid, _) in NINE_TIER4_BATCH3_VARIANTS {
        if !chars_dir.join(cid).join("character.json").is_file() {
            return;
        }
    }

    let chars = CharacterRegistry::load_default(chars_dir).expect("load all 64 chars");
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).expect("assists");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("stages");
    assert!(chars.variants.len() >= 64);

    let mut session = MenuSelectionSession::default();
    session.build_character_slots(&chars.summaries);
    assert!(session.char_slots.len() >= 67); // 64 fighters + 3 Random selectors

    for (cid, expected_role) in NINE_TIER4_BATCH3_VARIANTS {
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
        for stance in &loaded.internal_stances {
            for clip in &stance.clips {
                for ev in &clip.events {
                    let typed = TypedAnimationEvent::from_raw(ev);
                    assert_ne!(
                        typed.category(),
                        EventCategory::Unsupported,
                        "unsupported stance event on {cid}::stance{}::{}: {:?}",
                        stance.root_frame,
                        clip.label,
                        ev
                    );
                }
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

    // Smoke-run ALL 64 native variants deterministically (`240f` dual-run check)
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
fn sasuke_susanoo_live_bundle_activates_internal_stance_and_keeps_exclusions() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("sasuke_susanoo/character.json").is_file() {
        return;
    }

    let chars = CharacterRegistry::load_default(chars_dir).expect("load chars");
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);

    // Excluded internal / unlinked SWFs MUST remain absent
    for forbidden in ["minato", "sasuke_susanoo::form_susanoo", "form_susanoo"] {
        assert!(
            chars.index_of(forbidden).is_none(),
            "internal/blocked `{forbidden}` must not enter native roster"
        );
    }
    assert_eq!(select_xml_submenu_parent("sasuke_susanoo"), None);
    assert_eq!(
        select_xml_submenu_parent("sasuke_susanoo_old"),
        Some("sasuke_susanoo")
    );
    assert_eq!(
        classify_select_role("gaara_old", &chars.summaries),
        RosterSelectRole::LegacyOldVariant
    );
    for seed in 0..64u64 {
        let picked = resolve_random_character_id(&chars.summaries, None, seed).unwrap();
        assert_ne!(picked, "minato");
        assert_ne!(picked, "sasuke_susanoo::form_susanoo");
    }

    // Drive real `sasuke_susanoo` via `砍技1须佐` / `上必杀` into Susanoo stance (`active_stance_frame == 3`)
    let s_idx = chars.index_of("sasuke_susanoo").unwrap();
    let opp_idx = chars.index_of("ichigo").unwrap();
    let mut sim = MatchSimState::new_match_configured(
        s_idx,
        opp_idx,
        st_cfg,
        None,
        None,
        &chars.variants,
        &assists.assists,
    );
    sim.fighters[0].qi = 300;
    sim.fighters[0].energy_fp = 100 * FP_SCALE;
    sim.fighters[0].x_fp = -40 * FP_SCALE;
    sim.fighters[1].x_fp = 40 * FP_SCALE;

    // Trigger `上必杀` (`up + bisha`), which plays Susanoo dragon/arrow and enters frame 3 at 1038
    sim.step_with_assists(
        [
            FighterInput {
                up: true,
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
        &assists.assists,
    );
    let mut entered_susanoo = false;
    for _ in 0..160 {
        sim.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
            &assists.assists,
        );
        if sim.fighters[0].active_stance_frame == 3 {
            entered_susanoo = true;
            break;
        }
    }
    assert!(
        entered_susanoo,
        "sasuke_susanoo 上必杀 must transition cleanly into internal stance 3"
    );
    assert!(sim.fighters[0].is_steel_body);

    // MatchConfig roundtrip validates against expanded 64-fighter catalog
    let cfg = MatchConfig {
        schema_version: MATCH_STATE_VERSION,
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: "sasuke_susanoo".into(),
        p2_character_id: "starrk".into(),
        p1_assist_id: Some("kon".into()),
        p2_assist_id: Some("uryuu".into()),
        stage_id: stages.stages[0].stage.id.clone(),
        round_rules: RoundRulesConfig::default(),
        seed: 0x6A53_0001,
        asset_fingerprint: 0,
    };
    cfg.validate_against_catalog(&chars.summaries, &stages, &assists)
        .expect("MatchConfig validates against 64-variant catalog");
}
