//! Phase 6A-4.3D: 43-Variant Original Roster Selection (`select.xml`), Random Filters & MatchConfig Validation.

use bvn_native::app_state::{CharGridSlot, MenuSelectionSession};
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{
    classify_select_role, resolve_random_character_id, select_xml_submenu_parent, GameModeKind,
    MatchConfig, RosterSelectRole, RoundRulesConfig,
};
use bvn_native::simulation::MATCH_STATE_VERSION;
use bvn_native::stage::StageRegistry;
use std::collections::BTreeSet;
use std::path::Path;

#[test]
fn full_43_variant_select_hierarchy_random_filters_and_match_config() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("obito_trueColors/character.json").is_file() {
        return;
    }

    let chars = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    assert!(chars.summaries.len() >= 43);

    // Check specific role mappings from select.xml
    assert_eq!(
        classify_select_role("obito", &chars.summaries),
        RosterSelectRole::RootGrid
    );
    assert_eq!(
        classify_select_role("obito_trueColors", &chars.summaries),
        RosterSelectRole::DualListed
    );
    assert_eq!(select_xml_submenu_parent("obito_trueColors"), Some("obito"));
    assert_eq!(
        classify_select_role("sasuke_susanoo_old", &chars.summaries),
        RosterSelectRole::LegacyOldVariant
    );
    assert_eq!(
        select_xml_submenu_parent("sasuke_susanoo_old"),
        Some("sasuke_susanoo")
    );
    assert_eq!(
        classify_select_role("lee_domen", &chars.summaries),
        RosterSelectRole::SubmenuOnly
    );
    assert_eq!(select_xml_submenu_parent("lee_domen"), Some("lee"));
    assert_eq!(
        classify_select_role("pain_old", &chars.summaries),
        RosterSelectRole::LegacyOldVariant
    );
    assert_eq!(select_xml_submenu_parent("pain_old"), Some("pain"));

    let mut session = MenuSelectionSession::default();
    session.build_character_slots(&chars.summaries);
    assert!(session.char_slots.len() >= 46);

    // Verify all Random slots stay deterministic and never pick SubmenuOnly or LegacyOldVariant
    let mut root_ids = BTreeSet::new();
    for slot in &session.char_slots {
        if let CharGridSlot::Character {
            id,
            is_base_roster,
            select_role,
            ..
        } = slot
        {
            if *is_base_roster {
                assert!(matches!(
                    select_role,
                    RosterSelectRole::RootGrid | RosterSelectRole::DualListed
                ));
                root_ids.insert(id.clone());
            }
        }
    }
    assert!(root_ids.contains("obito_trueColors"));
    assert!(root_ids.contains("ichigo_zero"));
    assert!(!root_ids.contains("lee_domen"));
    assert!(!root_ids.contains("sasuke_susanoo_old"));
    assert!(!root_ids.contains("pain_old"));

    for seed in 0..64u64 {
        let r_all = resolve_random_character_id(&chars.summaries, None, seed).unwrap();
        assert!(
            root_ids.contains(&r_all),
            "Random(All) must stay on root grid, got {r_all}"
        );
        let r_b = resolve_random_character_id(&chars.summaries, Some(0), seed).unwrap();
        assert!(
            root_ids.contains(&r_b),
            "Random(Bleach) picked non-root {r_b}"
        );
        let r_n = resolve_random_character_id(&chars.summaries, Some(1), seed).unwrap();
        assert!(
            root_ids.contains(&r_n),
            "Random(Naruto) picked non-root {r_n}"
        );
    }

    // MatchConfig validation succeeds across newly converted standalone/legacy forms even when Tier-4 parents aren't loaded
    for (p1, p2) in [
        ("obito", "pain"),
        ("sasuke_susanoo_old", "lee_domen"),
        ("byakuya", "uryuu"),
        ("ichigo_zero", "obito_trueColors"),
    ] {
        let cfg = MatchConfig {
            schema_version: MATCH_STATE_VERSION,
            mode: GameModeKind::LocalMultiplayer,
            p1_character_id: p1.into(),
            p2_character_id: p2.into(),
            p1_assist_id: Some(assists.assists[0].assist.id.clone()),
            p2_assist_id: Some(assists.assists[1 % assists.assists.len()].assist.id.clone()),
            stage_id: stages.stages[0].stage.id.clone(),
            round_rules: RoundRulesConfig::default(),
            seed: 0x6A43_9999,
            asset_fingerprint: 0,
        };
        assert!(cfg
            .validate_against_catalog(&chars.summaries, &stages, &assists)
            .is_ok());
    }
}
