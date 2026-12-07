//! Phase 6A-4.3C & 4.3D: All 15 New Tier-3 Fighters (43 Total Variants) Parity, Runtime Probes & Smoke Matrix.

use bvn_native::animation::{EventCategory, TypedAnimationEvent};
use bvn_native::app_state::{CharGridSlot, MenuSelectionSession};
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::RosterSelectRole;
use bvn_native::netcode::input::NetInput;
use bvn_native::netcode::lan_session::{scripted_net_inputs, LanPlayerRole};
use bvn_native::simulation::{FighterInput, MatchSimState, StageSimConfig, FP_SCALE};
use bvn_native::stage::StageRegistry;
use bvn_native::ui::sanitize_ui_name;
use std::path::Path;

const FIFTEEN_NEW_VARIANTS: [(&str, RosterSelectRole, u16, usize); 15] = [
    ("gin", RosterSelectRole::RootGrid, 171, 40),
    ("kimimaro", RosterSelectRole::RootGrid, 692, 46),
    ("konan", RosterSelectRole::RootGrid, 474, 39),
    ("madara", RosterSelectRole::RootGrid, 252, 42),
    ("neji", RosterSelectRole::RootGrid, 552, 39),
    ("sakura", RosterSelectRole::RootGrid, 421, 44),
    ("lee_domen", RosterSelectRole::SubmenuOnly, 1154, 53),
    ("pain", RosterSelectRole::RootGrid, 198, 41),
    ("pain_old", RosterSelectRole::LegacyOldVariant, 630, 40),
    (
        "sasuke_susanoo_old",
        RosterSelectRole::LegacyOldVariant,
        250,
        44,
    ),
    ("byakuya", RosterSelectRole::RootGrid, 482, 40),
    ("ichigo_zero", RosterSelectRole::RootGrid, 197, 39),
    ("uryuu", RosterSelectRole::RootGrid, 294, 37),
    ("obito", RosterSelectRole::RootGrid, 301, 41),
    ("obito_trueColors", RosterSelectRole::DualListed, 12, 42),
];

#[test]
fn all_fifteen_new_variants_pass_bundle_events_and_43_variant_smoke_matrix() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("obito_trueColors/character.json").is_file() {
        return;
    }

    let chars = CharacterRegistry::load_default(chars_dir).expect("load all 43 chars");
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).expect("assists");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("stages");
    assert!(chars.variants.len() >= 43);

    let mut session = MenuSelectionSession::default();
    session.build_character_slots(&chars.summaries);
    assert!(session.char_slots.len() >= 46); // >= 43 fighters + 3 Random selectors

    let stage_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);
    let h_inputs = scripted_net_inputs(LanPlayerRole::Host, 240);
    let g_inputs = scripted_net_inputs(LanPlayerRole::Guest, 240);

    for (cid, expected_role, expected_spr, expected_clips) in FIFTEEN_NEW_VARIANTS {
        let v_idx = chars.index_of(cid).expect(cid);
        let loaded = chars.get(v_idx).unwrap();
        assert_eq!(loaded.character.sprite_id, expected_spr, "{cid} sprite_id");
        assert_eq!(
            loaded.animations.clips.len(),
            expected_clips,
            "{cid} clip count"
        );
        assert_eq!(loaded.character.gameplay_fingerprint_sha256.len(), 64);

        // Zero EventCategory::Unsupported across ALL timeline events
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

        // Verify UI label + roster role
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

    // Smoke-run every single one of all 43 native variants deterministically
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
            "240f deterministic smoke hash mismatch on variant {}",
            var.character.id
        );
    }
}

#[test]
fn real_obito_and_pain_hit_probes_execute_with_authentic_bundles() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("obito_trueColors/character.json").is_file() {
        return;
    }
    let mut chars = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
    let obito_idx = chars.ensure_loaded_closure("obito").unwrap();
    let obito_tc_idx = chars.ensure_loaded_closure("obito_trueColors").unwrap();
    let pain_idx = chars.ensure_loaded_closure("pain").unwrap();
    let dummy_idx = chars.ensure_loaded_closure("ichigo").unwrap();

    // 1. Real `obito`: `上必杀` uses `sbs0ckm` -> transitions cleanly to `上必杀2`
    let mut sim_o = MatchSimState::new_match(obito_idx, dummy_idx);
    sim_o.fighters[0].qi = 300;
    sim_o.fighters[0].facing_right = true;
    sim_o.fighters[0].x_fp = 300 * FP_SCALE;
    sim_o.fighters[1].x_fp = 345 * FP_SCALE;
    sim_o.step(
        [
            FighterInput {
                bisha_just_pressed: true,
                up: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_sbs2 = false;
    for _ in 0..80 {
        let lbl = chars.variants[obito_idx]
            .animations
            .clips
            .get(sim_o.fighters[0].anim.clip_index)
            .map(|c| c.label.as_str())
            .unwrap_or("");
        if lbl == "上必杀2" {
            saw_sbs2 = true;
            break;
        }
        sim_o.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
    }
    assert!(
        saw_sbs2,
        "real obito `上必杀` must transition via `sbs0ckm` -> `上必杀2`"
    );

    // 2. Real `obito_trueColors`: `必杀` uses `bs0ckm` -> transitions cleanly to `必杀2`
    let mut sim_tc = MatchSimState::new_match(obito_tc_idx, dummy_idx);
    sim_tc.fighters[0].qi = 300;
    sim_tc.fighters[0].facing_right = true;
    sim_tc.fighters[0].x_fp = 300 * FP_SCALE;
    sim_tc.fighters[1].x_fp = 345 * FP_SCALE;
    sim_tc.step(
        [
            FighterInput {
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_bs2 = false;
    for _ in 0..60 {
        let lbl = chars.variants[obito_tc_idx]
            .animations
            .clips
            .get(sim_tc.fighters[0].anim.clip_index)
            .map(|c| c.label.as_str())
            .unwrap_or("");
        if lbl == "必杀2" {
            saw_bs2 = true;
            break;
        }
        sim_tc.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
    }
    assert!(
        saw_bs2,
        "real obito_trueColors `必杀` must transition via `bs0ckm` -> `必杀2`"
    );

    // 3. Real `pain`: `招2` spawns `zh2` attacker which uses `zh20atm` probe -> jumps to `hit` (f=39)
    let mut sim_p = MatchSimState::new_match(pain_idx, dummy_idx);
    sim_p.fighters[0].facing_right = true;
    sim_p.fighters[0].x_fp = 260 * FP_SCALE;
    sim_p.fighters[1].x_fp = 360 * FP_SCALE;
    sim_p.step(
        [
            FighterInput {
                down: true,
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut zh2_jumped_early = false;
    for _ in 0..80 {
        sim_p.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if let Some(zh2) = sim_p.projectiles.iter().find(|p| p.projectile_id == "zh2") {
            if zh2.anim_frame == 39 {
                zh2_jumped_early = true;
                break;
            }
        }
    }
    assert!(
        zh2_jumped_early,
        "real pain `zh2` attacker must trigger `zh20atm -> hit (f39)` early on target contact"
    );
}
