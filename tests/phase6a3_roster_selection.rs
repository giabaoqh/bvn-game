//! Phase 6A-3G Original Roster Selection (`select.xml`) & MatchConfig Integration Tests.

use bvn_native::app_state::{CharGridSlot, MenuSelectionSession};
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{
    classify_select_role, resolve_random_character_id, select_xml_submenu_parent, GameModeKind,
    MatchConfig, RosterSelectRole, RoundRulesConfig,
};
use bvn_native::simulation::MATCH_STATE_VERSION;
use bvn_native::stage::StageRegistry;
use bvn_native::ui::sanitize_ui_name;
use std::collections::BTreeSet;
use std::path::Path;

fn load_summaries() -> Option<CharacterRegistry> {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("orochimaru/character.json").is_file() {
        return None;
    }
    Some(CharacterRegistry::discover_metadata_only(chars_dir).expect("discover characters"))
}

#[test]
fn select_xml_hierarchy_separates_root_dual_submenu_and_legacy_variants() {
    let Some(chars) = load_summaries() else {
        return;
    };

    // 1. All 11 native variants exist and classify cleanly per `imported/assets/config/select.xml`
    for cid in [
        "chad",
        "deidara_old",
        "ichigo",
        "ichigo_bankai",
        "ichigo_vizored",
        "ikkaku",
        "killerbee",
        "naruto",
        "naruto_fourTail",
        "naruto_oneTail",
        "orochimaru",
    ] {
        assert!(
            chars.summaries.iter().any(|s| s.id == cid),
            "missing native variant {cid}"
        );
    }

    assert_eq!(
        classify_select_role("ichigo", &chars.summaries),
        RosterSelectRole::RootGrid
    );
    assert_eq!(
        classify_select_role("naruto", &chars.summaries),
        RosterSelectRole::RootGrid
    );
    assert_eq!(
        classify_select_role("ikkaku", &chars.summaries),
        RosterSelectRole::RootGrid
    );
    assert_eq!(
        classify_select_role("chad", &chars.summaries),
        RosterSelectRole::RootGrid
    );
    assert_eq!(
        classify_select_role("killerbee", &chars.summaries),
        RosterSelectRole::RootGrid
    );
    assert_eq!(
        classify_select_role("orochimaru", &chars.summaries),
        RosterSelectRole::RootGrid
    );

    // Dual-listed entries (`select.xml` root row + `moreFighter` submenu) stay root-playable
    assert_eq!(
        classify_select_role("ichigo_bankai", &chars.summaries),
        RosterSelectRole::DualListed
    );
    assert_eq!(
        classify_select_role("naruto_oneTail", &chars.summaries),
        RosterSelectRole::DualListed
    );

    // Submenu-only & legacy `_old` entries do NOT sit on root grid (even though `deidara_old` has 0 transforms)
    assert_eq!(
        classify_select_role("ichigo_vizored", &chars.summaries),
        RosterSelectRole::SubmenuOnly
    );
    assert_eq!(
        classify_select_role("naruto_fourTail", &chars.summaries),
        RosterSelectRole::SubmenuOnly
    );
    assert_eq!(
        classify_select_role("deidara_old", &chars.summaries),
        RosterSelectRole::LegacyOldVariant
    );
    assert_eq!(select_xml_submenu_parent("deidara_old"), Some("deidara"));
    assert_eq!(select_xml_submenu_parent("naruto_fourTail"), Some("naruto"));
    assert_eq!(select_xml_submenu_parent("ichigo_vizored"), Some("ichigo"));
    assert_eq!(
        classify_select_role("minato", &chars.summaries),
        RosterSelectRole::ExcludedInternal
    );
    assert_eq!(
        classify_select_role("sasuke_susanoo::form_susanoo", &chars.summaries),
        RosterSelectRole::ExcludedInternal
    );

    // 2. `MenuSelectionSession::build_character_slots` exposes accurate roles + UI labels
    let mut session = MenuSelectionSession::default();
    session.build_character_slots(&chars.summaries);

    let mut roles_by_id = std::collections::BTreeMap::new();
    for slot in &session.char_slots {
        if let CharGridSlot::Character {
            id,
            name,
            is_base_roster,
            select_role,
            submenu_parent,
            selectable,
            ..
        } = slot
        {
            assert!(*selectable);
            let display = sanitize_ui_name(id, name);
            assert!(
                display.is_ascii() && !display.trim().is_empty(),
                "display name for {id} must be readable ASCII, got {display}"
            );
            roles_by_id.insert(
                id.clone(),
                (*is_base_roster, *select_role, submenu_parent.clone()),
            );
        }
    }
    assert!(roles_by_id.len() >= 11);
    assert_eq!(
        roles_by_id["chad"],
        (true, RosterSelectRole::RootGrid, None)
    );
    assert_eq!(
        roles_by_id["ichigo_bankai"],
        (true, RosterSelectRole::DualListed, Some("ichigo".into()))
    );
    assert_eq!(
        roles_by_id["naruto_oneTail"],
        (true, RosterSelectRole::DualListed, Some("naruto".into()))
    );
    assert_eq!(
        roles_by_id["ichigo_vizored"],
        (false, RosterSelectRole::SubmenuOnly, Some("ichigo".into()))
    );
    assert_eq!(
        roles_by_id["naruto_fourTail"],
        (false, RosterSelectRole::SubmenuOnly, Some("naruto".into()))
    );
    assert_eq!(
        roles_by_id["deidara_old"],
        (
            false,
            RosterSelectRole::LegacyOldVariant,
            Some("deidara".into())
        )
    );

    // 3. `resolve_random_character_id` picks strictly from `RootGrid | DualListed` (never submenu/legacy/internal)
    let forbidden_random: BTreeSet<&str> = [
        "ichigo_vizored",
        "naruto_fourTail",
        "deidara_old",
        "minato",
        "sasuke_susanoo::form_susanoo",
    ]
    .into_iter()
    .collect();
    for comic in [None, Some(0), Some(1)] {
        let mut seen = BTreeSet::new();
        for seed in 0..64u64 {
            let picked = resolve_random_character_id(&chars.summaries, comic, seed)
                .expect("random character pick");
            assert!(
                !forbidden_random.contains(picked.as_str()),
                "random picked non-root variant {picked} for filter {comic:?}"
            );
            seen.insert(picked);
        }
        assert!(
            seen.len() >= 4,
            "random filter {comic:?} should cover all root-playable variants, got {seen:?}"
        );
    }
}

#[test]
fn all_tier2_characters_validate_in_match_config_across_game_modes() {
    let Some(chars) = load_summaries() else {
        return;
    };
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("stages");
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).expect("assists");

    let pairs = [
        ("naruto_fourTail", "ichigo_bankai", "shuangji"),
        ("chad", "ikkaku", "desert"),
        ("deidara_old", "naruto", "shuangji"),
        ("killerbee", "chad", "desert"),
        ("orochimaru", "naruto_fourTail", "shuangji"),
    ];
    for (p1, p2, st) in pairs {
        for mode in [GameModeKind::LocalMultiplayer, GameModeKind::Training] {
            let cfg = MatchConfig {
                schema_version: MATCH_STATE_VERSION,
                mode,
                p1_character_id: p1.into(),
                p2_character_id: p2.into(),
                p1_assist_id: Some("kon".into()),
                p2_assist_id: Some("uryuu".into()),
                stage_id: st.into(),
                round_rules: RoundRulesConfig::default(),
                seed: 0x6A30_0001,
                asset_fingerprint: 0,
            };
            let validated = cfg
                .validate_against_catalog(&chars.summaries, &stages, &assists)
                .unwrap_or_else(|e| panic!("failed {p1} vs {p2} mode={mode:?}: {e}"));
            assert_ne!(validated.expected_fingerprint, 0);
        }
    }
}
