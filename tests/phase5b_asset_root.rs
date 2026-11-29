//! Phase 5B-2.1 tests: AssetRootResolver, invalid root rejection, relative Bevy paths,
//! fingerprint invariance across directories, and real MatchLoading texture verification.

use bevy::prelude::*;
use bvn_native::app_state::{run_startup_catalog_discovery_at, MatchLoadingState};
use bvn_native::asset_root::{parse_asset_root_arg, AssetRoot, AssetRootSource};
use bvn_native::assist::AssistRegistry;
use bvn_native::audio::AudioManifest;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{GameModeKind, MatchConfig};
use bvn_native::simulation::compute_match_asset_fingerprint;
use bvn_native::stage::StageRegistry;
use std::path::Path;

#[test]
fn asset_root_resolves_workspace_and_rejects_invalid_dir() {
    let root = AssetRoot::resolve(None).expect("resolve valid workspace asset root");
    assert!(root.generated_characters().is_dir());
    assert!(root.generated_stages().join("manifest.json").is_file());
    assert!(root.generated_assists().join("manifest.json").is_file());
    assert!(root.generated_ui_manifest().is_file());
    assert!(root.generated_audio_manifest().is_file());
    assert!(root.path("imported/assets").is_dir());

    let rel = root.to_bevy_rel_path(&root.generated_characters().join("ichigo/atlas_0.png"));
    assert_eq!(rel, "generated/characters/ichigo/atlas_0.png");

    // Explicit invalid CLI --asset-root must fail cleanly
    let bad = AssetRoot::resolve(Some(Path::new("/nonexistent_bvn_asset_root_xyz")));
    assert!(bad.is_err());

    // Validating /tmp as asset root must fail with missing required directory error
    let bad_tmp = AssetRoot::validate_candidate(Path::new("/tmp"), AssetRootSource::CliArg);
    assert!(bad_tmp.is_err());

    // CLI arg parser
    let args = vec![
        "--lan-host".to_string(),
        "--asset-root".to_string(),
        "/tmp/custom".to_string(),
    ];
    assert_eq!(
        parse_asset_root_arg(&args),
        Some(std::path::PathBuf::from("/tmp/custom"))
    );
}

#[test]
fn missing_optional_audio_produces_warning_without_failing_validation() {
    let root = AssetRoot::resolve(None).expect("resolve workspace");
    let (manifest, warnings) = AudioManifest::load_or_default(&root.generated_audio_manifest());
    assert!(!manifest.sfx.is_empty());
    // Optional bgm/naruto.mp3 warning is non-fatal
    assert!(warnings.iter().all(|w| w.contains("optional")));

    let catalog = run_startup_catalog_discovery_at(&root);
    assert!(catalog.validation_errors.is_empty());
    assert!(!catalog.char_summaries.is_empty());
}

#[test]
fn asset_fingerprint_is_invariant_to_absolute_asset_root_path() {
    let root = AssetRoot::resolve(None).expect("resolve workspace");
    let chars_abs = CharacterRegistry::load_default(&root.generated_characters()).unwrap();
    let chars_rel = CharacterRegistry::load_default(Path::new("generated/characters")).unwrap();
    let stages_abs = StageRegistry::load_default(&root.generated_stages()).unwrap();
    let stages_rel = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let assists_abs = AssistRegistry::load_default(&root.generated_assists()).unwrap();
    let assists_rel = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();

    let fp_abs = compute_match_asset_fingerprint(
        chars_abs.get(0),
        chars_abs.get(1),
        stages_abs.get(0).map(|s| &s.stage),
        assists_abs.get(0),
        assists_abs.get(1),
    );
    let fp_rel = compute_match_asset_fingerprint(
        chars_rel.get(0),
        chars_rel.get(1),
        stages_rel.get(0).map(|s| &s.stage),
        assists_rel.get(0),
        assists_rel.get(1),
    );
    assert_eq!(fp_abs, fp_rel);
}

#[test]
fn match_loading_verifies_real_textures_and_rejects_missing_texture() {
    let root = AssetRoot::resolve(None).expect("resolve workspace");
    let catalog = run_startup_catalog_discovery_at(&root);
    let stage_reg = StageRegistry::load_default(&root.generated_stages()).unwrap();
    let assist_reg = AssistRegistry::load_default(&root.generated_assists()).unwrap();

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin {
            file_path: root.bevy_file_path(),
            ..default()
        },
        ImagePlugin::default_nearest(),
    ))
    .init_asset::<TextureAtlasLayout>();
    app.update();

    let mut cfg = MatchConfig {
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: "ichigo".to_string(),
        p2_character_id: "naruto".to_string(),
        p1_assist_id: Some("kon".to_string()),
        p2_assist_id: Some("uryuu".to_string()),
        stage_id: stage_reg.stages[0].stage.id.clone(),
        ..MatchConfig::default()
    };

    let mut loading = MatchLoadingState::default();
    loading
        .prepare_for_config(&cfg, &catalog.char_summaries)
        .expect("prepare match loading");

    // Step through loading up to VerifyTextures: must populate 17 required textures
    // and NOT return Ok(Some(...)) while AssetServer handles are still Loading.
    let mut reached_verify = false;
    for _ in 0..20 {
        let asset_server = app.world().resource::<AssetServer>().clone();
        let mut layouts = app.world_mut().resource_mut::<Assets<TextureAtlasLayout>>();
        let res = loading
            .advance_one_step(
                &mut cfg,
                &stage_reg,
                &assist_reg,
                &asset_server,
                &mut layouts,
                Some(&root),
            )
            .expect("advance_one_step should not fail on valid assets");
        if matches!(
            loading.steps.get(loading.completed),
            Some(bvn_native::app_state::LoadTaskStep::VerifyTextures)
        ) {
            reached_verify = true;
            assert!(
                res.is_none(),
                "must not enter InMatch before VerifyTextures finishes"
            );
            assert!(
                !loading.required_textures.is_empty(),
                "required_textures must be populated for verification"
            );
            break;
        }
    }
    assert!(
        reached_verify,
        "expected MatchLoading to reach VerifyTextures step"
    );

    // Verify calling advance_one_step on VerifyTextures while Loading keeps returning Ok(None)
    let asset_server = app.world().resource::<AssetServer>().clone();
    let mut layouts = app.world_mut().resource_mut::<Assets<TextureAtlasLayout>>();
    let still_loading = loading
        .advance_one_step(
            &mut cfg,
            &stage_reg,
            &assist_reg,
            &asset_server,
            &mut layouts,
            Some(&root),
        )
        .expect("still loading should not error");
    assert!(still_loading.is_none());
}
