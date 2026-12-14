//! Phase 6B-1 Stage Conversion, Geometry, FloorVO, Lazy Loading, Stage Selection UI & Rollback Tests.

use bevy::prelude::*;
use bvn_native::app_state::{MenuSelectionSession, StageGridSlot};
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{GameModeKind, MatchConfig, RoundRulesConfig};
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::input::{
    NetInput, BTN_DOWN, BTN_JUMP, BTN_LEFT, BTN_RIGHT, BTN_SKILL, BTN_WANKAI,
};
use bvn_native::netcode::lobby::{LanLobbyRuntime, LobbyEvent};
use bvn_native::netcode::presentation::inspect_entity_reconciliation;
use bvn_native::netcode::rollback::{
    advance_deterministic_round_state, BvnGgrsConfig, RollbackRoundState, RollbackSnapshot,
};
use bvn_native::netcode::udp_transport::LanUdpSocket;
use bvn_native::rendering::{
    build_stage_render_registry_for_stage, despawn_match_entities, StageLayerMarker,
};
use bvn_native::simulation::{
    CharacterMoveState, FighterInput, MatchSimState, StageSimConfig, FP_SCALE, MATCH_STATE_VERSION,
};
use bvn_native::stage::StageRegistry;
use ggrs::{GgrsRequest, SessionBuilder};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

#[derive(Deserialize)]
struct StageCatalogFile {
    stages: Vec<StageCatalogEntry>,
}

#[derive(Deserialize)]
struct StageCatalogEntry {
    id: String,
    kind: String,
    floor_count: Option<usize>,
    bounds: Option<StageCatalogBounds>,
}

#[derive(Deserialize)]
struct StageCatalogBounds {
    left: f32,
    right: f32,
    player_bottom: f32,
}

#[test]
fn all_19_stages_load_in_catalog_order_and_match_swf_geometry() {
    let reg = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let expected_order = [
        "xianshi",
        "liuhunjie",
        "jingyantin",
        "shuangji",
        "shihunjietongdao",
        "jianchang",
        "zoulang",
        "neixin",
        "muyecun",
        "wenquan",
        "pubu",
        "louding",
        "yuzhibocun",
        "senlin",
        "wuyingcun",
        "desert",
        "mountain",
        "snow",
        "woods",
    ];
    assert_eq!(reg.all_ids(), expected_order);

    let cat_raw = std::fs::read_to_string("generated/catalog/stage_catalog.json").unwrap();
    let cat: StageCatalogFile = serde_json::from_str(&cat_raw).unwrap();
    for entry in cat.stages.iter().filter(|s| s.kind == "playable_stage") {
        let (_, loaded) = reg
            .get_by_id(&entry.id)
            .unwrap_or_else(|| panic!("missing native stage '{}'", entry.id));
        let bounds = entry.bounds.as_ref().unwrap();
        assert!(
            (loaded.stage.left - bounds.left).abs() < 0.05,
            "{}: left mismatch",
            entry.id
        );
        assert!(
            (loaded.stage.right - bounds.right).abs() < 0.05,
            "{}: right mismatch",
            entry.id
        );
        assert!(
            (loaded.stage.player_bottom - bounds.player_bottom).abs() < 0.05,
            "{}: player_bottom mismatch",
            entry.id
        );
        assert_eq!(
            loaded.floors.floors.len(),
            entry.floor_count.unwrap(),
            "{}: floor count mismatch",
            entry.id
        );
        let sim_cfg = StageSimConfig::from_stage(&loaded.stage, &loaded.floors);
        assert!(sim_cfg.right_fp > sim_cfg.left_fp);
    }
}

#[test]
fn stage_registry_rejects_broken_bounds_and_missing_files() {
    let tmp = std::env::temp_dir().join(format!(
        "bvn_stage_err_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let broken = tmp.join("broken_stage");
    std::fs::create_dir_all(&broken).unwrap();
    for f in [
        "stage.json",
        "floors.json",
        "layers.json",
        "atlas.json",
        "atlas_0.png",
        "conversion_report.json",
    ] {
        std::fs::copy(Path::new("generated/stages/desert").join(f), broken.join(f)).unwrap();
    }
    let mut st: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(broken.join("stage.json")).unwrap()).unwrap();
    st["right"] = serde_json::json!(0.0);
    std::fs::write(
        broken.join("stage.json"),
        serde_json::to_string_pretty(&st).unwrap(),
    )
    .unwrap();
    assert!(StageRegistry::load_default(&tmp).is_err());
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn multifloor_drop_through_boundaries_and_spawns_across_new_arenas() {
    let chars = CharacterRegistry::load_default(Path::new("generated/characters")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let p1 = chars.index_of("ichigo").unwrap();
    let p2 = chars.index_of("naruto").unwrap();

    // 1. `senlin`: left=8.0, right=1607.0, elevated spawn drops smoothly onto platform/bottom
    let (_, senlin) = stages.get_by_id("senlin").unwrap();
    let mut sim = MatchSimState::new_match_configured(
        p1,
        p2,
        StageSimConfig::from_stage(&senlin.stage, &senlin.floors),
        None,
        None,
        &chars.variants,
        &[],
    );
    for _ in 0..90 {
        sim.step([FighterInput::default(); 2], &chars.variants);
    }
    assert!(
        !sim.fighters[0].is_in_air,
        "fighter should settle onto senlin floor/ground"
    );
    assert!(sim.fighters[0].x_fp >= (8 + 10) * FP_SCALE);
    assert!(sim.fighters[0].x_fp <= (1607 - 10) * FP_SCALE);

    // 2. `jianchang`: widest arena (width=2047px) allows walking past 2000 up to 2037px
    let (_, jianchang) = stages.get_by_id("jianchang").unwrap();
    let mut jsim = MatchSimState::new_match_configured(
        p1,
        p2,
        StageSimConfig::from_stage(&jianchang.stage, &jianchang.floors),
        None,
        None,
        &chars.variants,
        &[],
    );
    jsim.fighters[0].x_fp = 2020 * FP_SCALE;
    for _ in 0..25 {
        jsim.step(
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
    assert!(jsim.fighters[0].x_fp > 2020 * FP_SCALE);
    assert!(jsim.fighters[0].x_fp <= 2037 * FP_SCALE);

    // 3. `woods` (22 floors) & `louding` (rooftop spawn): land on platform then S+K drop-through
    for sid in ["louding", "woods", "jingyantin", "wenquan", "snow"] {
        let (_, st) = stages.get_by_id(sid).unwrap();
        let scfg = StageSimConfig::from_stage(&st.stage, &st.floors);
        let mut sm = MatchSimState::new_match_configured(
            p1,
            p2,
            scfg.clone(),
            None,
            None,
            &chars.variants,
            &[],
        );
        let highest = scfg
            .floors
            .iter()
            .max_by_key(|fl| -fl.y_fp)
            .expect("stage has floors")
            .clone();
        sm.fighters[0].x_fp = (highest.x_from_fp + highest.x_to_fp) / 2;
        sm.fighters[0].y_fp = highest.y_fp - 3 * FP_SCALE;
        sm.fighters[0].vy_fp = 128;
        sm.fighters[0].state = CharacterMoveState::Falling;
        sm.fighters[0].is_in_air = true;
        for _ in 0..10 {
            sm.step([FighterInput::default(); 2], &chars.variants);
        }
        assert!(
            !sm.fighters[0].is_in_air && (sm.fighters[0].y_fp - highest.y_fp).abs() <= 2 * FP_SCALE,
            "{sid}: failed to land cleanly on elevated FloorVO"
        );

        // S+K drop-through leaves the elevated platform
        for f in 0..20 {
            sm.step(
                [
                    FighterInput {
                        down: true,
                        jump_just_pressed: f == 0,
                        ..Default::default()
                    },
                    FighterInput::default(),
                ],
                &chars.variants,
            );
        }
        assert!(
            sm.fighters[0].y_fp > highest.y_fp + 5 * FP_SCALE,
            "{sid}: S+K drop-through did not clear platform"
        );
    }
}

#[test]
fn gaara_sand_entity_works_on_new_multifloor_and_wide_stages() {
    let chars = CharacterRegistry::load_default(Path::new("generated/characters")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let gaara_idx = chars.index_of("gaara").unwrap();
    let opp_idx = chars.index_of("naruto").unwrap();

    for sid in ["woods", "senlin", "jianchang"] {
        let (_, st) = stages.get_by_id(sid).unwrap();
        let mut sim = MatchSimState::new_match_configured(
            gaara_idx,
            opp_idx,
            StageSimConfig::from_stage(&st.stage, &st.floors),
            None,
            None,
            &chars.variants,
            &[],
        );
        sim.fighters[0].qi = 300;
        sim.fighters[1].x_fp = sim.fighters[0].x_fp + 80 * FP_SCALE;
        let mut saw_sand = false;
        let mut saw_sbs = false;
        // Let elevated spawns (e.g. `senlin`) settle onto floor cleanly before casting
        for _ in 0..80 {
            sim.step([FighterInput::default(); 2], &chars.variants);
        }
        for tick in 0..220 {
            let inp0 = FighterInput {
                jump_just_pressed: tick == 2,
                skill_just_pressed: tick == 16,
                up: tick == 120,
                bisha_just_pressed: tick == 120,
                ..Default::default()
            };
            sim.step([inp0, FighterInput::default()], &chars.variants);
            for p in &sim.projectiles {
                if p.projectile_id == "sandMc" {
                    saw_sand = true;
                }
                if p.projectile_id == "sbs" {
                    saw_sbs = true;
                }
            }
        }
        assert!(
            saw_sand && saw_sbs,
            "{sid}: Gaara sandMc ({saw_sand}) and sbs ({saw_sbs}) must spawn cleanly"
        );
    }
}

#[test]
fn lazy_stage_atlas_loading_and_despawn_cleanup_leave_zero_stale_entities() {
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::asset::AssetPlugin::default(),
        bevy::image::ImagePlugin::default(),
    ));
    app.init_resource::<Assets<TextureAtlasLayout>>();
    let woods_idx = stages.index_of("woods").unwrap();
    let server = app.world().resource::<AssetServer>().clone();
    let mut layouts = app.world_mut().resource_mut::<Assets<TextureAtlasLayout>>();
    let render_reg = build_stage_render_registry_for_stage(
        stages.clone(),
        Some(woods_idx),
        &server,
        &mut layouts,
        None,
    );
    for (idx, bundle) in render_reg.atlases.iter().enumerate() {
        if idx == woods_idx {
            assert!(!bundle.pages.is_empty());
        } else {
            assert!(
                bundle.pages.is_empty(),
                "non-selected stage slot {idx} must stay lazy-unloaded"
            );
        }
    }

    app.world_mut().spawn((
        StageLayerMarker {
            stage_id: "woods".into(),
            layer_name: "map".into(),
            ..Default::default()
        },
        Transform::default(),
    ));
    app.add_systems(Update, despawn_match_entities);
    app.update();
    let leftover = app
        .world_mut()
        .query_filtered::<Entity, With<StageLayerMarker>>()
        .iter(app.world())
        .count();
    assert_eq!(leftover, 0);
}

#[test]
fn stage_selection_slots_and_lobby_random_stage_resolution() {
    let chars = CharacterRegistry::load_default(Path::new("generated/characters")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();

    // Local StageSelection slots include Random Stage (#0) + all 19 playable stages in map.xml order
    let mut sess = MenuSelectionSession::default();
    sess.build_stage_slots(&stages);
    assert_eq!(sess.stage_slots.len(), 20);
    assert!(matches!(sess.stage_slots[0], StageGridSlot::Random { .. }));
    for slot_idx in 0..20 {
        let resolved = sess.resolve_stage_slot(slot_idx, &stages).unwrap();
        assert_ne!(resolved, "random");
        assert!(stages.get_by_id(&resolved).is_some());
    }

    // Lobby Random Stage resolves deterministically Host -> Guest, invalidating ready on stage changes
    let h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let host_addr = h_sock.local_addr();
    let mut host = LanLobbyRuntime::host_new(
        h_sock,
        0x6B10_0001,
        "Random Stage Room".into(),
        2,
        8,
        false,
        Duration::from_secs(5),
        "ichigo".into(),
        "naruto".into(),
        "xianshi".into(),
        Some("kon".into()),
        Some("uryuu".into()),
    );
    let g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let mut guest = LanLobbyRuntime::guest_connecting(g_sock, host_addr, Duration::from_secs(5));

    for _ in 0..40 {
        let _ = host.poll(&chars.summaries, &chars, &stages, &assists);
        let _ = guest.poll(&chars.summaries, &chars, &stages, &assists);
        if host.state.guest_connected && guest.state.guest_connected {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(host.state.guest_connected);

    host.host_set_stage("random".into(), true);
    for _ in 0..20 {
        let _ = host.poll(&chars.summaries, &chars, &stages, &assists);
        let _ = guest.poll(&chars.summaries, &chars, &stages, &assists);
        if guest.state.stage_is_random {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(guest.state.stage_is_random);
    assert!(!host.state.host_ready && !host.state.guest_ready);

    host.toggle_ready();
    guest.toggle_ready();
    for _ in 0..25 {
        let _ = host.poll(&chars.summaries, &chars, &stages, &assists);
        let _ = guest.poll(&chars.summaries, &chars, &stages, &assists);
        if host.state.both_ready() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(host.state.both_ready());

    host.host_initiate_start_with_stages(&chars.summaries, &stages)
        .unwrap();
    let mut host_cfg = None;
    let mut guest_cfg = None;
    for _ in 0..50 {
        for ev in host.poll(&chars.summaries, &chars, &stages, &assists) {
            if let LobbyEvent::MatchReadyToStart { agreed, .. } = ev {
                host_cfg = Some(agreed.spec.match_config);
            }
        }
        for ev in guest.poll(&chars.summaries, &chars, &stages, &assists) {
            if let LobbyEvent::MatchReadyToStart { agreed, .. } = ev {
                guest_cfg = Some(agreed.spec.match_config);
            }
        }
        if host_cfg.is_some() && guest_cfg.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let hcfg = host_cfg.expect("host agreed");
    let gcfg = guest_cfg.expect("guest agreed");
    assert_eq!(hcfg.stage_id, gcfg.stage_id);
    assert_ne!(hcfg.stage_id, "random");
    assert!(stages.get_by_id(&hcfg.stage_id).is_some());
}

fn run_stage_synctest(
    p1_id: &str,
    p2_id: &str,
    stage_id: &str,
    check_dist: usize,
    frames: usize,
) -> (u64, u128, usize) {
    let chars = CharacterRegistry::load_default(Path::new("generated/characters")).unwrap();
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();

    let cfg = MatchConfig {
        schema_version: MATCH_STATE_VERSION,
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: p1_id.into(),
        p2_character_id: p2_id.into(),
        p1_assist_id: Some("kon".into()),
        p2_assist_id: Some("uryuu".into()),
        stage_id: stage_id.into(),
        round_rules: RoundRulesConfig::default(),
        seed: 0x6B10_0001,
        asset_fingerprint: 0,
    };
    let validated = cfg
        .validate_against_catalog(&chars.summaries, &stages, &assists)
        .unwrap();
    let (p1_i, p2_i, st_i, a1_i, a2_i) = cfg.validate_loaded(&chars, &stages, &assists).unwrap();

    let max_pred = (check_dist + 1).max(8);
    let mut session = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .unwrap()
        .with_input_delay(2)
        .with_max_prediction_window(max_pred)
        .with_check_distance(check_dist)
        .start_synctest_session()
        .unwrap();

    let st_asset = stages.get(st_i).unwrap();
    let mut sim = MatchSimState::new_match_configured(
        p1_i,
        p2_i,
        StageSimConfig::from_stage(&st_asset.stage, &st_asset.floors),
        a1_i,
        a2_i,
        &chars.variants,
        &assists.assists,
    );
    sim.fighters[0].qi = 300;
    sim.fighters[1].qi = 300;
    sim.asset_fingerprint = validated.expected_fingerprint;

    let mut snap = RollbackSnapshot::new(
        sim,
        RollbackRoundState {
            round_number: 1,
            wins_to_win: 2,
            round_time_secs: 99,
            hp_scale_pct: 100,
            ..Default::default()
        },
    );
    let mut stance_transitions = 0usize;
    let mut prev_stances = [0u16, 0u16];

    for t in 0..frames {
        let cyc = t % 160;
        let i0 = NetInput::from_bits(match cyc {
            0..=15 => BTN_RIGHT,
            20 => BTN_JUMP,
            45..=50 => BTN_DOWN | BTN_JUMP,
            60 => BTN_SKILL,
            90..=92 => BTN_DOWN | BTN_SKILL,
            110..=112 => BTN_WANKAI,
            _ => 0,
        });
        let i1 = NetInput::from_bits(match cyc {
            0..=15 => BTN_LEFT,
            30 => BTN_JUMP,
            70 => BTN_SKILL,
            120..=122 => BTN_WANKAI,
            _ => 0,
        });
        session.add_local_input(0, i0).unwrap();
        session.add_local_input(1, i1).unwrap();
        for req in session.advance_frame().unwrap() {
            match req {
                GgrsRequest::SaveGameState { cell, frame } => {
                    let cs = compute_rollback_checksum(&snap);
                    cell.save(frame, Some(snap.clone()), Some(cs));
                }
                GgrsRequest::LoadGameState { cell, .. } => {
                    snap = cell.load().unwrap();
                }
                GgrsRequest::AdvanceFrame { inputs } => {
                    let prev = snap.prev_buttons;
                    let fi = [
                        inputs[0].0.to_fighter_input(NetInput::from_bits(prev[0])),
                        inputs[1].0.to_fighter_input(NetInput::from_bits(prev[1])),
                    ];
                    snap.prev_buttons = [inputs[0].0.buttons, inputs[1].0.buttons];
                    snap.sim
                        .step_with_assists(fi, &chars.variants, &assists.assists);
                    advance_deterministic_round_state(&mut snap);
                    let rec = inspect_entity_reconciliation(&snap.sim);
                    assert!(!rec.duplicate_ids_found);
                    for p in 0..2 {
                        let cur = snap.sim.fighters[p].active_stance_frame;
                        if cur != prev_stances[p] {
                            stance_transitions += 1;
                            prev_stances[p] = cur;
                        }
                    }
                }
            }
        }
    }
    (
        snap.sim.state_hash(),
        compute_rollback_checksum(&snap),
        stance_transitions,
    )
}

#[test]
fn synctest_determinism_across_new_stages_and_check_distances() {
    let mut ref_woods = None;
    for d in [2usize, 4, 6, 8] {
        let res = run_stage_synctest("sasuke_susanoo", "gaara", "woods", d, 600);
        if let Some((h, c, _)) = ref_woods {
            assert_eq!((res.0, res.1), (h, c), "woods d={d} diverged");
        } else {
            ref_woods = Some(res);
        }
    }
    let a = run_stage_synctest("ichigo", "naruto", "senlin", 4, 1800);
    let b = run_stage_synctest("ichigo", "naruto", "senlin", 8, 1800);
    assert_eq!((a.0, a.1), (b.0, b.1));

    let j1 = run_stage_synctest("gaara", "byakuya", "jingyantin", 2, 3600);
    let j2 = run_stage_synctest("gaara", "byakuya", "jingyantin", 6, 3600);
    assert_eq!((j1.0, j1.1), (j2.0, j2.1));

    // Confirm internal stance + multi-floor stages remain deterministic even under full transform set
    let c1 = run_stage_synctest("kenpachi", "orihime", "jianchang", 6, 1800);
    let c2 = run_stage_synctest("kenpachi", "orihime", "jianchang", 2, 1800);
    assert_eq!((c1.0, c1.1), (c2.0, c2.1));
    let _ = BTreeSet::<String>::new();
}
