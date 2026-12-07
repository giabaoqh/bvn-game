//! Phase 6A-4.2E: 12-Variant Character Batch Integrity, UI Roster Roles & Scripted Execution Tests.

use bvn_native::animation::{EventCategory, TypedAnimationEvent};
use bvn_native::app_state::{CharGridSlot, MenuSelectionSession};
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::RosterSelectRole;
use bvn_native::netcode::input::NetInput;
use bvn_native::netcode::lan_session::{scripted_net_inputs, LanPlayerRole};
use bvn_native::simulation::{MatchSimState, StageSimConfig};
use bvn_native::stage::StageRegistry;
use bvn_native::ui::sanitize_ui_name;
use std::path::Path;

const BATCH_TWELVE: [(&str, RosterSelectRole, u16, usize); 12] = [
    ("rukia", RosterSelectRole::RootGrid, 686, 37),
    ("rukia_shikai", RosterSelectRole::DualListed, 917, 40),
    ("toushirou", RosterSelectRole::RootGrid, 522, 38),
    ("toushirou_bankai", RosterSelectRole::DualListed, 670, 42),
    ("ogihci", RosterSelectRole::DualListed, 680, 43),
    ("ogihci_bankai", RosterSelectRole::SubmenuOnly, 557, 43),
    ("ulquiorra", RosterSelectRole::RootGrid, 303, 39),
    (
        "ulquiorra_resurreccion",
        RosterSelectRole::SubmenuOnly,
        367,
        40,
    ),
    ("kenshin", RosterSelectRole::RootGrid, 845, 41),
    ("kenshin_slash", RosterSelectRole::SubmenuOnly, 1191, 49),
    ("sasuke", RosterSelectRole::RootGrid, 2, 53),
    ("sasuke_mantra", RosterSelectRole::DualListed, 823, 36),
];

#[test]
fn all_twelve_new_variants_pass_bundle_events_and_ui_selection_checks() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("sasuke_mantra/character.json").is_file() {
        return;
    }

    let chars = CharacterRegistry::load_default(chars_dir).expect("load all chars");
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).expect("assists");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("stages");
    assert!(chars.variants.len() >= 28);

    // 1. UI CharacterSelection session exposes all 28+ fighters + 3 deterministic Random slots cleanly
    let mut session = MenuSelectionSession::default();
    session.build_character_slots(&chars.summaries);
    assert!(session.char_slots.len() >= 31);

    let stage_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);
    let h_inputs = scripted_net_inputs(LanPlayerRole::Host, 240);
    let g_inputs = scripted_net_inputs(LanPlayerRole::Guest, 240);

    for (cid, expected_role, expected_spr, expected_clips) in BATCH_TWELVE {
        let v_idx = chars.index_of(cid).expect(cid);
        let loaded = chars.get(v_idx).unwrap();
        assert_eq!(loaded.character.sprite_id, expected_spr, "{cid} sprite_id");
        assert_eq!(
            loaded.animations.clips.len(),
            expected_clips,
            "{cid} clip count"
        );
        assert_eq!(loaded.character.gameplay_fingerprint_sha256.len(), 64);

        // Zero EventCategory::Unsupported across ALL events of every new variant
        for clip in &loaded.animations.clips {
            for ev in &clip.events {
                let typed = TypedAnimationEvent::from_raw(ev);
                assert_ne!(
                    typed.category(),
                    EventCategory::Unsupported,
                    "unexpected unsupported event on {cid}::{}: {:?}",
                    clip.label,
                    ev
                );
            }
        }

        // Role & ASCII UI label verification in MenuSelectionSession
        let slot = session
            .char_slots
            .iter()
            .find(|s| matches!(s, CharGridSlot::Character { id, .. } if id == cid));
        let Some(CharGridSlot::Character {
            name, select_role, ..
        }) = slot
        else {
            panic!("missing {cid} in MenuSelectionSession slots");
        };
        assert_eq!(*select_role, expected_role, "{cid} select_role mismatch");
        let label = sanitize_ui_name(cid, name);
        assert!(
            label.is_ascii() && !label.is_empty(),
            "{cid} non-ASCII label: {label}"
        );

        // 240-tick scripted gameplay step check
        let opp_idx = chars.index_of("chad").unwrap();
        let mut sim = MatchSimState::new_match_configured(
            v_idx,
            opp_idx,
            stage_cfg.clone(),
            Some(0),
            Some(1),
            &chars.variants,
            &assists.assists,
        );
        sim.fighters[0].qi = 300;
        let mut prev_h = NetInput::default();
        let mut prev_g = NetInput::default();
        for t in 0..240usize {
            sim.step_with_assists(
                [
                    h_inputs[t].to_fighter_input(prev_h),
                    g_inputs[t].to_fighter_input(prev_g),
                ],
                &chars.variants,
                &assists.assists,
            );
            prev_h = h_inputs[t];
            prev_g = g_inputs[t];
        }
        assert_ne!(sim.state_hash(), 0, "{cid} produced zero state_hash");
    }
}
