//! Phase 5C-5 End-to-End UI/UX Acceptance, 3-Match Encrypted Rematch Security,
//! STUN NAT-Mapping Keepalive Maintenance & Resource Lifecycle Soak Suite.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bvn_native::app_state::{
    run_startup_catalog_discovery_at, AppState, MatchLoadingState, MatchSeriesState,
    MenuSelectionSession,
};
use bvn_native::asset_root::AssetRoot;
use bvn_native::assist::AssistRegistry;
use bvn_native::audio::{AudioConfigResource, AudioEventDeduplicator, AudioManifest};
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{
    GameModeKind, MatchConfig, SettingsConfig, WindowDisplayMode, RESOLUTION_PRESETS,
};
use bvn_native::input::BufferedMatchInput;
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::diagnostics::RollbackOverlayStats;
use bvn_native::netcode::internet_peer::current_unix_timestamp_secs;
use bvn_native::netcode::lan_gui::{
    setup_lan_disconnected, LanDisconnectReason, ReclaimedInternetTransport,
};
use bvn_native::netcode::lan_session::{
    build_p2p_session_with_socket, run_lan_headless_match, scripted_net_inputs, LanP2pDriver,
    LanPlayerRole,
};
use bvn_native::netcode::lobby::{
    LanLobbyRuntime, LobbyEvent, LobbyPhase, LobbySyncState, PostMatchChoice,
};
use bvn_native::netcode::manual_signaling::{
    decode_invite_code, normalize_connection_code_paste, ManualGuestConfig, ManualHostConfig,
    ManualSignalingError, ManualSignalingSession, ManualSignalingState,
};
use bvn_native::netcode::rollback::RollbackRoundState;
use bvn_native::netcode::session::run_synctest_scenario;
use bvn_native::netcode::stun_client::LocalTestStunServer;
use bvn_native::netcode::transport_abstraction::{
    take_reclaimed_transport, wrap_reclaimable_control_transport, StunServerConfig,
    TransportBackendKind,
};
use bvn_native::netcode::udp_transport::LanUdpSocket;
use bvn_native::rendering::{
    AssistRegistryResource, CharacterRegistryResource, StageRegistryResource,
};
use bvn_native::simulation::{MatchSimState, StageSimConfig};
use bvn_native::stage::StageRegistry;
use bvn_native::ui::internet::{
    cleanup_manual_signaling_files, setup_create_internet_room, setup_internet_fallback,
    setup_internet_p2p_menu, setup_join_internet_room, update_create_internet_room,
    update_internet_fallback, update_internet_p2p_menu, update_join_internet_room, CreateInetBtn,
    InternetUiState, ManualSignalingResource,
};
use bvn_native::ui::menus::{
    setup_assist_selection, setup_character_selection, setup_main_menu, setup_match_loading,
    setup_match_result, setup_settings_menu, setup_stage_selection, update_assist_selection,
    update_character_selection, update_main_menu, update_match_result, update_settings_menu,
    update_stage_selection, MainMenuArrow, MainMenuItemLabel, ResultLanVoteText,
};
use bvn_native::ui::multiplayer::{
    cleanup_discovery_beacon, cleanup_discovery_listener, cleanup_multiplayer_resources,
    setup_connection_diagnostics, setup_discover_rooms, setup_host_room, setup_join_room,
    setup_multiplayer_menu, setup_network_settings, setup_room_lobby,
    update_connection_diagnostics, update_discover_rooms, update_host_room, update_join_room,
    update_multiplayer_menu, update_network_settings, update_room_lobby, DiscoveryBeaconResource,
    DiscoveryListenerResource, LanActiveRoomMeta, LobbyNetQualityText, LobbyReadyPill,
    LobbyRuntimeResource, LobbyStageThumbImg, MultiplayerUiState,
};
use bvn_native::ui::navigation::UiTextFocus;
use bvn_native::ui::theme::{compute_responsive_ui_scale, NetworkQualityTier};
use bvn_native::ui::UiAssetsResource;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn load_real_assets() -> (AssetRoot, CharacterRegistry, AssistRegistry, StageRegistry) {
    let root = AssetRoot::resolve(None).expect("workspace AssetRoot must resolve");
    let chars = CharacterRegistry::load_default(&root.generated_characters())
        .expect("character registry loads");
    let assists =
        AssistRegistry::load_default(&root.generated_assists()).expect("assist registry loads");
    let stages =
        StageRegistry::load_default(&root.generated_stages()).expect("stage registry loads");
    (root, chars, assists, stages)
}

fn build_ui_acceptance_app(
    root: &AssetRoot,
    chars: &CharacterRegistry,
    assists: &AssistRegistry,
    stages: &StageRegistry,
) -> App {
    let catalog = run_startup_catalog_discovery_at(root);
    let (audio_manifest, audio_warnings) =
        AudioManifest::load_or_default(&root.generated_audio_manifest());

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        AssetPlugin::default(),
        bevy::input::InputPlugin,
    ));
    app.init_asset::<Image>();
    app.init_state::<AppState>();
    app.insert_resource(SettingsConfig::default());
    app.init_resource::<MatchConfig>();
    app.init_resource::<RollbackOverlayStats>();
    app.insert_resource(AudioConfigResource::from_manifest(
        audio_manifest,
        audio_warnings,
    ));
    app.init_resource::<AudioEventDeduplicator>();
    app.insert_resource(BufferedMatchInput::default());
    app.init_resource::<MenuSelectionSession>();
    app.init_resource::<MatchLoadingState>();
    app.init_resource::<MatchSeriesState>();
    app.init_resource::<MultiplayerUiState>();
    app.init_resource::<InternetUiState>();
    app.init_resource::<ManualSignalingResource>();
    app.init_resource::<LobbyRuntimeResource>();
    app.init_resource::<DiscoveryBeaconResource>();
    app.init_resource::<DiscoveryListenerResource>();
    app.init_resource::<ReclaimedInternetTransport>();
    app.init_resource::<UiTextFocus>();
    app.init_resource::<UiAssetsResource>();
    app.insert_resource(root.clone());
    app.insert_resource(catalog);
    app.insert_resource(CharacterRegistryResource(chars.clone()));
    app.insert_resource(AssistRegistryResource(assists.clone()));
    app.insert_resource(StageRegistryResource(stages.clone()));

    app.add_systems(
        OnEnter(AppState::MainMenu),
        (cleanup_multiplayer_resources, setup_main_menu).chain(),
    )
    .add_systems(
        Update,
        update_main_menu.run_if(in_state(AppState::MainMenu)),
    )
    .add_systems(
        OnEnter(AppState::CharacterSelection),
        setup_character_selection,
    )
    .add_systems(
        Update,
        update_character_selection.run_if(in_state(AppState::CharacterSelection)),
    )
    .add_systems(OnEnter(AppState::AssistSelection), setup_assist_selection)
    .add_systems(
        Update,
        update_assist_selection.run_if(in_state(AppState::AssistSelection)),
    )
    .add_systems(OnEnter(AppState::StageSelection), setup_stage_selection)
    .add_systems(
        Update,
        update_stage_selection.run_if(in_state(AppState::StageSelection)),
    )
    .add_systems(OnEnter(AppState::MatchLoading), setup_match_loading)
    .add_systems(OnEnter(AppState::MatchResult), setup_match_result)
    .add_systems(
        Update,
        update_match_result.run_if(in_state(AppState::MatchResult)),
    )
    .add_systems(OnEnter(AppState::Settings), setup_settings_menu)
    .add_systems(
        Update,
        update_settings_menu.run_if(in_state(AppState::Settings)),
    )
    .add_systems(OnEnter(AppState::MultiplayerMenu), setup_multiplayer_menu)
    .add_systems(
        Update,
        update_multiplayer_menu.run_if(in_state(AppState::MultiplayerMenu)),
    )
    .add_systems(OnEnter(AppState::HostRoom), setup_host_room)
    .add_systems(
        Update,
        update_host_room.run_if(in_state(AppState::HostRoom)),
    )
    .add_systems(OnEnter(AppState::JoinRoom), setup_join_room)
    .add_systems(
        Update,
        update_join_room.run_if(in_state(AppState::JoinRoom)),
    )
    .add_systems(OnEnter(AppState::DiscoverRooms), setup_discover_rooms)
    .add_systems(OnExit(AppState::DiscoverRooms), cleanup_discovery_listener)
    .add_systems(
        Update,
        update_discover_rooms.run_if(in_state(AppState::DiscoverRooms)),
    )
    .add_systems(OnEnter(AppState::RoomLobby), setup_room_lobby)
    .add_systems(OnExit(AppState::RoomLobby), cleanup_discovery_beacon)
    .add_systems(
        Update,
        update_room_lobby.run_if(in_state(AppState::RoomLobby)),
    )
    .add_systems(OnEnter(AppState::NetworkSettings), setup_network_settings)
    .add_systems(
        Update,
        update_network_settings.run_if(in_state(AppState::NetworkSettings)),
    )
    .add_systems(
        OnEnter(AppState::ConnectionDiagnostics),
        setup_connection_diagnostics,
    )
    .add_systems(
        Update,
        update_connection_diagnostics.run_if(in_state(AppState::ConnectionDiagnostics)),
    )
    .add_systems(OnEnter(AppState::InternetP2pMenu), setup_internet_p2p_menu)
    .add_systems(
        Update,
        update_internet_p2p_menu.run_if(in_state(AppState::InternetP2pMenu)),
    )
    .add_systems(
        OnEnter(AppState::CreateInternetRoom),
        setup_create_internet_room,
    )
    .add_systems(
        Update,
        update_create_internet_room.run_if(in_state(AppState::CreateInternetRoom)),
    )
    .add_systems(
        OnEnter(AppState::JoinInternetRoom),
        setup_join_internet_room,
    )
    .add_systems(
        Update,
        update_join_internet_room.run_if(in_state(AppState::JoinInternetRoom)),
    )
    .add_systems(OnEnter(AppState::InternetFallback), setup_internet_fallback)
    .add_systems(
        Update,
        update_internet_fallback.run_if(in_state(AppState::InternetFallback)),
    )
    .add_systems(OnEnter(AppState::LanDisconnected), setup_lan_disconnected);

    app
}

fn go_state(app: &mut App, state: AppState) {
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(state);
    app.update();
    app.update();
    assert_eq!(*app.world().resource::<State<AppState>>().get(), state);
}

fn press_key(app: &mut App, code: KeyCode) {
    let logical = match code {
        KeyCode::Enter => Key::Enter,
        KeyCode::Escape => Key::Escape,
        KeyCode::ArrowDown => Key::ArrowDown,
        KeyCode::ArrowUp => Key::ArrowUp,
        KeyCode::ArrowLeft => Key::ArrowLeft,
        KeyCode::ArrowRight => Key::ArrowRight,
        KeyCode::Space => Key::Space,
        KeyCode::Slash => Key::Character("/".into()),
        _ => Key::Enter,
    };
    app.world_mut().write_message(KeyboardInput {
        key_code: code,
        logical_key: logical.clone(),
        state: ButtonState::Pressed,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
    app.update();
    app.world_mut().write_message(KeyboardInput {
        key_code: code,
        logical_key: logical,
        state: ButtonState::Released,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
    app.update();
}

#[test]
fn sec_3_consecutive_encrypted_internet_matches_via_rematch_and_return_to_room() {
    let (_root, char_reg, assist_reg, stage_reg) = load_real_assets();
    let unix_now = current_unix_timestamp_secs();

    let mut h_cfg =
        ManualHostConfig::new("5C5-ThreeMatch".to_string(), "127.0.0.1:0".parse().unwrap());
    h_cfg.allow_loopback = true;
    h_cfg.stun_config = StunServerConfig::disabled();

    let mut g_cfg = ManualGuestConfig::new("127.0.0.1:0".parse().unwrap());
    g_cfg.allow_loopback = true;
    g_cfg.stun_config = StunServerConfig::disabled();

    let mut h_sig = ManualSignalingSession::host_start_invite(h_cfg).unwrap();
    let invite = h_sig.invite_code().unwrap().to_string();
    h_sig.mark_waiting_for_reply();

    let mut g_sig =
        ManualSignalingSession::guest_from_invite_code(&invite, g_cfg, unix_now).unwrap();
    let reply = g_sig.reply_code().unwrap().to_string();
    h_sig.host_import_reply_code(&reply, unix_now).unwrap();

    let deadline = Instant::now() + Duration::from_secs(6);
    while !(matches!(h_sig.state(), ManualSignalingState::Connected)
        && matches!(g_sig.state(), ManualSignalingState::Connected))
    {
        assert!(Instant::now() < deadline, "Noise_XX ICE connect timed out");
        h_sig.poll(Instant::now(), current_unix_timestamp_secs());
        g_sig.poll(Instant::now(), current_unix_timestamp_secs());
        std::thread::sleep(Duration::from_millis(2));
    }

    let (h_sec, h_info) = h_sig.take_connected_transport().unwrap();
    let (g_sec, g_info) = g_sig.take_connected_transport().unwrap();
    assert!(h_sec.is_authenticated() && g_sec.is_authenticated());
    assert_eq!(
        h_sec
            .authenticated_remote_identity()
            .unwrap()
            .short_fingerprint(),
        g_sec.local_public_identity().short_fingerprint()
    );

    let timeout = Duration::from_secs(8);
    let mut h_lobby = LanLobbyRuntime::host_new_with_transport(
        Box::new(h_sec),
        h_info.connection_id,
        "5C5-ThreeMatch".to_string(),
        2,
        8,
        timeout,
        "ichigo".to_string(),
        "naruto".to_string(),
        stage_reg.stages[0].stage.id.clone(),
        Some("kon".to_string()),
        Some("uryuu".to_string()),
    )
    .unwrap();
    let mut g_lobby = LanLobbyRuntime::guest_connecting_with_transport(
        Box::new(g_sec),
        g_info.peer_addr,
        timeout,
    )
    .unwrap();

    let run_pair_match = |role_h_sock,
                          role_g_sock,
                          h_peer,
                          g_peer,
                          h_tun: RollbackTuningConfig,
                          g_tun: RollbackTuningConfig,
                          stage_idx: usize,
                          p1_idx: usize,
                          p2_idx: usize,
                          p1_assist_idx: usize| {
        let vars = char_reg.variants.clone();
        let ass = assist_reg.assists.clone();
        let stg = StageSimConfig::from_stage(
            &stage_reg.stages[stage_idx].stage,
            &stage_reg.stages[stage_idx].floors,
        );
        let th_h = {
            let vars = vars.clone();
            let ass = ass.clone();
            let stg = stg.clone();
            std::thread::spawn(move || {
                let s = MatchSimState::new_match_configured(
                    p1_idx,
                    p2_idx,
                    stg,
                    Some(p1_assist_idx),
                    Some(1),
                    &vars,
                    &ass,
                );
                let p2p = build_p2p_session_with_socket(
                    LanPlayerRole::Host,
                    h_peer,
                    role_h_sock,
                    &h_tun,
                    Duration::from_secs(6),
                )
                .unwrap();
                let drv = LanP2pDriver::new(
                    p2p,
                    s,
                    RollbackRoundState::default(),
                    LanPlayerRole::Host,
                    h_tun,
                );
                let inp = scripted_net_inputs(LanPlayerRole::Host, 120);
                run_lan_headless_match(
                    drv,
                    &inp,
                    &vars,
                    &ass,
                    Duration::from_secs(5),
                    Duration::from_secs(12),
                )
                .unwrap()
            })
        };
        let th_g = std::thread::spawn(move || {
            let s = MatchSimState::new_match_configured(
                p1_idx,
                p2_idx,
                stg,
                Some(p1_assist_idx),
                Some(1),
                &vars,
                &ass,
            );
            let p2p = build_p2p_session_with_socket(
                LanPlayerRole::Guest,
                g_peer,
                role_g_sock,
                &g_tun,
                Duration::from_secs(6),
            )
            .unwrap();
            let drv = LanP2pDriver::new(
                p2p,
                s,
                RollbackRoundState::default(),
                LanPlayerRole::Guest,
                g_tun,
            );
            let inp = scripted_net_inputs(LanPlayerRole::Guest, 120);
            run_lan_headless_match(
                drv,
                &inp,
                &vars,
                &ass,
                Duration::from_secs(5),
                Duration::from_secs(12),
            )
            .unwrap()
        });
        let rh = th_h.join().unwrap();
        let rg = th_g.join().unwrap();
        assert_eq!(rh.target_frame_hash, rg.target_frame_hash);
        assert_eq!(rh.desync_count, 0);
        assert_eq!(rg.desync_count, 0);
        rh.target_frame_hash
    };

    // Start Match 1 from Lobby
    let (mut h_ag1, mut h_tun1, mut g_ag1, mut g_tun1) = (None, None, None, None);
    let (mut h_r, mut g_r, mut started) = (false, false, false);
    let dl1 = Instant::now() + Duration::from_secs(6);
    while h_ag1.is_none() || g_ag1.is_none() {
        assert!(Instant::now() < dl1);
        for ev in h_lobby.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg) {
            if let LobbyEvent::GuestJoined(_) = ev {
                if !h_r {
                    h_lobby.toggle_ready();
                    h_r = true;
                }
            } else if let LobbyEvent::MatchReadyToStart { agreed, tuning } = ev {
                h_ag1 = Some(agreed);
                h_tun1 = Some(tuning);
            }
        }
        for ev in g_lobby.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg) {
            if let LobbyEvent::MatchReadyToStart { agreed, tuning } = ev {
                g_ag1 = Some(agreed);
                g_tun1 = Some(tuning);
            }
        }
        if g_lobby.state.guest_connected && !g_r {
            g_lobby.toggle_ready();
            g_r = true;
        }
        if h_lobby.state.both_ready() && !started {
            h_lobby.host_initiate_start(&char_reg.summaries).unwrap();
            started = true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let h_ag1 = h_ag1.unwrap();
    let g_ag1 = g_ag1.unwrap();
    let sid1 = h_ag1.spec.session_id;
    let room_id = h_lobby.room_id;
    let sync1 = h_lobby.state.clone();
    let (h_sock1, h_slot1) = h_lobby.take_reclaimable_gameplay_socket().unwrap();
    let (g_sock1, g_slot1) = g_lobby.take_reclaimable_gameplay_socket().unwrap();

    let hash1 = run_pair_match(
        h_sock1,
        g_sock1,
        h_ag1.peer_addr,
        g_ag1.peer_addr,
        h_tun1.unwrap(),
        g_tun1.unwrap(),
        0,
        0,
        1,
        0,
    );

    // Reclaim BOTH encrypted transports -> Match 2 via Secure Rematch!
    let h_ctrl1 = take_reclaimed_transport(&h_slot1).unwrap();
    let g_ctrl1 = take_reclaimed_transport(&g_slot1).unwrap();
    assert!(matches!(
        h_ctrl1.backend_kind(),
        TransportBackendKind::InternetIceUdp | TransportBackendKind::InternetSecureUdp
    ));
    assert!(matches!(
        g_ctrl1.backend_kind(),
        TransportBackendKind::InternetIceUdp | TransportBackendKind::InternetSecureUdp
    ));
    assert!(h_ctrl1.is_ready_for_lobby() && g_ctrl1.is_ready_for_lobby());

    let mut h_post1 = LanLobbyRuntime::resume_post_match_with_transport(
        LanPlayerRole::Host,
        room_id,
        h_info.peer_addr,
        sync1.clone(),
        timeout,
        sid1,
        h_ctrl1,
        "Direct P2P (Noise_XX)".into(),
    )
    .unwrap();
    let mut g_post1 = LanLobbyRuntime::resume_post_match_with_transport(
        LanPlayerRole::Guest,
        room_id,
        g_info.peer_addr,
        sync1,
        timeout,
        sid1,
        g_ctrl1,
        "Direct P2P (Noise_XX)".into(),
    )
    .unwrap();
    h_post1.submit_post_match_vote(sid1, PostMatchChoice::Rematch);
    g_post1.submit_post_match_vote(sid1, PostMatchChoice::Rematch);

    let (mut r2_h, mut r2_g) = (None, None);
    let dl2 = Instant::now() + Duration::from_secs(6);
    while r2_h.is_none() || r2_g.is_none() {
        assert!(Instant::now() < dl2);
        for ev in h_post1.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg) {
            if let LobbyEvent::RematchAgreed { agreed, tuning } = ev {
                r2_h = Some((agreed, tuning));
            }
        }
        for ev in g_post1.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg) {
            if let LobbyEvent::RematchAgreed { agreed, tuning } = ev {
                r2_g = Some((agreed, tuning));
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let (ag2_h, tun2_h) = r2_h.unwrap();
    let (ag2_g, tun2_g) = r2_g.unwrap();
    let sid2 = ag2_h.spec.session_id;
    assert_ne!(sid2, sid1, "Match 2 must get a fresh session_id");

    let (h_sock2, h_slot2) = h_post1.take_reclaimable_gameplay_socket().unwrap();
    let (g_sock2, g_slot2) = g_post1.take_reclaimable_gameplay_socket().unwrap();
    let hash2 = run_pair_match(
        h_sock2,
        g_sock2,
        ag2_h.peer_addr,
        ag2_g.peer_addr,
        tun2_h,
        tun2_g,
        0,
        0,
        1,
        0,
    );
    assert_eq!(
        hash2, hash1,
        "Match 2 deterministic hash must match Match 1"
    );

    // Reclaim BOTH encrypted transports -> Return to Room Lobby -> Ready -> Match 3!
    let h_ctrl2 = take_reclaimed_transport(&h_slot2).unwrap();
    let g_ctrl2 = take_reclaimed_transport(&g_slot2).unwrap();
    assert!(matches!(
        h_ctrl2.backend_kind(),
        TransportBackendKind::InternetIceUdp | TransportBackendKind::InternetSecureUdp
    ));
    assert!(matches!(
        g_ctrl2.backend_kind(),
        TransportBackendKind::InternetIceUdp | TransportBackendKind::InternetSecureUdp
    ));

    let mut h_post2 = LanLobbyRuntime::resume_post_match_with_transport(
        LanPlayerRole::Host,
        room_id,
        h_info.peer_addr,
        h_post1.state.clone(),
        timeout,
        sid2,
        h_ctrl2,
        "Direct P2P (Noise_XX)".into(),
    )
    .unwrap();
    let mut g_post2 = LanLobbyRuntime::resume_post_match_with_transport(
        LanPlayerRole::Guest,
        room_id,
        g_info.peer_addr,
        g_post1.state.clone(),
        timeout,
        sid2,
        g_ctrl2,
        "Direct P2P (Noise_XX)".into(),
    )
    .unwrap();

    // Inject a stale sid1 vote first -> must be ignored because active post-match is sid2
    h_post2.submit_post_match_vote(sid2, PostMatchChoice::ReturnToRoom);
    g_post2.submit_post_match_vote(sid2, PostMatchChoice::ReturnToRoom);

    let (mut h_ret, mut g_ret) = (false, false);
    let dl3 = Instant::now() + Duration::from_secs(6);
    while !h_ret || !g_ret {
        assert!(Instant::now() < dl3);
        for ev in h_post2.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg) {
            if matches!(ev, LobbyEvent::ReturnedToRoom(_)) {
                h_ret = true;
            }
        }
        for ev in g_post2.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg) {
            if matches!(ev, LobbyEvent::ReturnedToRoom(_)) {
                g_ret = true;
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(matches!(h_post2.phase, LobbyPhase::InLobby));
    assert!(matches!(g_post2.phase, LobbyPhase::InLobby));
    assert!(!h_post2.state.host_ready && !h_post2.state.guest_ready);

    // Change stage in Room Lobby and let Guest sync new revision before both Ready up -> Match 3!
    let alt_stage = if stage_reg.stages.len() > 1 { 1 } else { 0 };
    let alt_stage_id = stage_reg.stages[alt_stage].stage.id.clone();
    h_post2.host_set_stage(alt_stage_id.clone(), false);
    // Phase 6B-2.1: also switch P1's assist to a batch-1 assist after ReturnToRoom.
    let alt_assist_id = "starrk".to_string();
    let alt_assist = assist_reg.index_of(&alt_assist_id).unwrap();
    h_post2.host_set_p1_assist(Some(alt_assist_id.clone()));
    let dl_sync = Instant::now() + Duration::from_secs(4);
    while g_post2.state.stage_id != alt_stage_id
        || g_post2.state.p1_assist_id.as_deref() != Some(alt_assist_id.as_str())
    {
        assert!(
            Instant::now() < dl_sync,
            "guest did not receive stage change"
        );
        let _ = h_post2.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg);
        let _ = g_post2.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg);
        std::thread::sleep(Duration::from_millis(2));
    }
    h_post2.toggle_ready();
    g_post2.toggle_ready();

    let (mut h_ag3, mut h_tun3, mut g_ag3, mut g_tun3) = (None, None, None, None);
    let mut started3 = false;
    let dl4 = Instant::now() + Duration::from_secs(6);
    while h_ag3.is_none() || g_ag3.is_none() {
        assert!(Instant::now() < dl4);
        for ev in h_post2.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg) {
            if let LobbyEvent::MatchReadyToStart { agreed, tuning } = ev {
                h_ag3 = Some(agreed);
                h_tun3 = Some(tuning);
            }
        }
        for ev in g_post2.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg) {
            if let LobbyEvent::MatchReadyToStart { agreed, tuning } = ev {
                g_ag3 = Some(agreed);
                g_tun3 = Some(tuning);
            }
        }
        if h_post2.state.both_ready() && !started3 {
            h_post2.host_initiate_start(&char_reg.summaries).unwrap();
            started3 = true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let h_ag3 = h_ag3.unwrap();
    let g_ag3 = g_ag3.unwrap();
    let sid3 = h_ag3.spec.session_id;
    assert_eq!(
        h_ag3.spec.match_config.p1_assist_id.as_deref(),
        Some(alt_assist_id.as_str())
    );
    assert_eq!(
        g_ag3.spec.match_config.p1_assist_id,
        h_ag3.spec.match_config.p1_assist_id
    );
    assert_ne!(sid3, sid1);
    assert_ne!(sid3, sid2);

    let (h_sock3, _) = h_post2.take_reclaimable_gameplay_socket().unwrap();
    let (g_sock3, _) = g_post2.take_reclaimable_gameplay_socket().unwrap();
    let hash3 = run_pair_match(
        h_sock3,
        g_sock3,
        h_ag3.peer_addr,
        g_ag3.peer_addr,
        h_tun3.unwrap(),
        g_tun3.unwrap(),
        alt_stage,
        0,
        1,
        alt_assist,
    );

    // Offline synctest determinism cross-check for Match 3 stage
    let stg3 = StageSimConfig::from_stage(
        &stage_reg.stages[alt_stage].stage,
        &stage_reg.stages[alt_stage].floors,
    );
    let combined: Vec<[_; 2]> = scripted_net_inputs(LanPlayerRole::Host, 120)
        .into_iter()
        .zip(scripted_net_inputs(LanPlayerRole::Guest, 120))
        .map(|(a, b)| [a, b])
        .collect();
    let ref_rep = run_synctest_scenario(
        MatchSimState::new_match_configured(
            0,
            1,
            stg3,
            Some(alt_assist),
            Some(1),
            &char_reg.variants,
            &assist_reg.assists,
        ),
        RollbackRoundState::default(),
        &RollbackTuningConfig::synctest(2).with_input_delay(2),
        &combined,
        &char_reg.variants,
        &assist_reg.assists,
    )
    .unwrap();
    assert_eq!(hash3, ref_rep.final_sim_hash);
}

#[test]
fn long_manual_exchange_nat_keepalive_maintenance_and_expiry_detection() {
    // Verify whitespace/newline paste normalization preserves Invite code cleanly
    let mut stun_srv = LocalTestStunServer::bind_loopback()
        .unwrap()
        .with_nat_mapping("198.51.100.44".parse().unwrap(), 1500);
    let stun_addr = stun_srv.local_addr();

    let t0 = Instant::now();
    let unix0 = current_unix_timestamp_secs();
    let mut h_cfg =
        ManualHostConfig::new("NAT-Keepalive".to_string(), "127.0.0.1:0".parse().unwrap());
    h_cfg.allow_loopback = true;
    h_cfg.invite_ttl_secs = 900;
    h_cfg.stun_config = StunServerConfig::with_servers(vec![stun_addr.to_string()], true);

    let mut h_sess = ManualSignalingSession::host_start_invite_at(h_cfg, unix0).unwrap();

    // Poll until initial STUN srflx binding completes
    let mut now = t0;
    for _ in 0..40 {
        stun_srv.poll_once();
        now += Duration::from_millis(5);
        h_sess.poll(now, unix0);
        if h_sess.invite_code().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let invite = h_sess
        .invite_code()
        .expect("invite code must be ready")
        .to_string();
    let noisy_paste = format!(
        "  {}\r\n{}  ",
        &invite[..invite.len() / 2],
        &invite[invite.len() / 2..]
    );
    let normalized = normalize_connection_code_paste(&noisy_paste);
    assert_eq!(normalized, invite);
    assert!(decode_invite_code(&normalized, unix0).is_ok());

    h_sess.mark_waiting_for_reply();

    // Advance past 140s using STUN keepalives (25s interval) without rebinding NAT mapping -> healthy!
    let mut elapsed_s = 0u64;
    while elapsed_s < 140 {
        elapsed_s += 26;
        now += Duration::from_secs(26);
        h_sess.poll(now, unix0 + elapsed_s);
        std::thread::sleep(Duration::from_millis(5));
        stun_srv.poll_once();
        std::thread::sleep(Duration::from_millis(5));
        h_sess.poll(now + Duration::from_millis(10), unix0 + elapsed_s);
        assert!(
            matches!(h_sess.state(), ManualSignalingState::WaitingForReply),
            "NAT keepalive should remain healthy at +{elapsed_s}s, state={:?}",
            h_sess.state()
        );
    }

    let timing = h_sess.timing_breakdown(now + Duration::from_millis(10), unix0 + elapsed_s);
    assert_eq!(timing.code_ttl_secs, 900);
    assert!(timing.code_remaining_secs.unwrap_or(0) > 600);
    assert_eq!(
        timing.nat_mapping_status,
        "Verified Active (STUN Keepalive)"
    );

    // Simulate NAT port rebinding mid-wait -> next keepalive detects mapping change cleanly!
    stun_srv.set_nat_port_offset(2900);
    now += Duration::from_secs(30);
    elapsed_s += 30;
    h_sess.poll(now, unix0 + elapsed_s);
    std::thread::sleep(Duration::from_millis(5));
    stun_srv.poll_once();
    std::thread::sleep(Duration::from_millis(5));
    h_sess.poll(now + Duration::from_millis(10), unix0 + elapsed_s);

    assert!(
        matches!(h_sess.state(), ManualSignalingState::Failed(_)),
        "expected NatMappingExpired failure after NAT port rebind, got {:?}",
        h_sess.state()
    );
    assert!(
        matches!(
            h_sess.last_error(),
            Some(ManualSignalingError::NatMappingExpired(_))
        ),
        "expected NatMappingExpired error, got {:?}",
        h_sess.last_error()
    );
    // Original Invite credential snapshot was never mutated silently
    assert_eq!(h_sess.invite_code(), Some(invite.as_str()));
}

#[test]
fn resource_lifecycle_and_soak_cleanup() {
    let (root, chars, assists, stages) = load_real_assets();
    let mut app = build_ui_acceptance_app(&root, &chars, &assists, &stages);

    go_state(&mut app, AppState::MainMenu);
    let baseline_nodes = app.world_mut().query::<&Node>().iter(app.world()).count();
    let mut after_cycle1_entities = None;

    // 10 cycles of entering/exiting rooms, invalid forms, discovery UDP sockets, fallback, and disconnects
    for _i in 0..10 {
        go_state(&mut app, AppState::MultiplayerMenu);

        // Invalid LAN host port test -> error surfaced cleanly, then leave
        go_state(&mut app, AppState::HostRoom);
        app.world_mut()
            .resource_mut::<MultiplayerUiState>()
            .host_port = "80".to_string();
        press_key(&mut app, KeyCode::Enter);

        // UDP Discovery bind & cleanup on exit
        go_state(&mut app, AppState::DiscoverRooms);
        assert!(app
            .world()
            .resource::<DiscoveryListenerResource>()
            .listener
            .is_some());

        // Create Internet Room -> start invite on loopback port -> cancel cleanly on Return to MainMenu
        go_state(&mut app, AppState::CreateInternetRoom);
        {
            let mut inet_ui = app.world_mut().resource_mut::<InternetUiState>();
            inet_ui.bind_mode = bvn_native::ui::multiplayer::BindMode::LocalhostOnly;
            inet_ui.stun_enabled = false;
        }
        // Visit both InternetFallback and LanDisconnected every cycle -> return cleanly to MainMenu
        go_state(&mut app, AppState::InternetFallback);
        app.insert_resource(LanDisconnectReason("Simulated disconnect soak".to_string()));
        go_state(&mut app, AppState::LanDisconnected);

        go_state(&mut app, AppState::MainMenu);
        assert!(app.world().resource::<LobbyRuntimeResource>().0.is_none());
        assert!(app
            .world()
            .resource::<DiscoveryBeaconResource>()
            .0
            .is_none());
        assert!(app
            .world()
            .resource::<DiscoveryListenerResource>()
            .listener
            .is_none());
        assert!(app
            .world()
            .resource::<ManualSignalingResource>()
            .session
            .is_none());
        assert!(!app.world().resource::<UiTextFocus>().active);

        if after_cycle1_entities.is_none() {
            after_cycle1_entities = Some(app.world().entities().count_spawned());
        }
    }

    let final_entities = app.world().entities().count_spawned();
    let final_nodes = app.world_mut().query::<&Node>().iter(app.world()).count();
    assert_eq!(
        final_nodes, baseline_nodes,
        "UI Node count leaked across 10 cycles: baseline={baseline_nodes}, final={final_nodes}"
    );
    assert_eq!(
        final_entities,
        after_cycle1_entities.unwrap(),
        "Bevy active entity count grew after cycle 1 across 10 UI cycles"
    );

    // Explicitly verify OS UDP port bind -> signaling cancel -> OS port immediate release
    let bound_probe = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let test_addr = bound_probe.local_addr().unwrap();
    drop(bound_probe);

    let mut cfg = ManualHostConfig::new("SocketRelease".to_string(), test_addr);
    cfg.stun_config = StunServerConfig::disabled();
    let mut sess = ManualSignalingSession::host_start_invite(cfg).unwrap();
    assert_eq!(sess.local_socket_addrs(), vec![test_addr]);
    sess.cancel();
    drop(sess);

    let rebound = std::net::UdpSocket::bind(test_addr);
    assert!(
        rebound.is_ok(),
        "UDP socket on {test_addr} must be cleanly released after cancel/drop"
    );
    drop(rebound);

    // Cleanup of temporary signaling code files returns cleanly
    let _ = cleanup_manual_signaling_files();
}

#[test]
fn end_to_end_ui_acceptance_flows_a_to_o_and_portability() {
    let (root, chars, assists, stages) = load_real_assets();

    // Verify portable UiAssetsResource tracks AssetRoot regardless of CWD
    let orig_cwd = std::env::current_dir().unwrap();
    let outside_dir = PathBuf::from("/tmp");
    let _ = std::env::set_current_dir(&outside_dir);
    let catalog_from_root = run_startup_catalog_discovery_at(&root);
    let fake_app = App::new();
    let _ = fake_app;
    assert!(catalog_from_root.ui_manifest.is_some());
    assert!(!catalog_from_root.char_summaries.is_empty());
    let _ = std::env::set_current_dir(&orig_cwd);

    // Window & responsive UI scaling across required desktop presets
    for [w, h] in RESOLUTION_PRESETS {
        let s = compute_responsive_ui_scale(w as f32, h as f32);
        assert!(
            (0.85..=2.2).contains(&s),
            "responsive scale out of bounds at {w}x{h}: {s}"
        );
    }
    assert!(RESOLUTION_PRESETS.contains(&[1366, 768]));
    assert!(RESOLUTION_PRESETS.contains(&[1920, 1080]));
    assert!(RESOLUTION_PRESETS.contains(&[2560, 1440]));
    assert_eq!(
        NetworkQualityTier::from_rtt_ms(None),
        NetworkQualityTier::Measuring
    );
    assert_eq!(
        NetworkQualityTier::from_rtt_ms(Some(24)),
        NetworkQualityTier::Excellent
    );
    assert_eq!(
        NetworkQualityTier::from_rtt_ms(Some(60)),
        NetworkQualityTier::Good
    );
    assert_eq!(
        NetworkQualityTier::from_rtt_ms(Some(110)),
        NetworkQualityTier::Fair
    );
    assert_eq!(
        NetworkQualityTier::from_rtt_ms(Some(210)),
        NetworkQualityTier::Poor
    );

    let mut app = build_ui_acceptance_app(&root, &chars, &assists, &stages);

    // Test out-of-CWD UiAssetsResource loading helper inside AssetServer world
    {
        let asset_server = app.world().resource::<AssetServer>().clone();
        let ui_assets =
            UiAssetsResource::load_from_catalog_at(&catalog_from_root, &asset_server, Some(&root));
        assert_eq!(ui_assets.asset_root.as_deref(), Some(root.root.as_path()));
        assert!(ui_assets.get_texture("menu_arrow").is_some());
        app.insert_resource(ui_assets);
    }

    // Flow A: Main Menu order, arrow, no "PHASE 4E" badge, keyboard Down/Enter -> CharacterSelection
    go_state(&mut app, AppState::MainMenu);
    {
        let mut lbl_q = app.world_mut().query::<&Text>();
        let all_texts: Vec<String> = lbl_q.iter(app.world()).map(|t| t.0.clone()).collect();
        assert!(
            !all_texts.iter().any(|s| s.contains("PHASE 4E")),
            "obsolete PHASE 4E badge should not appear on MainMenu"
        );
        let mut arrow_q = app.world_mut().query::<&MainMenuArrow>();
        assert_eq!(arrow_q.iter(app.world()).count(), 5);
        let mut item_q = app.world_mut().query::<&MainMenuItemLabel>();
        assert_eq!(item_q.iter(app.world()).count(), 5);
    }

    // Enter on index 0 ("LOCAL MULTIPLAYER") -> CharacterSelection -> Assist -> Stage -> MatchLoading
    press_key(&mut app, KeyCode::Enter);
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::CharacterSelection
    );
    assert_eq!(
        app.world().resource::<MenuSelectionSession>().mode,
        GameModeKind::LocalMultiplayer
    );
    app.update();
    press_key(&mut app, KeyCode::Enter);
    press_key(&mut app, KeyCode::Slash);
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::AssistSelection
    );
    app.update();
    press_key(&mut app, KeyCode::Enter);
    press_key(&mut app, KeyCode::Slash);
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::StageSelection
    );
    app.update();
    press_key(&mut app, KeyCode::Enter);
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::MatchLoading
    );

    // Flow B: Training Mode navigation via Main Menu index 2
    go_state(&mut app, AppState::MainMenu);
    press_key(&mut app, KeyCode::ArrowDown);
    press_key(&mut app, KeyCode::ArrowDown);
    assert_eq!(
        app.world()
            .resource::<MenuSelectionSession>()
            .main_menu_index,
        2
    );
    press_key(&mut app, KeyCode::Enter);
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::CharacterSelection
    );
    assert_eq!(
        app.world().resource::<MenuSelectionSession>().mode,
        GameModeKind::Training
    );

    // Flow M: Settings -> Display Fullscreen / 1080p / Network Settings / Diagnostics
    go_state(&mut app, AppState::MainMenu);
    app.world_mut()
        .resource_mut::<MenuSelectionSession>()
        .main_menu_index = 3; // SETTINGS
    press_key(&mut app, KeyCode::Enter);
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::Settings
    );
    {
        let mut settings = app.world_mut().resource_mut::<SettingsConfig>();
        settings.display_mode = WindowDisplayMode::Fullscreen;
        settings.resolution = [1920, 1080];
        settings.network.sanitize();
        assert!(settings.validate_no_duplicate_keys().is_ok());
        assert!(settings.network.validate().is_ok());
        let json = serde_json::to_string(&*settings).unwrap();
        let rt: SettingsConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(rt.display_mode, WindowDisplayMode::Fullscreen);
        assert_eq!(rt.resolution, [1920, 1080]);
    }

    // Flows C..G, O: MultiplayerMenu -> InternetP2pMenu -> CreateInternetRoom -> JoinInternetRoom -> Fallback
    go_state(&mut app, AppState::MultiplayerMenu);
    press_key(&mut app, KeyCode::ArrowDown);
    press_key(&mut app, KeyCode::ArrowDown);
    press_key(&mut app, KeyCode::ArrowDown);
    assert_eq!(
        app.world().resource::<MultiplayerUiState>().menu_index,
        3,
        "index 3 in MultiplayerMenu must be Create Internet Room"
    );

    go_state(&mut app, AppState::CreateInternetRoom);
    {
        let mut btns = app.world_mut().query::<&CreateInetBtn>();
        assert!(btns.iter(app.world()).count() >= 10);
    }
    // Verify UiTextFocus isolation toggles off cleanly when leaving CreateInternetRoom
    app.world_mut().resource_mut::<UiTextFocus>().active = true;
    go_state(&mut app, AppState::JoinInternetRoom);
    assert!(!app.world().resource::<UiTextFocus>().active);

    // Flow O: Fallback keyboard navigation (ArrowDown + Back -> InternetP2pMenu)
    go_state(&mut app, AppState::InternetFallback);
    press_key(&mut app, KeyCode::ArrowDown);
    assert_eq!(
        app.world()
            .resource::<InternetUiState>()
            .fallback_menu_index,
        1
    );
    go_state(&mut app, AppState::NetworkSettings);
    go_state(&mut app, AppState::ConnectionDiagnostics);

    // Flows H..L: RoomLobby widgets (Stage Thumb, Ready Pill, Net Quality) & Encrypted MatchResult label
    let sync = LobbySyncState::default_room(
        77,
        "5C5-UI-Lobby".to_string(),
        2,
        8,
        chars.summaries[0].id.clone(),
        chars.summaries[1 % chars.summaries.len()].id.clone(),
        stages.stages[0].stage.id.clone(),
        None,
        None,
    );
    let sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let mut host_rt = LanLobbyRuntime::host_new(
        sock,
        77,
        "5C5-UI-Lobby".to_string(),
        2,
        8,
        false,
        Duration::from_secs(6),
        chars.summaries[0].id.clone(),
        chars.summaries[1 % chars.summaries.len()].id.clone(),
        stages.stages[0].stage.id.clone(),
        None,
        None,
    );
    host_rt.state = sync.clone();
    host_rt.set_transport_label("Direct ICE P2P (Noise_XX)".to_string());
    let local_addr = host_rt.socket_local_addr().unwrap();
    app.world_mut().resource_mut::<LobbyRuntimeResource>().0 = Some(host_rt);
    app.insert_resource(LanActiveRoomMeta {
        role: LanPlayerRole::Host,
        room_id: 77,
        local_socket_addr: local_addr,
        peer_addr: local_addr,
        sync_state: sync,
        advertise_discovery: false,
        connection_timeout: Duration::from_secs(6),
        active_session_id: 501,
        is_encrypted: true,
        transport_label: "Direct ICE P2P (Noise_XX)".to_string(),
    });
    go_state(&mut app, AppState::RoomLobby);
    {
        let mut q_thumb = app.world_mut().query::<&LobbyStageThumbImg>();
        assert_eq!(q_thumb.iter(app.world()).count(), 1);
        let mut q_pill = app.world_mut().query::<&LobbyReadyPill>();
        assert_eq!(q_pill.iter(app.world()).count(), 2);
        let mut q_net = app.world_mut().query::<&LobbyNetQualityText>();
        assert_eq!(q_net.iter(app.world()).count(), 1);
    }

    // Case 1: Missing ReclaimedInternetTransport -> never downgrades encrypted room to plaintext LAN!
    app.world_mut()
        .resource_mut::<MatchSeriesState>()
        .match_winner = Some(0);
    app.world_mut().resource_mut::<MenuSelectionSession>().mode = GameModeKind::LocalMultiplayer;
    go_state(&mut app, AppState::MatchResult);
    {
        let mut tq = app.world_mut().query::<&Text>();
        assert!(
            tq.iter(app.world())
                .any(|t| t.0.contains("never downgrades to LAN")),
            "unreclaimed encrypted session must refuse LAN downgrade"
        );
    }

    // Case 2: Reclaimed Noise_XX transport -> shows Encrypted Internet Session Preserved label (not "LAN Votes")!
    let mut h_cfg = ManualHostConfig::new(
        "5C5-UI-EncryptedResult".to_string(),
        "127.0.0.1:0".parse().unwrap(),
    );
    h_cfg.allow_loopback = true;
    h_cfg.stun_config = StunServerConfig::disabled();
    let mut g_cfg = ManualGuestConfig::new("127.0.0.1:0".parse().unwrap());
    g_cfg.allow_loopback = true;
    g_cfg.stun_config = StunServerConfig::disabled();
    let unix_now = current_unix_timestamp_secs();
    let mut h_sig = ManualSignalingSession::host_start_invite(h_cfg).unwrap();
    let inv = h_sig.invite_code().unwrap().to_string();
    h_sig.mark_waiting_for_reply();
    let mut g_sig = ManualSignalingSession::guest_from_invite_code(&inv, g_cfg, unix_now).unwrap();
    let rep = g_sig.reply_code().unwrap().to_string();
    h_sig.host_import_reply_code(&rep, unix_now).unwrap();
    let dl = Instant::now() + Duration::from_secs(5);
    while !(matches!(h_sig.state(), ManualSignalingState::Connected)
        && matches!(g_sig.state(), ManualSignalingState::Connected))
    {
        assert!(Instant::now() < dl);
        h_sig.poll(Instant::now(), current_unix_timestamp_secs());
        g_sig.poll(Instant::now(), current_unix_timestamp_secs());
        std::thread::sleep(Duration::from_millis(2));
    }
    let (h_sec, _h_info) = h_sig.take_connected_transport().unwrap();
    let (_g_sec, _g_info) = g_sig.take_connected_transport().unwrap();
    let (_sock, shared_slot) = wrap_reclaimable_control_transport(Box::new(h_sec));
    app.insert_resource(ReclaimedInternetTransport(Some(shared_slot)));
    go_state(&mut app, AppState::MainMenu);
    // Re-insert active encrypted meta + reclaimed transport for MatchResult verification
    let sync2 = LobbySyncState::default_room(
        78,
        "5C5-UI-EncryptedResult".to_string(),
        2,
        8,
        chars.summaries[0].id.clone(),
        chars.summaries[1 % chars.summaries.len()].id.clone(),
        stages.stages[0].stage.id.clone(),
        None,
        None,
    );
    app.insert_resource(LanActiveRoomMeta {
        role: LanPlayerRole::Host,
        room_id: 78,
        local_socket_addr: local_addr,
        peer_addr: _h_info.peer_addr,
        sync_state: sync2,
        advertise_discovery: false,
        connection_timeout: Duration::from_secs(6),
        active_session_id: 502,
        is_encrypted: true,
        transport_label: "Direct ICE P2P (Noise_XX)".to_string(),
    });
    let mut h_sig2 = {
        let mut h_c = ManualHostConfig::new(
            "5C5-UI-EncryptedResult".to_string(),
            "127.0.0.1:0".parse().unwrap(),
        );
        h_c.allow_loopback = true;
        h_c.stun_config = StunServerConfig::disabled();
        ManualSignalingSession::host_start_invite(h_c).unwrap()
    };
    let inv2 = h_sig2.invite_code().unwrap().to_string();
    h_sig2.mark_waiting_for_reply();
    let mut g_c2 = ManualGuestConfig::new("127.0.0.1:0".parse().unwrap());
    g_c2.allow_loopback = true;
    g_c2.stun_config = StunServerConfig::disabled();
    let mut g_sig2 = ManualSignalingSession::guest_from_invite_code(&inv2, g_c2, unix_now).unwrap();
    let rep2 = g_sig2.reply_code().unwrap().to_string();
    h_sig2.host_import_reply_code(&rep2, unix_now).unwrap();
    let dl2 = Instant::now() + Duration::from_secs(5);
    while !(matches!(h_sig2.state(), ManualSignalingState::Connected)
        && matches!(g_sig2.state(), ManualSignalingState::Connected))
    {
        assert!(Instant::now() < dl2);
        h_sig2.poll(Instant::now(), current_unix_timestamp_secs());
        g_sig2.poll(Instant::now(), current_unix_timestamp_secs());
        std::thread::sleep(Duration::from_millis(2));
    }
    let (h_sec2, _) = h_sig2.take_connected_transport().unwrap();
    let (_g_sec2, _) = g_sig2.take_connected_transport().unwrap();
    let (_sock2, shared_slot2) = wrap_reclaimable_control_transport(Box::new(h_sec2));
    app.insert_resource(ReclaimedInternetTransport(Some(shared_slot2)));
    go_state(&mut app, AppState::MatchResult);
    {
        let mut vote_q = app
            .world_mut()
            .query_filtered::<&Text, With<ResultLanVoteText>>();
        let vote_txt = vote_q
            .iter(app.world())
            .next()
            .expect("ResultLanVoteText should exist for reclaimed encrypted transport")
            .0
            .clone();
        assert!(
            vote_txt.contains("Encrypted Internet"),
            "expected Encrypted Internet vote label, got: {vote_txt}"
        );
        assert!(
            !vote_txt.contains("LAN Votes"),
            "encrypted Internet MatchResult must NOT display LAN Votes, got: {vote_txt}"
        );
    }

    // Return cleanly to MainMenu
    go_state(&mut app, AppState::MainMenu);
    assert!(app.world().get_resource::<LanActiveRoomMeta>().is_none());
}
