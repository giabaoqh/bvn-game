//! Phase 6A-4.2F: 28-Variant Asset Scalability, Closure Fingerprinting, Tamper Rejection & v7 Fixture Verification.

use bvn_native::asset_root::AssetRoot;
use bvn_native::assist::AssistRegistry;
use bvn_native::character::{validate_transformation_graph, CharacterRegistry};
use bvn_native::config::{GameModeKind, MatchConfig, MatchConfigError, RoundRulesConfig};
use bvn_native::netcode::replay_fixture::verify_replay_fixture_from_path;
use bvn_native::simulation::{
    compute_match_asset_fingerprint_with_closures, MatchSimState, StageSimConfig,
    MATCH_STATE_VERSION,
};
use bvn_native::stage::StageRegistry;
use std::fs;
use std::path::{Path, PathBuf};

fn copy_dir_recursive(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let e = entry.unwrap();
        let p = e.path();
        let target = dst.join(e.file_name());
        if p.is_dir() {
            copy_dir_recursive(&p, &target);
        } else {
            fs::copy(&p, &target).unwrap();
        }
    }
}

struct TempDirGuard(PathBuf);
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn closure_fingerprint_detects_tampered_transformation_target_and_loads_invariantly() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("rukia_shikai/character.json").is_file() {
        return;
    }

    let reg_full = CharacterRegistry::load_default(chars_dir).expect("load 28 chars");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("stages");
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).expect("assists");
    assert!(reg_full.variants.len() >= 28);

    // 1. Reversed lazy closure vs full 28-variant registry match identically
    let mut reg_lazy = CharacterRegistry::discover_metadata_only(chars_dir).expect("discover");
    let k_lazy = reg_lazy.ensure_loaded_closure("kenshin").expect("kenshin");
    let r_lazy = reg_lazy.ensure_loaded_closure("rukia").expect("rukia");
    let k_full = reg_full.index_of("kenshin").unwrap();
    let r_full = reg_full.index_of("rukia").unwrap();
    assert_ne!(k_lazy, k_full);

    let fp_lazy = compute_match_asset_fingerprint_with_closures(
        r_lazy,
        k_lazy,
        &reg_lazy.variants,
        Some(&stages.stages[0].stage),
        None,
        None,
    );
    let fp_full = compute_match_asset_fingerprint_with_closures(
        r_full,
        k_full,
        &reg_full.variants,
        Some(&stages.stages[0].stage),
        None,
        None,
    );
    assert_eq!(fp_lazy, fp_full);

    let cfg = MatchConfig {
        schema_version: MATCH_STATE_VERSION,
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: "rukia".into(),
        p2_character_id: "kenshin".into(),
        p1_assist_id: Some("kon".into()),
        p2_assist_id: Some("uryuu".into()),
        stage_id: stages.stages[0].stage.id.clone(),
        round_rules: RoundRulesConfig::default(),
        seed: 777,
        asset_fingerprint: 0,
    };
    let v_full = cfg
        .validate_against_catalog(&reg_full.summaries, &stages, &assists)
        .unwrap();
    let v_lazy = cfg
        .validate_against_catalog(&reg_lazy.summaries, &stages, &assists)
        .unwrap();
    assert_eq!(v_full.expected_fingerprint, v_lazy.expected_fingerprint);

    // 2. Global graph has zero missing `doWanKai` edges once 19/19 targets exist, while filtered subset warns cleanly without blocking
    let graph_warnings = validate_transformation_graph(&reg_full.summaries, false).unwrap();
    assert!(
        graph_warnings.is_empty(),
        "expected 0 missing targets: {graph_warnings:?}"
    );
    let subset: Vec<_> = reg_full
        .summaries
        .iter()
        .filter(|s| s.id != "uryuu_ginreigojiaku")
        .cloned()
        .collect();
    let subset_warnings = validate_transformation_graph(&subset, false).unwrap();
    assert!(subset_warnings
        .iter()
        .any(|w| w.contains("uryuu_ginreigojiaku")));

    // 3. Tampering ONLY `rukia_shikai/character.json` MUST change closure fingerprint even though `rukia` itself is unchanged
    let tmp_root = std::env::temp_dir().join(format!("bvn_closure_tamper_{}", std::process::id()));
    let _guard = TempDirGuard(tmp_root.clone());
    let _ = fs::remove_dir_all(&tmp_root);
    let tmp_chars = tmp_root.join("characters");
    for cid in ["rukia", "rukia_shikai", "kenshin", "kenshin_slash"] {
        copy_dir_recursive(&chars_dir.join(cid), &tmp_chars.join(cid));
    }
    let shikai_json = tmp_chars.join("rukia_shikai/character.json");
    let mut sh_val: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&shikai_json).unwrap()).unwrap();
    sh_val["gameplay_fingerprint_sha256"] = serde_json::json!("a".repeat(64));
    fs::write(&shikai_json, serde_json::to_string_pretty(&sh_val).unwrap()).unwrap();

    let reg_tampered = CharacterRegistry::discover_metadata_only(&tmp_chars).unwrap();
    let mut cfg_fp = cfg.clone();
    cfg_fp.asset_fingerprint = v_full.expected_fingerprint;
    let err = cfg_fp
        .validate_against_catalog(&reg_tampered.summaries, &stages, &assists)
        .unwrap_err();
    assert!(matches!(err, MatchConfigError::FingerprintMismatch { .. }));

    // 4. Simulation steps identically across lazy closure vs full registry
    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);
    let sim_full = MatchSimState::new_match_configured(
        r_full,
        k_full,
        st_cfg.clone(),
        Some(0),
        Some(1),
        &reg_full.variants,
        &assists.assists,
    );
    let sim_lazy = MatchSimState::new_match_configured(
        r_lazy,
        k_lazy,
        st_cfg,
        Some(0),
        Some(1),
        &reg_lazy.variants,
        &assists.assists,
    );
    assert_eq!(sim_full.state_hash(), sim_lazy.state_hash());

    // 5. Verify v15 canonical replay passes while v3..=v14 fail cleanly
    let root = AssetRoot::resolve(Some(Path::new("."))).unwrap();
    assert_eq!(MATCH_STATE_VERSION, 15);
    let v15_ok = verify_replay_fixture_from_path(
        &root,
        Path::new("tests/fixtures/bvn_3600f_replay_fixture_v15.json"),
    )
    .expect("v15 replay verify");
    assert!(v15_ok.contains("PASS: 3600 frames verified"));
    for hist in [
        "tests/fixtures/bvn_3600f_replay_fixture.json",
        "tests/fixtures/bvn_3600f_replay_fixture_v4.json",
        "tests/fixtures/bvn_3600f_replay_fixture_v5.json",
        "tests/fixtures/bvn_3600f_replay_fixture_v6.json",
        "tests/fixtures/bvn_3600f_replay_fixture_v7.json",
        "tests/fixtures/bvn_3600f_replay_fixture_v8.json",
        "tests/fixtures/bvn_3600f_replay_fixture_v9.json",
        "tests/fixtures/bvn_3600f_replay_fixture_v10.json",
        "tests/fixtures/bvn_3600f_replay_fixture_v11.json",
        "tests/fixtures/bvn_3600f_replay_fixture_v12.json",
        "tests/fixtures/bvn_3600f_replay_fixture_v13.json",
        "tests/fixtures/bvn_3600f_replay_fixture_v14.json",
    ] {
        let p = Path::new(hist);
        if p.is_file() {
            assert!(verify_replay_fixture_from_path(&root, p).is_err());
        }
    }
}
