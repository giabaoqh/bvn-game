//! Phase 4E Integration Tests: AppState Lifecycle, Selection Registries, MatchConfig,
//! Settings/Controls Rebinding, Simultaneous Input, Best-of-3 Series, Training Isolation & Cleanup.

use bevy::app::App;
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bvn_native::app_state::{
    cleanup_loaded_match_resources, run_startup_catalog_discovery, AppState, AssistGridSlot,
    CharGridSlot, MatchLoadingState, MatchSeriesState, MenuSelectionSession,
};
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{
    resolve_random_character_id, ControlAction, GameModeKind, MatchConfig, MatchConfigError,
    RoundRulesConfig, SettingsConfig, TrainingConfig,
};
use bvn_native::input::BufferedMatchInput;
use bvn_native::rendering::{
    despawn_match_entities, ensure_persistent_camera, AssistRegistryResource,
    CharacterRegistryResource, FighterSlotMarker, MatchRuntimeState, ProjectileSpriteMarker,
    StageLayerMarker, StageRegistryResource,
};
use bvn_native::simulation::{FighterInput, MatchSimState, StageSimConfig};
use bvn_native::stage::StageRegistry;
use bvn_native::ui::{screen_root_bundle, BattleHudRoot};
use std::path::Path;

#[test]
fn app_state_transitions_and_resource_cleanup() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));
    app.init_state::<AppState>();

    // Spawn 1 persistent camera + test entities across simulated menu/match cycle
    app.add_systems(OnEnter(AppState::Boot), ensure_persistent_camera);
    app.add_systems(OnEnter(AppState::MainMenu), |mut commands: Commands| {
        commands.spawn(screen_root_bundle(AppState::MainMenu));
    });
    app.add_systems(OnEnter(AppState::InMatch), |mut commands: Commands| {
        commands.spawn((FighterSlotMarker(0), Transform::default()));
        commands.spawn((
            StageLayerMarker {
                stage_id: "shuangji".into(),
                pinned_to_camera: false,
                z: 0.0,
                ..default()
            },
            Transform::default(),
        ));
        commands.spawn((ProjectileSpriteMarker(1), Transform::default()));
        commands.spawn(BattleHudRoot);
    });

    // Boot -> MainMenu
    app.update();
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::Boot
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<Camera2d>>()
            .iter(app.world())
            .count(),
        1
    );

    for cycle in 0..3 {
        app.world_mut()
            .resource_mut::<NextState<AppState>>()
            .set(AppState::MainMenu);
        app.update();
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<Node>>()
                .iter(app.world())
                .count(),
            1,
            "Cycle {cycle}: MainMenu root must exist cleanly once"
        );

        // MainMenu -> CharacterSelection -> AssistSelection -> StageSelection -> MatchLoading -> InMatch
        for st in [
            AppState::CharacterSelection,
            AppState::AssistSelection,
            AppState::StageSelection,
            AppState::MatchLoading,
            AppState::InMatch,
        ] {
            app.world_mut()
                .resource_mut::<NextState<AppState>>()
                .set(st);
            app.update();
        }
        // MainMenu screen root must have been despawned cleanly by DespawnOnExit
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<Node>>()
                .iter(app.world())
                .count(),
            0
        );
        // Camera must NEVER duplicate
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<Camera2d>>()
                .iter(app.world())
                .count(),
            1
        );

        // Simulate return to MainMenu & verify cleanup removes match entities & resources
        app.world_mut()
            .insert_resource(MatchRuntimeState::default());
        app.world_mut()
            .run_system_once(despawn_match_entities)
            .unwrap();
        app.world_mut()
            .run_system_once(|mut cmds: Commands| {
                cleanup_loaded_match_resources(&mut cmds);
            })
            .unwrap();
        app.world_mut()
            .run_system_once(bvn_native::ui::cleanup_battle_hud)
            .unwrap();

        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<FighterSlotMarker>>()
                .iter(app.world())
                .count(),
            0
        );
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<StageLayerMarker>>()
                .iter(app.world())
                .count(),
            0
        );
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<BattleHudRoot>>()
                .iter(app.world())
                .count(),
            0
        );
        assert!(app.world().get_resource::<MatchRuntimeState>().is_none());
        assert!(app
            .world()
            .get_resource::<CharacterRegistryResource>()
            .is_none());
        assert!(app
            .world()
            .get_resource::<StageRegistryResource>()
            .is_none());
        assert!(app
            .world()
            .get_resource::<AssistRegistryResource>()
            .is_none());
    }
}

#[test]
fn character_assist_and_stage_selection_dynamic_registries() {
    let catalog = run_startup_catalog_discovery();
    assert!(
        catalog.validation_errors.is_empty(),
        "Unexpected validation errors: {:?}",
        catalog.validation_errors
    );
    assert!(catalog.char_summaries.len() >= 5);
    for core_id in [
        "ichigo",
        "ichigo_bankai",
        "ichigo_vizored",
        "naruto",
        "naruto_oneTail",
    ] {
        assert!(
            catalog.char_summaries.iter().any(|c| c.id == core_id),
            "missing core character {core_id}"
        );
    }
    assert!(catalog.ui_manifest.is_some());

    // Menu catalog discovery MUST keep zero character atlases loaded in memory
    let char_lazy = CharacterRegistry::discover_metadata_only(Path::new("generated/characters"))
        .expect("lazy metadata discovery");
    assert!(char_lazy.variants.is_empty());

    let stage_reg = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let assist_reg = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();

    let mut session = MenuSelectionSession::default();
    session.build_character_slots(&catalog.char_summaries);
    assert!(session.char_slots.iter().any(|s| matches!(
        s,
        CharGridSlot::Character { id, is_base_roster: true, .. } if id == "ichigo"
    )));
    assert!(session.char_slots.iter().any(|s| matches!(
        s,
        CharGridSlot::Character { id, is_base_roster: false, .. } if id == "ichigo_vizored"
    )));
    assert!(session
        .char_slots
        .iter()
        .any(|s| matches!(s, CharGridSlot::Random { id, .. } if id == "random")));

    // Deterministic random pick filters by comic_type accurately
    let bleach_pick = resolve_random_character_id(&catalog.char_summaries, Some(0), 42).unwrap();
    assert_eq!(
        resolve_random_character_id(&catalog.char_summaries, Some(0), 42).unwrap(),
        bleach_pick
    );
    let bleach_summary = catalog
        .char_summaries
        .iter()
        .find(|c| c.id == bleach_pick)
        .expect("bleach random pick must exist in catalog");
    assert_eq!(bleach_summary.comic_type, 0);

    let naruto_pick = resolve_random_character_id(&catalog.char_summaries, Some(1), 42).unwrap();
    assert_eq!(
        resolve_random_character_id(&catalog.char_summaries, Some(1), 42).unwrap(),
        naruto_pick
    );
    let naruto_summary = catalog
        .char_summaries
        .iter()
        .find(|c| c.id == naruto_pick)
        .expect("naruto random pick must exist in catalog");
    assert_eq!(naruto_summary.comic_type, 1);

    // Dynamic assist slots from AssistRegistry
    session.build_assist_slots(&assist_reg);
    assert!(session.assist_slots.iter().any(|s| matches!(
        s,
        AssistGridSlot::Assist { id, playable: true, .. } if id == "kon"
    )));
    assert!(session.assist_slots.iter().any(|s| matches!(
        s,
        AssistGridSlot::Assist { id, playable: true, .. } if id == "uryuu"
    )));
    assert!(session
        .assist_slots
        .iter()
        .any(|s| matches!(s, AssistGridSlot::None)));

    // Stage thumbnails & geometry propagation (`desert`, `shuangji`, ...)
    let all_stage_ids = stage_reg.all_ids();
    assert!(all_stage_ids.len() >= 2);
    assert!(all_stage_ids.contains(&"desert"));
    assert!(all_stage_ids.contains(&"shuangji"));
    let sj_manifest = stage_reg
        .manifest
        .stages
        .iter()
        .find(|m| m.id == "shuangji")
        .unwrap();
    assert_eq!(sj_manifest.preview_img.as_deref(), Some("map/shuangji.png"));
    let (_, sj) = stage_reg.get_by_id("shuangji").unwrap();
    let sj_cfg = StageSimConfig::from_stage(&sj.stage, &sj.floors);
    assert_eq!(sj_cfg.floors.len(), 3);
}

#[test]
fn match_config_validation_invalid_bundles_and_deterministic_replay() {
    let catalog = run_startup_catalog_discovery();
    let stage_reg = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let assist_reg = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();

    let mut cfg = MatchConfig {
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: "ichigo".into(),
        p2_character_id: "naruto".into(),
        p1_assist_id: Some("kon".into()),
        p2_assist_id: Some("uryuu".into()),
        stage_id: "shuangji".into(),
        round_rules: RoundRulesConfig::default(),
        ..Default::default()
    };

    let summary = cfg
        .validate_against_catalog(&catalog.char_summaries, &stage_reg, &assist_reg)
        .expect("valid MatchConfig passes");
    cfg.asset_fingerprint = summary.expected_fingerprint;

    // Collects ichigo -> ichigo_bankai -> ichigo_vizored + naruto -> naruto_oneTail cleanly
    let mut loading = MatchLoadingState::default();
    loading
        .prepare_for_config(&cfg, &catalog.char_summaries)
        .expect("loading plan builds");
    let required_chars =
        MatchConfig::collect_required_character_ids("ichigo", &catalog.char_summaries);
    assert!(required_chars.contains(&"ichigo".to_string()));
    assert!(required_chars.contains(&"ichigo_bankai".to_string()));
    assert!(required_chars.contains(&"ichigo_vizored".to_string()));

    // Invalid bundle / missing ID / fingerprint mismatch handling
    let mut bad_char = cfg.clone();
    bad_char.p1_character_id = "nonexistent_fighter".into();
    assert!(matches!(
        bad_char.validate_against_catalog(&catalog.char_summaries, &stage_reg, &assist_reg),
        Err(MatchConfigError::MissingCharacter(_))
    ));

    let mut bad_stage = cfg.clone();
    bad_stage.stage_id = "missing_map".into();
    assert!(matches!(
        bad_stage.validate_against_catalog(&catalog.char_summaries, &stage_reg, &assist_reg),
        Err(MatchConfigError::MissingStage(_))
    ));

    let mut bad_assist = cfg.clone();
    bad_assist.p2_assist_id = Some("unported_assist".into());
    assert!(matches!(
        bad_assist.validate_against_catalog(&catalog.char_summaries, &stage_reg, &assist_reg),
        Err(MatchConfigError::MissingAssist(_))
    ));

    let mut bad_fp = cfg.clone();
    bad_fp.asset_fingerprint ^= 0xDEAD_BEEF;
    assert!(matches!(
        bad_fp.validate_against_catalog(&catalog.char_summaries, &stage_reg, &assist_reg),
        Err(MatchConfigError::FingerprintMismatch { .. })
    ));

    // Identical MatchConfig + identical inputs produce identical state hash
    let full_chars = CharacterRegistry::load_default(Path::new("generated/characters")).unwrap();
    let (p1_i, p2_i, st_i, a1_i, a2_i) = cfg
        .validate_loaded(&full_chars, &stage_reg, &assist_reg)
        .unwrap();
    let sj_cfg = StageSimConfig::from_stage(
        &stage_reg.get(st_i).unwrap().stage,
        &stage_reg.get(st_i).unwrap().floors,
    );
    let mut sim_a = MatchSimState::new_match_configured(
        p1_i,
        p2_i,
        sj_cfg.clone(),
        a1_i,
        a2_i,
        &full_chars.variants,
        &assist_reg.assists,
    );
    let mut sim_b = MatchSimState::new_match_configured(
        p1_i,
        p2_i,
        sj_cfg,
        a1_i,
        a2_i,
        &full_chars.variants,
        &assist_reg.assists,
    );

    let seq = [
        [
            FighterInput {
                right: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput {
                left: true,
                skill_just_pressed: true,
                ..Default::default()
            },
        ],
        [
            FighterInput {
                right: true,
                ..Default::default()
            },
            FighterInput {
                down: true,
                ..Default::default()
            },
        ],
    ];
    for step_idx in 0..80 {
        let inp = seq[step_idx % 2];
        sim_a.step_with_assists(inp, &full_chars.variants, &assist_reg.assists);
        sim_b.step_with_assists(inp, &full_chars.variants, &assist_reg.assists);
        assert_eq!(sim_a.state_hash(), sim_b.state_hash());
    }
}

#[test]
fn settings_rebinding_and_simultaneous_buffered_input() {
    let mut settings = SettingsConfig::default();
    assert!(settings
        .try_rebind(0, ControlAction::Attack, KeyCode::KeyG)
        .is_ok());
    // Reject reserved system keys and cross-player duplicates
    assert!(settings
        .try_rebind(0, ControlAction::Attack, KeyCode::Escape)
        .is_err());
    assert!(settings
        .try_rebind(1, ControlAction::Jump, KeyCode::KeyG)
        .is_err());
    settings.restore_default_controls();
    assert_eq!(settings.p1_bindings.attack, KeyCode::KeyJ);

    // Simultaneous held + edge-triggered P1 & P2 input buffer behavior
    let mut buf = BufferedMatchInput::default();
    buf.p1.right = true;
    buf.p1.attack_just_pressed = true;
    buf.p2.left = true;
    buf.p2.bisha_just_pressed = true;

    let frame1 = buf.drain_for_tick();
    assert!(frame1[0].right && frame1[0].attack_just_pressed);
    assert!(frame1[1].left && frame1[1].bisha_just_pressed);

    // Held movement stays true on next tick while edge-triggered flags clear cleanly
    let frame2 = buf.drain_for_tick();
    assert!(frame2[0].right && !frame2[0].attack_just_pressed);
    assert!(frame2[1].left && !frame2[1].bisha_just_pressed);

    // Clearing on menu transition drops all held state so inputs never leak into Round 1
    buf.clear();
    let frame3 = buf.drain_for_tick();
    assert_eq!(frame3[0], FighterInput::default());
    assert_eq!(frame3[1], FighterInput::default());
}

#[test]
fn local_multiplayer_series_rematch_and_training_isolation() {
    let mut series = MatchSeriesState::default();
    let rules = RoundRulesConfig::for_mode(GameModeKind::LocalMultiplayer);
    assert_eq!(rules.wins_to_win, 2);
    assert_eq!(rules.round_time_secs, 60);

    // Round 1 Draw: neither gets win point, match continues
    assert!(!series.record_round_result(None, rules.wins_to_win));
    assert_eq!((series.p1_wins, series.p2_wins), (0, 0));

    // Round 2 P1 win -> 1-0, continue
    assert!(!series.record_round_result(Some(0), rules.wins_to_win));
    assert_eq!((series.p1_wins, series.p2_wins), (1, 0));

    // Round 3 P2 win -> 1-1, continue
    assert!(!series.record_round_result(Some(1), rules.wins_to_win));
    assert_eq!((series.p1_wins, series.p2_wins), (1, 1));

    // Round 4 P1 win -> 2-1, Match complete!
    assert!(series.record_round_result(Some(0), rules.wins_to_win));
    assert_eq!(series.match_winner, Some(0));

    // Restart / Rematch reset
    series.reset_for_new_match(1000, 1000);
    assert_eq!((series.p1_wins, series.p2_wins), (0, 0));
    assert_eq!(series.match_winner, None);

    // Training Mode rules stay strictly isolated from Local Multiplayer
    let train_rules = RoundRulesConfig::for_mode(GameModeKind::Training);
    assert_eq!(train_rules.wins_to_win, 0);
    assert_eq!(train_rules.round_time_secs, -1);
    let tcfg = TrainingConfig::default();
    assert!(tcfg.recover_hp && tcfg.recover_qi && tcfg.recover_fzqi);
    assert!(!series.record_round_result(Some(0), train_rules.wins_to_win));
}

#[test]
fn ui_and_hud_systems_pass_bevy_ecs_access_validation() {
    use bvn_native::audio::AudioConfigResource;
    use bvn_native::ui::menus::*;
    use bvn_native::ui::{update_battle_hud, UiAssetsResource};

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        bevy::asset::AssetPlugin::default(),
    ));
    app.init_asset::<Image>();
    app.init_asset::<TextureAtlasLayout>();
    app.init_state::<AppState>();
    app.init_resource::<ButtonInput<KeyCode>>();
    app.init_resource::<MenuSelectionSession>();
    app.init_resource::<bvn_native::app_state::AssetCatalogResource>();
    app.init_resource::<MatchLoadingState>();
    app.init_resource::<MatchSeriesState>();
    app.init_resource::<SettingsConfig>();
    app.init_resource::<TrainingConfig>();
    app.init_resource::<BufferedMatchInput>();
    app.init_resource::<AudioConfigResource>();
    app.init_resource::<UiAssetsResource>();
    app.add_systems(
        Update,
        (
            update_main_menu,
            update_character_selection,
            update_assist_selection,
            update_stage_selection,
            update_match_loading,
            update_battle_hud,
            update_pause_menu,
            update_round_result,
            update_match_result,
        ),
    );
    // Single update validates ALL Bevy ECS Query access sets (catches B0001 panics!)
    app.update();
}
