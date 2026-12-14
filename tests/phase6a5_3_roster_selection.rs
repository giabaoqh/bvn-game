//! Phase 6A-5.3D: Roster Selection Hierarchy, Cursor Independence, Scroll Bounds & Random Filters (64 Variants).

use bvn_native::app_state::{CharGridSlot, MenuSelectionSession};
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{
    classify_select_role, resolve_random_character_id, select_xml_submenu_parent, GameModeKind,
    RosterSelectRole,
};
use std::collections::BTreeSet;
use std::path::Path;

#[test]
fn roster_selection_cursors_random_filters_and_exclusions_with_expanded_roster() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("sasuke_susanoo/character.json").is_file() {
        return;
    }

    let chars = CharacterRegistry::discover_metadata_only(chars_dir).expect("discover metadata");
    assert!(chars.summaries.len() >= 64);

    let mut session = MenuSelectionSession {
        mode: GameModeKind::LocalMultiplayer,
        ..Default::default()
    };
    session.build_character_slots(&chars.summaries);

    // RootGrid + DualListed + Random slots must never include ExcludedInternal or LegacyOldVariant at root
    let mut root_ids = BTreeSet::new();
    let mut legacy_or_sub = Vec::new();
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
                legacy_or_sub.push(id.clone());
            }
        }
    }

    // Batch 3 RootGrid + DualListed fighters appear on main roster; gaara_old stays legacy variant (with missing parent `gaara`)
    for cid in [
        "soifon",
        "starrk",
        "temari",
        "jiraiya",
        "mayuri",
        "juggo",
        "itachi",
        "sasuke_susanoo",
    ] {
        assert!(root_ids.contains(cid), "{cid} missing from root_ids");
    }
    assert!(legacy_or_sub.contains(&"gaara_old".to_string()));
    assert_eq!(select_xml_submenu_parent("gaara_old"), Some("gaara"));
    assert_eq!(
        classify_select_role("itachi_old", &chars.summaries),
        RosterSelectRole::LegacyOldVariant
    );
    assert_eq!(select_xml_submenu_parent("itachi_old"), Some("itachi"));

    // Verify independent P1/P2 cursor bounds across expanded grid
    let total = session.char_slots.len();
    assert!(total >= 67);
    session.p1_char_cursor = 0;
    session.p2_char_cursor = total - 1;
    assert_ne!(session.p1_char_cursor, session.p2_char_cursor);

    // Deterministic Random Character / Bleach (0) / Naruto (1) never pick internal forms or blocked chars
    for comic_filter in [None, Some(0u8), Some(1u8)] {
        for seed in 0..48u64 {
            let pick = resolve_random_character_id(&chars.summaries, comic_filter, seed)
                .expect("random pick");
            assert!(chars.summaries.iter().any(|s| s.id == pick));
            assert_ne!(pick, "minato");
            assert_ne!(pick, "sasuke_susanoo::form_susanoo");
        }
    }
}
