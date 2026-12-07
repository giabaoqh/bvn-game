//! Phase 6A-1 Full Roster Audit, Parity Baseline, and Catalog-Scale Compatibility Tests.

use bvn_native::animation::{EventCategory, TypedAnimationEvent};
use bvn_native::app_state::MenuSelectionSession;
use bvn_native::assets::{RawAnimationEvent, TransformationDef};
use bvn_native::character::{
    validate_transformation_graph, CharacterMetadataSummary, CharacterRegistry,
};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

#[test]
fn generated_catalog_json_files_match_phase6a1_contract() {
    let catalog_dir = Path::new("generated/catalog");
    if !catalog_dir.join("character_catalog.json").is_file() {
        return;
    }

    let cat: Value = serde_json::from_str(
        &std::fs::read_to_string(catalog_dir.join("character_catalog.json"))
            .expect("read character_catalog.json"),
    )
    .expect("parse character_catalog.json");
    let graph: Value = serde_json::from_str(
        &std::fs::read_to_string(catalog_dir.join("transformation_graph.json"))
            .expect("read transformation_graph.json"),
    )
    .expect("parse transformation_graph.json");
    let mech: Value = serde_json::from_str(
        &std::fs::read_to_string(catalog_dir.join("mechanics_matrix.json"))
            .expect("read mechanics_matrix.json"),
    )
    .expect("parse mechanics_matrix.json");
    let anim: Value = serde_json::from_str(
        &std::fs::read_to_string(catalog_dir.join("animation_coverage.json"))
            .expect("read animation_coverage.json"),
    )
    .expect("parse animation_coverage.json");

    assert_eq!(cat["summary"]["playable_fighter_entries"], 65);
    assert_eq!(cat["summary"]["mosou_enemy_npc_entries"], 11);
    assert_eq!(cat["summary"]["playable_assist_entries"], 37);
    assert_eq!(cat["validation_checks"]["passed"], true);

    let playable = cat["playable_fighters"]
        .as_array()
        .expect("playable_fighters array");
    assert_eq!(playable.len(), 65);
    let mut seen_ids = BTreeSet::new();
    for entry in playable {
        let id = entry["id"].as_str().expect("fighter id");
        assert!(seen_ids.insert(id.to_string()), "duplicate id {id}");
    }

    assert_eq!(graph["summary"]["wankai_dag_is_acyclic"], true);
    assert_eq!(graph["summary"]["wankai_dag_edges"], 19);
    assert_eq!(mech["summary"]["audited_forms_total"], 67);
    assert_eq!(anim["summary"]["audited_forms"], 67);
}

#[test]
fn registry_and_menu_selection_handle_65_character_roster_cleanly() {
    let mut summaries = Vec::with_capacity(65);
    for i in 0..65usize {
        let tid = if i % 5 == 0 && i + 1 < 65 {
            Some(format!("char_{:02}", i + 1))
        } else {
            None
        };
        let transformations = tid
            .map(|target| {
                vec![TransformationDef {
                    clip_label: "万解".into(),
                    frame: 1000,
                    param: 0,
                    target_root_frame: 3,
                    target_start_frame: 2,
                    target_character_id: Some(target),
                }]
            })
            .unwrap_or_default();
        summaries.push(CharacterMetadataSummary {
            id: format!("char_{i:02}"),
            name: format!("Fighter {i}"),
            comic_type: (i % 3) as u8,
            portrait_path: None,
            transformations,
            gameplay_fingerprint_sha256: format!("{i:064x}"),
            root_dir: format!("generated/characters/char_{i:02}").into(),
        });
    }

    validate_transformation_graph(&summaries, true)
        .expect("65-entry synthetic DAG validates cleanly");

    let reg_a = CharacterRegistry::from_summaries(summaries.clone());
    let reg_b = CharacterRegistry::from_summaries(summaries.clone());
    assert_eq!(reg_a.catalog_fingerprint(), reg_b.catalog_fingerprint());

    let mut session = MenuSelectionSession::default();
    session.build_character_slots(&summaries);
    // 65 character summaries + Random (All/Bleach/Naruto)
    assert!(session.char_slots.len() >= 68);
    assert!(session.resolve_char_slot(0, &summaries).is_some());
    assert!(session
        .resolve_char_slot(session.char_slots.len() - 1, &summaries)
        .is_some());
}

#[test]
fn parity_baseline_confirms_documented_gaps_on_existing_five_variants() {
    // 1) Verify still-unported APIs remain Unsupported (no silent stubs).
    for (ctrl, method) in [
        ("fighter_ctrler", "getAttacker"),
        ("fighter_ctrler", "speedUp"),
        ("fighter_ctrler", "setCrossMap"),
    ] {
        let ev = TypedAnimationEvent::from_raw(&RawAnimationEvent {
            frame: 1,
            method: method.into(),
            controller: ctrl.into(),
            args: vec![],
            condition: None,
        });
        assert_eq!(ev.category(), EventCategory::Unsupported, "{method}");
        assert!(ev.is_unsupported(), "{method}");
    }

    // 2) Verify Phase 6A-2, 6A-4.1 & 6A-5.1 implemented combat events classify as Simulation.
    for (ctrl, method) in [
        ("mc_ctrler", "setSkill1"),
        ("mc_ctrler", "setSkill2"),
        ("mc_ctrler", "justHitToPlay"),
        ("mc_ctrler", "setBishaAIR"),
        ("mc_ctrler", "setHurtAction"),
        ("fighter_ctrler", "moveOnce"),
        ("fighter_ctrler", "justHit"),
        ("fighter_ctrler", "getTargetState"),
        ("fighter_ctrler", "targetInRange"),
        ("fighter_ctrler", "addHpPercent"),
        ("fighter_ctrler", "loseHp"),
        ("fighter_ctrler", "loseEnergy"),
        ("fighter_ctrler", "setTargetApplyG"),
        ("effect_ctrler", "slowDown"),
    ] {
        let ev = TypedAnimationEvent::from_raw(&RawAnimationEvent {
            frame: 1,
            method: method.into(),
            controller: ctrl.into(),
            args: vec![],
            condition: None,
        });
        assert_eq!(ev.category(), EventCategory::Simulation, "{method}");
        assert!(!ev.is_unsupported(), "{method}");
    }

    // 3) Discovered native characters contain core 5 variants and still surface missing WanKai targets.
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.is_dir() {
        return;
    }
    let reg = CharacterRegistry::discover_metadata_only(chars_dir)
        .expect("discover native character bundles");
    assert!(reg.summaries.len() >= 5);
    for core_id in [
        "ichigo",
        "ichigo_bankai",
        "ichigo_vizored",
        "naruto",
        "naruto_oneTail",
    ] {
        assert!(
            reg.summaries.iter().any(|s| s.id == core_id),
            "missing core variant {core_id}"
        );
    }
    reg.validate_transformation_targets_strict()
        .expect("Phase 6A-5.2+ completes all 19 doWanKai targets without missing-target warnings");
}
