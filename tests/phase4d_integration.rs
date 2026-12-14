//! Phase 4D Integration Tests: Character Expansion, Multi-Floor Stages, Assist System & Snapshot v3.

use bvn_native::assets::{AssetLoadError, TransformationDef};
use bvn_native::assist::AssistRegistry;
use bvn_native::character::{
    validate_transformation_graph, CharacterMetadataSummary, CharacterRegistry,
};
use bvn_native::combat::{classify_skill_support, SkillSupportStatus};
use bvn_native::simulation::{
    compute_match_asset_fingerprint_with_closures, CharacterMoveState, FighterInput, MatchSimState,
    MatchStateError, SkillEntityKind, StageSimConfig, FP_SCALE, MATCH_STATE_VERSION,
};
use bvn_native::stage::StageRegistry;
use std::path::{Path, PathBuf};

fn load_chars() -> CharacterRegistry {
    CharacterRegistry::load_default(Path::new("generated/characters"))
        .expect("generated/characters must contain Phase 4D bundles")
}

fn load_stages() -> StageRegistry {
    StageRegistry::load_default(Path::new("generated/stages"))
        .expect("generated/stages must contain Phase 4D bundles")
}

fn load_assists() -> AssistRegistry {
    AssistRegistry::load_default(Path::new("generated/assists"))
        .expect("generated/assists must contain Phase 4D bundles")
}

#[test]
fn character_registry_discovery_cycle_rejection_and_lazy_loading() {
    let reg = load_chars();
    let ids = reg.all_ids();
    assert!(ids.len() >= 5, "expected at least 5 bundles, got {ids:?}");
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(ids, sorted, "registry IDs must be lexicographically sorted");
    for core_id in [
        "ichigo",
        "ichigo_bankai",
        "ichigo_vizored",
        "naruto",
        "naruto_oneTail",
    ] {
        assert!(ids.contains(&core_id), "missing core bundle {core_id}");
    }
    assert!(reg.index_of("naruto").is_some());
    assert!(reg.get_by_id("ichigo_vizored").is_some());
    assert!(reg.catalog_fingerprint() != 0);

    // Transformation graph cycle detection
    let dummy_tr = |target: &str| TransformationDef {
        clip_label: "万解".into(),
        frame: 100,
        param: 0,
        target_root_frame: 3,
        target_start_frame: 2,
        target_character_id: Some(target.into()),
    };
    let cyclic = vec![
        CharacterMetadataSummary {
            id: "a".into(),
            name: "A".into(),
            comic_type: 0,
            portrait_path: None,
            transformations: vec![dummy_tr("b")],
            gameplay_fingerprint_sha256: "0".repeat(64),
            root_dir: PathBuf::from("a"),
        },
        CharacterMetadataSummary {
            id: "b".into(),
            name: "B".into(),
            comic_type: 0,
            portrait_path: None,
            transformations: vec![dummy_tr("a")],
            gameplay_fingerprint_sha256: "1".repeat(64),
            root_dir: PathBuf::from("b"),
        },
    ];
    let err = validate_transformation_graph(&cyclic, true)
        .expect_err("cyclic transformation graph must return ValidationError");
    assert!(matches!(err, AssetLoadError::ValidationError(_)));

    // Synthetic missing target check + strict catalog validation (19/19 edges present in Phase 6A-5.2+)
    let missing_target = vec![CharacterMetadataSummary {
        id: "naruto_oneTail".into(),
        name: "Naruto".into(),
        comic_type: 0,
        portrait_path: None,
        transformations: vec![dummy_tr("naruto_fourTail_missing")],
        gameplay_fingerprint_sha256: "2".repeat(64),
        root_dir: PathBuf::from("naruto_oneTail"),
    }];
    let strict_err = validate_transformation_graph(&missing_target, true)
        .expect_err("missing target must fail strict graph validation");
    assert!(matches!(strict_err, AssetLoadError::ValidationError(_)));
    reg.validate_transformation_targets_strict()
        .expect("complete 55+ roster has all doWanKai transformation targets");

    // Lazy / on-demand loading keeps memory clean until requested
    let mut lazy = CharacterRegistry::discover_metadata_only(Path::new("generated/characters"))
        .expect("metadata discovery succeeds");
    assert!(lazy.variants.is_empty());
    let idx = lazy.ensure_loaded("naruto").expect("lazy load naruto");
    assert_eq!(lazy.variants[idx].character.id, "naruto");
}

#[test]
fn ichigo_full_transformation_chain_and_vizored_combat() {
    let reg = load_chars();
    let idx_ichigo = reg.index_of("ichigo").unwrap();
    let idx_bankai = reg.index_of("ichigo_bankai").unwrap();
    let idx_vizored = reg.index_of("ichigo_vizored").unwrap();

    let mut m = MatchSimState::new_match(idx_ichigo, idx_ichigo);
    m.fighters[0].hp = 820;
    m.fighters[0].qi = 300;
    m.fighters[0].energy_fp = 75 * FP_SCALE;

    // 1. Transform `ichigo -> ichigo_bankai`
    m.step(
        [
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );
    for _ in 0..360 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
    }
    assert_eq!(m.fighters[0].variant_index, idx_bankai);
    assert_eq!(m.fighters[0].hp, 820);
    assert_eq!(m.fighters[0].state, CharacterMoveState::Idle);

    // 2. Transform `ichigo_bankai -> ichigo_vizored`
    m.fighters[0].qi = 300;
    m.step(
        [
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );
    for _ in 0..220 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
    }
    assert_eq!(m.fighters[0].variant_index, idx_vizored);
    assert_eq!(m.fighters[0].hp, 820);
    assert_eq!(m.fighters[0].state, CharacterMoveState::Idle);
    assert_eq!(
        reg.variants[idx_vizored].character.movement.speed,
        14 * FP_SCALE
    );
}

#[test]
fn naruto_combat_timeout_projectile_attackers_and_onetail_chain() {
    let reg = load_chars();
    let idx_naruto = reg.index_of("naruto").unwrap();
    let idx_onetail = reg.index_of("naruto_oneTail").unwrap();
    assert_eq!(reg.variants[idx_naruto].character.defense_type, 1);

    // Test `招2` firing `zh2atm` + `"timeout"` label and `砍技2` (W+J) spawning `fenshen` / `fenshen2`
    let mut m = MatchSimState::new_match(idx_naruto, idx_naruto);
    m.fighters[0].x_fp = -40 * FP_SCALE;
    m.fighters[1].x_fp = 80 * FP_SCALE;

    // Trigger `砍技2` (W+J) -> spawns `fenshen` / `fenshen2` (`SkillEntityKind::Attacker`)
    m.step(
        [
            FighterInput {
                up: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );
    let mut saw_attacker = false;
    for _ in 0..80 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
        if m.projectiles
            .iter()
            .any(|p| p.kind == SkillEntityKind::Attacker)
        {
            saw_attacker = true;
        }
    }
    assert!(saw_attacker, "Naruto `砍技2` must spawn Attacker entities");
    assert!(
        m.fighters[1].hp < m.fighters[1].hp_max,
        "Naruto attacker clones must damage opponent"
    );

    // Wait for Idle, then fire `招2` (S+U) and verify `zh2atm` timeout projectile
    for _ in 0..40 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
    }
    m.fighters[1].x_fp = 600 * FP_SCALE;
    m.step(
        [
            FighterInput {
                down: true,
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );
    let mut saw_zh2atm = false;
    let mut saw_timeout = false;
    for _ in 0..120 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
        for p in &m.projectiles {
            if p.projectile_id == "zh2atm" {
                saw_zh2atm = true;
                if p.timed_out {
                    saw_timeout = true;
                }
            }
        }
    }
    assert!(saw_zh2atm, "Naruto `招2` must spawn `zh2atm` projectile");
    assert!(
        saw_timeout,
        "Naruto `zh2atm` must enter `\"timeout\"` state"
    );

    // Return P1 to Idle before testing Naruto -> Naruto OneTail transformation
    for _ in 0..40 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
    }
    m.fighters[0].qi = 300;
    m.step(
        [
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );
    for _ in 0..520 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
    }
    assert_eq!(m.fighters[0].variant_index, idx_onetail);
    assert_eq!(
        classify_skill_support("naruto_oneTail", "万解"),
        SkillSupportStatus::Supported
    );

    // Phase 6A-3: Transforming `naruto_oneTail -> naruto_fourTail` (`Qi = 300`, `J+K`) now succeeds
    let idx_fourtail = reg.index_of("naruto_fourTail").unwrap();
    m.fighters[0].qi = 300;
    m.step(
        [
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );
    for _ in 0..180 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
    }
    assert_eq!(m.fighters[0].variant_index, idx_fourtail);
    assert_eq!(m.fighters[0].qi, 0);
}

#[test]
fn stages_wide_bounds_multifloor_landing_and_drop_through() {
    let chars = load_chars();
    let stages = load_stages();
    let all_stage_ids = stages.all_ids();
    assert!(all_stage_ids.len() >= 2);
    assert!(all_stage_ids.contains(&"desert"));
    assert!(all_stage_ids.contains(&"shuangji"));

    // 1. Desert wide bounds [0..2000]: fighter can walk well past 1500 px cleanly
    let (_, desert) = stages.get_by_id("desert").unwrap();
    let desert_cfg = StageSimConfig::from_stage(&desert.stage, &desert.floors);
    let mut dm =
        MatchSimState::new_match_configured(0, 3, desert_cfg, None, None, &chars.variants, &[]);
    dm.fighters[0].x_fp = 1480 * FP_SCALE;
    for _ in 0..30 {
        dm.step(
            [
                FighterInput {
                    right: true,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &chars.variants,
        );
    }
    assert!(dm.fighters[0].x_fp > 1500 * FP_SCALE);
    assert!(dm.fighters[0].x_fp <= 1990 * FP_SCALE);

    // 2. Shuangji elevated `FloorVO`: jump onto middle platform `ban2`, verify landing + `S+K` drop-through
    let (_, sj) = stages.get_by_id("shuangji").unwrap();
    let sj_cfg = StageSimConfig::from_stage(&sj.stage, &sj.floors);
    let ban2 = sj_cfg
        .floors
        .iter()
        .find(|fl| fl.y_fp > 450 * FP_SCALE)
        .unwrap()
        .clone();
    let mut sm =
        MatchSimState::new_match_configured(0, 3, sj_cfg.clone(), None, None, &chars.variants, &[]);

    // Place P1 above `ban2` falling gently downward so P1 lands cleanly on `ban2`
    sm.fighters[0].x_fp = (ban2.x_from_fp + ban2.x_to_fp) / 2;
    sm.fighters[0].y_fp = ban2.y_fp - 3 * FP_SCALE;
    sm.fighters[0].vy_fp = 0;
    sm.fighters[0].is_in_air = true;
    sm.fighters[0].is_touch_floor = false;
    sm.step(
        [FighterInput::default(), FighterInput::default()],
        &chars.variants,
    );
    assert!(!sm.fighters[0].is_in_air, "must land on ban2 FloorVO");
    assert!(!sm.fighters[0].is_touch_bottom);
    assert!(sm.fighters[0].current_floor_idx.is_some());
    assert_eq!(sm.fighters[0].y_fp, ban2.y_fp);

    // Trigger `S+K` (`doJumpDown`): drops through `ban2` to bottom ground
    sm.step(
        [
            FighterInput {
                down: true,
                jump_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    assert!(sm.fighters[0].is_in_air);
    for _ in 0..40 {
        sm.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
    }
    assert!(!sm.fighters[0].is_in_air);
    assert!(sm.fighters[0].is_touch_bottom);
    assert_eq!(sm.fighters[0].y_fp, sj_cfg.player_bottom_fp);

    // Verify deterministic horizontal walk off platform edge falls cleanly
    sm.fighters[0].x_fp = ban2.x_to_fp - 2 * FP_SCALE;
    sm.fighters[0].y_fp = ban2.y_fp;
    sm.fighters[0].current_floor_idx = Some(
        sj_cfg
            .floors
            .iter()
            .position(|fl| fl.y_fp == ban2.y_fp)
            .unwrap(),
    );
    for _ in 0..20 {
        sm.step(
            [
                FighterInput {
                    right: true,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &chars.variants,
        );
    }
    assert!(sm.fighters[0].current_floor_idx.is_none());
}

#[test]
fn assist_kon_and_uryuu_summon_combat_buff_and_cleanup() {
    let chars = load_chars();
    let stages = load_stages();
    let assists = load_assists();
    // Phase 6B-2.1 adds catalog-driven bundles; kon/uryuu must remain present and unchanged.
    let ids = assists.all_ids();
    assert!(ids.contains(&"kon") && ids.contains(&"uryuu"), "{ids:?}");
    let kon_idx = assists.index_of("kon").unwrap();
    let uryuu_idx = assists.index_of("uryuu").unwrap();
    let (_, sj) = stages.get_by_id("shuangji").unwrap();
    let sj_cfg = StageSimConfig::from_stage(&sj.stage, &sj.floors);

    // 1. Kon summon: damages nearby opponent, grants +30% `attackUp`, regens `fzqi`, removes at f102
    let mut km = MatchSimState::new_match_configured(
        0,
        3,
        sj_cfg.clone(),
        Some(kon_idx),
        Some(uryuu_idx),
        &chars.variants,
        &assists.assists,
    );
    km.fighters[0].x_fp = 420 * FP_SCALE;
    km.fighters[1].x_fp = 445 * FP_SCALE;
    km.step_with_assists(
        [
            FighterInput {
                assist_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
        &assists.assists,
    );
    assert_eq!(km.assists.len(), 1);
    assert_eq!(km.fighters[0].fzqi_fp, 0);

    let mut saw_buff = false;
    for _ in 0..220 {
        km.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
            &assists.assists,
        );
        if km.fighters[0].buff_attack_bonus_pct == 30 {
            saw_buff = true;
        }
    }
    assert!(km.fighters[1].hp < km.fighters[1].hp_max, "Kon must hit P2");
    assert!(saw_buff, "Kon frame 69 must apply +30% attackUp buff");
    assert!(km.assists.is_empty(), "Kon must despawn after frame 102");
    assert!(km.fighters[0].fzqi_fp > 0, "fzqi must regen over time");

    // 2. Uryuu summon: moves above P2, triggers `bisha` freeze, hits for 80 power, ends freeze & cleans up
    let mut um = MatchSimState::new_match_configured(
        0,
        3,
        sj_cfg,
        Some(uryuu_idx),
        Some(kon_idx),
        &chars.variants,
        &assists.assists,
    );
    um.fighters[1].x_fp = 650 * FP_SCALE;
    um.step_with_assists(
        [
            FighterInput {
                assist_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
        &assists.assists,
    );
    let mut saw_freeze = false;
    for _ in 0..140 {
        um.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
            &assists.assists,
        );
        if um.freeze_owner == Some(0) {
            saw_freeze = true;
        }
    }
    assert!(saw_freeze, "Uryuu must trigger bisha freeze-frame");
    assert_eq!(um.freeze_owner, None, "Uryuu endBisha must clear freeze");
    assert!(um.fighters[1].hp <= 920, "Uryuu arrow must deal 80 dmg");
    assert!(um.assists.is_empty(), "Uryuu must despawn after frame 63");
}

#[test]
fn snapshot_v3_compatibility_fingerprints_and_full_replay_determinism() {
    let chars = load_chars();
    let stages = load_stages();
    let assists = load_assists();
    let (_, sj) = stages.get_by_id("shuangji").unwrap();
    let sj_cfg = StageSimConfig::from_stage(&sj.stage, &sj.floors);

    // Reject v1 & v2 cleanly
    for old_ver in [1_u32, 2] {
        let mut val = serde_json::to_value(MatchSimState::default()).unwrap();
        val["version"] = serde_json::json!(old_ver);
        let raw = serde_json::to_string(&val).unwrap();
        let err = MatchSimState::from_json_checked(&raw).expect_err("must reject old version");
        assert_eq!(
            err,
            MatchStateError::VersionMismatch {
                found: old_ver,
                expected: MATCH_STATE_VERSION
            }
        );
    }

    // Asset compatibility fingerprint check
    let mut sim_a = MatchSimState::new_match_configured(
        chars.index_of("naruto").unwrap(),
        chars.index_of("ichigo_vizored").unwrap(),
        sj_cfg,
        Some(0),
        Some(1),
        &chars.variants,
        &assists.assists,
    );
    let fp = compute_match_asset_fingerprint_with_closures(
        chars.index_of("naruto").unwrap(),
        chars.index_of("ichigo_vizored").unwrap(),
        &chars.variants,
        None,
        assists.get(0),
        assists.get(1),
    );
    assert_eq!(sim_a.asset_fingerprint, fp);

    // Rollback snapshot + replay determinism across combat, assist summon, and jump/drop
    let snap = sim_a.snapshot();
    let json = serde_json::to_string(&snap).unwrap();
    let mut sim_b = MatchSimState::from_json_checked(&json).unwrap();
    sim_b
        .restore_checked(snap.clone(), Some(fp))
        .expect("matching fingerprint succeeds");
    let fp_err = sim_b
        .restore_checked(snap, Some(fp ^ 1))
        .expect_err("mismatched fingerprint must error");
    assert!(matches!(
        fp_err,
        MatchStateError::FingerprintMismatch { .. }
    ));

    let script = |t: usize| -> [FighterInput; 2] {
        let p1 = FighterInput {
            right: t < 15,
            assist_just_pressed: t == 16,
            skill_just_pressed: t == 25,
            down: t == 40,
            attack_just_pressed: t == 40,
            ..Default::default()
        };
        let p2 = FighterInput {
            left: t < 20,
            down: (50..=60).contains(&t),
            ..Default::default()
        };
        [p1, p2]
    };

    for t in 0..120 {
        let inp = script(t);
        sim_a.step_with_assists(inp, &chars.variants, &assists.assists);
        sim_b.step_with_assists(inp, &chars.variants, &assists.assists);
        assert_eq!(sim_a.state_hash(), sim_b.state_hash());
    }
    assert_eq!(sim_a, sim_b);
}
