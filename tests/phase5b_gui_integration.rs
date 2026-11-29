//! Phase 5B-2 Bevy LAN GUI integration tests:
//! non-blocking handshake, ECS schedule validation, local input ownership,
//! rollback with active projectiles/assists, audio/outcome reconciliation, and cleanup.

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bvn_native::app_state::{AppState, MatchLoadingState};
use bvn_native::assist::AssistRegistry;
use bvn_native::audio::{AudioConfigResource, AudioEventDeduplicator};
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{GameModeKind, MatchConfig, SettingsConfig};
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::diagnostics::RollbackOverlayStats;
use bvn_native::netcode::handshake::{
    GuestHandshakeMachine, HostHandshakeMachine, LanHandshakeSpec,
};
use bvn_native::netcode::input::{NetInput, BTN_ASSIST, BTN_ATTACK, BTN_RIGHT, BTN_SKILL};
use bvn_native::netcode::lan_gui::{
    cleanup_lan_on_main_menu, sample_local_lan_net_input, setup_lan_connecting,
    setup_lan_disconnected, setup_lan_in_match, step_lan_fixed_simulation,
    sync_overlay_from_lan_driver, update_lan_connecting, update_lan_disconnected,
    update_lan_status_and_pause_overlay, LanDisconnectReason, LanGuiModeConfig,
    LanHandshakeRuntime, LanSessionRuntime,
};
use bvn_native::netcode::lan_session::{build_lan_p2p_session, LanP2pDriver, LanPlayerRole};
use bvn_native::netcode::presentation::{
    inspect_entity_reconciliation, AudioRollbackPolicy, RollbackAudioReconciler,
};
use bvn_native::netcode::rollback::{RollbackRoundState, TaggedAudioEvent};
use bvn_native::netcode::session::run_synctest_scenario;
use bvn_native::netcode::udp_transport::LanUdpSocket;
use bvn_native::simulation::{
    AudioCueEvent, AudioCueKind, MatchPhase, MatchSimState, StageSimConfig,
};
use bvn_native::stage::StageRegistry;
use std::path::Path;
use std::time::Duration;

fn load_real_registries() -> (CharacterRegistry, AssistRegistry, StageRegistry) {
    let chars = CharacterRegistry::load_default(Path::new("generated/characters"))
        .expect("load characters");
    let assists =
        AssistRegistry::load_default(Path::new("generated/assists")).expect("load assists");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("load stages");
    (chars, assists, stages)
}

#[test]
fn nonblocking_handshake_and_match_loading_prepare() {
    let (chars, assists, stages) = load_real_registries();
    let mut cfg = MatchConfig {
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: "ichigo".to_string(),
        p2_character_id: "naruto".to_string(),
        p1_assist_id: Some("kon".to_string()),
        p2_assist_id: Some("uryuu".to_string()),
        stage_id: stages.stages[0].stage.id.clone(),
        ..MatchConfig::default()
    };
    let validated = cfg
        .validate_against_catalog(&chars.summaries, &stages, &assists)
        .expect("valid catalog");
    cfg.asset_fingerprint = validated.expected_fingerprint;

    let tuning = RollbackTuningConfig::default();
    let spec = LanHandshakeSpec::new(cfg.clone(), &tuning, validated.expected_fingerprint, 7701);

    let mut h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let mut g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let h_addr = h_sock.local_addr();

    let mut host_m = HostHandshakeMachine::new(spec, Duration::from_secs(2));
    let mut guest_m = GuestHandshakeMachine::new(h_addr, 0, Duration::from_secs(2));

    let mut h_agreed = None;
    let mut g_agreed = None;
    for _ in 0..100 {
        if h_agreed.is_none() {
            h_agreed = host_m.poll_step(&mut h_sock).expect("host poll");
        }
        if g_agreed.is_none() {
            g_agreed = guest_m
                .poll_step(&mut g_sock, &chars, &stages, &assists)
                .expect("guest poll");
        }
        if h_agreed.is_some() && g_agreed.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    let h_agreed = h_agreed.expect("host agreed");
    let g_agreed = g_agreed.expect("guest agreed");
    assert_eq!(h_agreed.session_id, 7701);
    assert_eq!(g_agreed.session_id, 7701);

    let mut loading = MatchLoadingState::default();
    loading
        .prepare_for_config(&g_agreed.spec.match_config, &chars.summaries)
        .expect("guest MatchLoading prepares all variants & assists");
    assert!(!loading.steps.is_empty());
}

#[test]
fn local_lan_keyboard_input_respects_focus_and_overlay() {
    let settings = SettingsConfig::default();
    let mut keys = ButtonInput::<KeyCode>::default();
    keys.press(settings.p1_bindings.right);
    keys.press(settings.p1_bindings.attack);

    let active = sample_local_lan_net_input(&keys, &settings, true, false);
    assert!(active.is_held(BTN_RIGHT));
    assert!(active.is_held(BTN_ATTACK));

    // Unfocused window must yield neutral NetInput
    let unfocused = sample_local_lan_net_input(&keys, &settings, false, false);
    assert_eq!(unfocused, NetInput::default());

    // Local pause overlay open must yield neutral NetInput
    let paused = sample_local_lan_net_input(&keys, &settings, true, true);
    assert_eq!(paused, NetInput::default());

    assert_eq!(LanPlayerRole::Host.local_handle(), 0);
    assert_eq!(LanPlayerRole::Guest.local_handle(), 1);
}

#[test]
fn rollback_with_active_projectiles_and_assists_has_no_duplicate_entities() {
    let (chars, assists, stages) = load_real_registries();
    let p1 = chars
        .variants
        .iter()
        .position(|v| v.character.id == "ichigo")
        .unwrap();
    let p2 = chars
        .variants
        .iter()
        .position(|v| v.character.id == "naruto")
        .unwrap();
    let p1_a = assists.assists.iter().position(|a| a.assist.id == "kon");
    let p2_a = assists.assists.iter().position(|a| a.assist.id == "uryuu");
    let stage_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);
    let sim = MatchSimState::new_match_configured(
        p1,
        p2,
        stage_cfg,
        p1_a,
        p2_a,
        &chars.variants,
        &assists.assists,
    );

    // Scripted inputs that spawn projectiles (BTN_SKILL) and assists (BTN_ASSIST)
    let mut inputs = Vec::with_capacity(180);
    for t in 0..180usize {
        let mut b1 = 0u16;
        let mut b2 = 0u16;
        if t % 30 < 4 {
            b1 |= BTN_SKILL;
        }
        if (10..14).contains(&t) {
            b1 |= BTN_ASSIST;
        }
        if (20..24).contains(&t) {
            b2 |= BTN_SKILL | BTN_ASSIST;
        }
        inputs.push([NetInput::from_bits(b1), NetInput::from_bits(b2)]);
    }

    let rep_d2 = run_synctest_scenario(
        sim.clone(),
        RollbackRoundState::default(),
        &RollbackTuningConfig::synctest(2).with_input_delay(2),
        &inputs,
        &chars.variants,
        &assists.assists,
    )
    .expect("synctest d=2");
    let rep_d6 = run_synctest_scenario(
        sim,
        RollbackRoundState::default(),
        &RollbackTuningConfig::synctest(6).with_input_delay(2),
        &inputs,
        &chars.variants,
        &assists.assists,
    )
    .expect("synctest d=6");

    assert!(rep_d6.rollback_count > 0);
    assert!(!rep_d2.entity_report.duplicate_ids_found);
    assert!(!rep_d6.entity_report.duplicate_ids_found);
    assert_eq!(rep_d2.final_sim_hash, rep_d6.final_sim_hash);
}

#[test]
fn audio_reconciler_and_overlay_sync_work_with_lan_driver() {
    let mut reconciler =
        RollbackAudioReconciler::new(AudioRollbackPolicy::PredictWithResimSuppression);
    let ev = AudioCueEvent {
        tick: 12,
        seq: 0,
        fighter_id: 0,
        kind: AudioCueKind::HitImpact,
        swf_sound_id: None,
        sound_key: "hit".into(),
    };
    assert_eq!(
        reconciler
            .collect_audible_events(
                &[TaggedAudioEvent {
                    frame: 12,
                    is_resimulation: false,
                    event: ev.clone(),
                }],
                10
            )
            .len(),
        1
    );
    assert_eq!(
        reconciler
            .collect_audible_events(
                &[TaggedAudioEvent {
                    frame: 12,
                    is_resimulation: true,
                    event: ev,
                }],
                12
            )
            .len(),
        0
    );

    let sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let peer: std::net::SocketAddr = "127.0.0.1:65430".parse().unwrap();
    let tuning = RollbackTuningConfig::default();
    let session = build_lan_p2p_session(
        LanPlayerRole::Host,
        peer,
        sock,
        &tuning,
        Duration::from_secs(2),
    )
    .unwrap();
    let sim = MatchSimState::new_match(0, 1);
    assert!(!inspect_entity_reconciliation(&sim).duplicate_ids_found);
    assert_eq!(sim.phase, MatchPhase::Fighting);

    let mut driver = LanP2pDriver::new(
        session,
        sim,
        RollbackRoundState::default(),
        LanPlayerRole::Host,
        tuning,
    );
    driver.poll_network_and_events();
    let mut stats = RollbackOverlayStats::default();
    sync_overlay_from_lan_driver(&mut stats, &driver);
    assert!(stats.active);
    assert_eq!(stats.local_handle, Some(0));
    assert_eq!(stats.ping_display, "N/A");
    assert_eq!(stats.session_state, "Synchronizing");
}

#[test]
fn lan_ecs_systems_and_cleanup_pass_bevy_schedule_validation() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin))
        .init_state::<AppState>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<SettingsConfig>()
        .init_resource::<AudioConfigResource>()
        .init_resource::<AudioEventDeduplicator>()
        .init_resource::<RollbackOverlayStats>()
        .insert_resource(LanGuiModeConfig {
            role: LanPlayerRole::Host,
            bind_addr: "127.0.0.1:0".to_string(),
            peer_addr: None,
            tuning: RollbackTuningConfig::default(),
            timeout: Duration::from_secs(1),
            p1: "ichigo".into(),
            p2: "naruto".into(),
            stage: "shuangji".into(),
            p1_assist: None,
            p2_assist: None,
        })
        .insert_resource(LanDisconnectReason("test".into()))
        .add_systems(OnEnter(AppState::MainMenu), cleanup_lan_on_main_menu)
        .add_systems(OnEnter(AppState::LanConnecting), setup_lan_connecting)
        .add_systems(
            Update,
            update_lan_connecting.run_if(in_state(AppState::LanConnecting)),
        )
        .add_systems(OnEnter(AppState::LanDisconnected), setup_lan_disconnected)
        .add_systems(
            Update,
            update_lan_disconnected.run_if(in_state(AppState::LanDisconnected)),
        )
        .add_systems(OnEnter(AppState::InMatch), setup_lan_in_match)
        .add_systems(
            FixedUpdate,
            step_lan_fixed_simulation
                .run_if(in_state(AppState::InMatch))
                .run_if(resource_exists::<LanSessionRuntime>),
        )
        .add_systems(
            Update,
            update_lan_status_and_pause_overlay
                .run_if(in_state(AppState::InMatch))
                .run_if(resource_exists::<LanSessionRuntime>),
        );

    // Run one update to validate all system schedules and cleanup on MainMenu
    app.update();
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::MainMenu);
    app.update();
    app.update();

    assert!(app.world().get_resource::<LanSessionRuntime>().is_none());
    assert!(app.world().get_resource::<LanHandshakeRuntime>().is_none());
    assert!(app.world().get_resource::<LanDisconnectReason>().is_none());
    assert!(!app.world().resource::<RollbackOverlayStats>().active);
}
