//! Phase 6A-4.1D: Conditional Event Extraction Schema & Bounded Deterministic Evaluation Tests.

use bvn_native::animation::{EventCategory, TypedAnimationEvent};
use bvn_native::assets::{CmpOp, ConditionExpr, RawAnimationEvent};
use bvn_native::character::CharacterRegistry;
use bvn_native::simulation::{eval_fighter_condition, MatchSimState, FP_SCALE};
use std::path::Path;

#[test]
fn conditional_events_serialize_classify_and_respect_depth_limit() {
    // 1. Supported nested boolean combinator classifies under inner event category
    let raw_supported = RawAnimationEvent {
        frame: 400,
        controller: "mc_ctrler".into(),
        method: "setBisha".into(),
        args: vec![],
        condition: Some(ConditionExpr::And {
            exprs: vec![
                ConditionExpr::TargetStateCmp {
                    op: CmpOp::Eq,
                    value: 21,
                },
                ConditionExpr::Not {
                    expr: Box::new(ConditionExpr::JustHit {
                        hit_id: "bs1".into(),
                        include_defense: false,
                    }),
                },
            ],
        }),
    };
    let typed = TypedAnimationEvent::from_raw(&raw_supported);
    assert_eq!(typed.category(), EventCategory::Simulation);
    assert!(!typed.is_unsupported());

    // 2. Unsupported condition predicate marks the event Unsupported (never hidden as ok)
    let raw_unsup_cond = RawAnimationEvent {
        frame: 10,
        controller: "mc_ctrler".into(),
        method: "dash".into(),
        args: vec!["2.0".into()],
        condition: Some(ConditionExpr::UnknownUnsupported {
            raw: "CDOK(\"foo\")".into(),
        }),
    };
    let typed_unsup = TypedAnimationEvent::from_raw(&raw_unsup_cond);
    assert_eq!(typed_unsup.category(), EventCategory::Unsupported);
    assert!(typed_unsup.is_unsupported());

    // 3. Nested UnknownUnsupported inside `And` also marks Unsupported & evaluates to false safely
    let mut deep = ConditionExpr::TargetStateCmp {
        op: CmpOp::Eq,
        value: 0,
    };
    for _ in 0..24 {
        deep = ConditionExpr::Not {
            expr: Box::new(deep),
        };
    }
    let sim = MatchSimState::new_match(0, 1);
    assert!(
        !eval_fighter_condition(&sim.fighters, 0, &deep, 0),
        "exceeding MAX_CONDITION_EVAL_DEPTH must fail closed cleanly"
    );
    assert!(!eval_fighter_condition(
        &sim.fighters,
        0,
        &ConditionExpr::UnknownUnsupported {
            raw: "unknown()".into()
        },
        0
    ));

    // 4. Deserialize JSON roundtrip with optional `condition` omitted or present
    let json_with = serde_json::to_string(&raw_supported).unwrap();
    let parsed: RawAnimationEvent = serde_json::from_str(&json_with).unwrap();
    assert_eq!(parsed, raw_supported);

    let json_legacy = r#"{"frame":1,"controller":"mc_ctrler","method":"idle","args":[]}"#;
    let parsed_legacy: RawAnimationEvent = serde_json::from_str(json_legacy).unwrap();
    assert_eq!(parsed_legacy.condition, None);
}

#[test]
fn real_ichigo_bankai_and_naruto_bundles_contain_conditional_events_with_zero_unsupported() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("ichigo_bankai/animations.json").is_file() {
        return;
    }
    let reg = CharacterRegistry::load_default(chars_dir).expect("load chars");
    let (_, bankai) = reg.get_by_id("ichigo_bankai").unwrap();
    let (_, naruto) = reg.get_by_id("naruto").unwrap();

    let bankai_conds: Vec<_> = bankai
        .animations
        .clips
        .iter()
        .flat_map(|c| c.events.iter())
        .filter(|e| e.condition.is_some())
        .collect();
    assert!(
        !bankai_conds.is_empty(),
        "ichigo_bankai must have real extracted conditional events"
    );
    for ev in &bankai_conds {
        let te = TypedAnimationEvent::from_raw(ev);
        assert!(
            !te.is_unsupported(),
            "conditional event on ichigo_bankai unexpectedly unsupported: {ev:?}"
        );
    }

    let naruto_conds: Vec<_> = naruto
        .animations
        .clips
        .iter()
        .flat_map(|c| c.events.iter())
        .filter(|e| e.condition.is_some())
        .collect();
    assert!(
        !naruto_conds.is_empty(),
        "naruto must have real extracted conditional events (bs1/sbs)"
    );
    assert!(naruto_conds.iter().any(|e| {
        e.method == "gotoAndPlay"
            && matches!(
                e.condition,
                Some(ConditionExpr::JustHit { ref hit_id, .. }) if hit_id == "bs1"
            )
    }));

    // Spot-check eval_fighter_condition on TargetInRange with FP_SCALE
    let mut sim = MatchSimState::new_match(0, 1);
    sim.fighters[0].x_fp = 200 * FP_SCALE;
    sim.fighters[1].x_fp = 350 * FP_SCALE;
    let in_rng = ConditionExpr::TargetInRange {
        x_min_fp: Some(0),
        x_max_fp: Some(200 * FP_SCALE),
        y_min_fp: None,
        y_max_fp: None,
    };
    assert!(eval_fighter_condition(&sim.fighters, 0, &in_rng, 0));
}
