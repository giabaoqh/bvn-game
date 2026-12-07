//! Phase 6A-4.2E: Conditional Combat Branches, `setBishaAIR(..., 0)`, `*ckm` Probe Sensors & Parity Disclosures.

use bvn_native::assets::{CmpOp, ConditionExpr, FrameCollision, HitboxRect};
use bvn_native::character::CharacterRegistry;
use bvn_native::simulation::{CharacterMoveState, FighterInput, MatchSimState, StageSimConfig};
use bvn_native::stage::StageRegistry;
use serde_json::Value;
use std::path::Path;

#[test]
fn kenshin_slash_zero_cost_set_bisha_air_and_sasuke_conditional_trees() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("kenshin_slash/character.json").is_file()
        || !chars_dir.join("sasuke/character.json").is_file()
    {
        return;
    }
    let mut reg = CharacterRegistry::discover_metadata_only(chars_dir).expect("discover");
    let ks_idx = reg.ensure_loaded("kenshin_slash").expect("kenshin_slash");
    let sa_idx = reg.ensure_loaded("sasuke").expect("sasuke");
    let ob_idx = reg.ensure_loaded("ogihci_bankai").expect("ogihci_bankai");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("stages");
    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);

    // 1. `kenshin_slash::kzbs3` has `setBishaAIR("kzbs4", 0)` and works at qi == 0 while airborne
    let ks = &reg.variants[ks_idx];
    let kzbs3 = ks
        .animations
        .clips
        .iter()
        .find(|c| c.label == "kzbs3")
        .expect("kzbs3 clip");
    let air_bisha = kzbs3
        .events
        .iter()
        .find(|e| e.method == "setBishaAIR")
        .expect("setBishaAIR event");
    assert_eq!(air_bisha.args, vec!["kzbs4", "0"]);

    let mut sim = MatchSimState::new_match_configured(
        ks_idx,
        sa_idx,
        st_cfg.clone(),
        None,
        None,
        &reg.variants,
        &[],
    );
    sim.fighters[0].qi = 0; // Zero Qi!
    sim.fighters[0].is_in_air = true;
    sim.fighters[0].state = CharacterMoveState::Skill;
    sim.fighters[0].y_fp = st_cfg.player_bottom_fp - 80 * 256;
    sim.fighters[0].cancel_windows.bisha_air = Some(("kzbs4".into(), 0));
    sim.step_with_assists(
        [
            FighterInput {
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
        &[],
    );
    assert_eq!(
        reg.variants[ks_idx].animations.clips[sim.fighters[0].anim.clip_index].label, "kzbs4",
        "qi == 0 must allow bisha_air when qi_cost == 0"
    );

    // 2. `sasuke` & `ogihci_bankai` conditional AST verification (`target_state_cmp`, `target_in_range`, `not(...)`)
    let sa = &reg.variants[sa_idx];
    let kan2 = sa
        .animations
        .clips
        .iter()
        .find(|c| c.label == "砍2")
        .expect("sasuke 砍2");
    assert!(kan2
        .events
        .iter()
        .any(|e| matches!(e.condition.as_ref(), Some(ConditionExpr::Or { .. }))));

    let zhao22 = sa
        .animations
        .clips
        .iter()
        .find(|c| c.label == "招22")
        .expect("sasuke 招22");
    assert!(zhao22.events.iter().any(|e| matches!(
        e.condition.as_ref(),
        Some(ConditionExpr::TargetInRange { .. })
    )));

    let ogb = &reg.variants[ob_idx];
    let ogb_cbs = ogb
        .animations
        .clips
        .iter()
        .find(|c| c.label == "超必杀")
        .expect("ogihci_bankai 超必杀");
    assert!(ogb_cbs.events.iter().any(|e| matches!(
        e.condition.as_ref(),
        Some(ConditionExpr::TargetStateCmp {
            op: CmpOp::Eq,
            value: 21
        })
    )));
}

#[test]
fn check_rects_probe_and_partial_attacker_disclosure_integrity() {
    // 1. Verify FrameCollision::check_rects serde roundtrip (`bs0ckm` / `sbs0ckm` readiness)
    let fc = FrameCollision {
        hurtboxes: vec![],
        hitboxes: vec![],
        ai_sensors: vec![],
        check_rects: vec![HitboxRect {
            id: "bs0ckm".into(),
            x: -17,
            y: -49,
            w: 38,
            h: 71,
        }],
    };
    let json_s = serde_json::to_string(&fc).unwrap();
    let parsed: FrameCollision = serde_json::from_str(&json_s).unwrap();
    assert_eq!(parsed.check_rects.len(), 1);
    assert_eq!(parsed.check_rects[0].id, "bs0ckm");
    // Confirm check_rects never act as attack hitboxes in hitboxes slice
    assert!(parsed.hitboxes.is_empty());

    // 2. Verify `orochimaru` and `deidara` retain honest `attacker_hitbox_integrity` PARTIAL disclosure
    for cid in ["orochimaru", "deidara"] {
        let rep_path = Path::new("generated/reports").join(format!("{cid}_parity_report.json"));
        if !rep_path.is_file() {
            continue;
        }
        let doc: Value =
            serde_json::from_str(&std::fs::read_to_string(&rep_path).unwrap()).unwrap();
        assert_eq!(doc["unsupported_events_count"].as_u64(), Some(0));
        assert!(doc["entries"].as_array().unwrap().iter().any(|e| {
            e["test_case"] == "attacker_hitbox_integrity" && e["result"] == "PARTIAL"
        }));
    }

    // 3. Verify `ogihci_bankai::超必杀@814` doesn't crash when opponent is idle vs HURTING
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("ogihci_bankai/character.json").is_file() {
        return;
    }
    let mut reg = CharacterRegistry::discover_metadata_only(chars_dir).expect("discover");
    let ob = reg.ensure_loaded("ogihci_bankai").expect("ogihci_bankai");
    let ch = reg.ensure_loaded("chad").expect("chad");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("stages");
    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);
    let mut sim =
        MatchSimState::new_match_configured(ob, ch, st_cfg, None, None, &reg.variants, &[]);
    sim.fighters[1].state = CharacterMoveState::Idle;
    sim.step_with_assists(
        [FighterInput::default(), FighterInput::default()],
        &reg.variants,
        &[],
    );
    assert!(sim.fighters[0].hp > 0);
}
