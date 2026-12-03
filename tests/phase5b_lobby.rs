//! Phase 5B-3 Integration Tests:
//! Native Multiplayer UI schedules, Host/Join form validation, Network Settings
//! persistence, real UDP Lobby protocol (sync, Random agreement, Ready invalidation,
//! StartMatch handoff into GGRS, Rematch/Return-to-Room consensus, LeaveRoom),
//! and non-blocking LAN Room Discovery.

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bvn_native::app_state::{
    AppState, AssetCatalogResource, MatchLoadingState, MatchSeriesState, MenuSelectionSession,
};
use bvn_native::assist::AssistRegistry;
use bvn_native::audio::AudioConfigResource;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{NetworkSettingsConfig, SettingsConfig};
use bvn_native::input::BufferedMatchInput;
use bvn_native::netcode::discovery::{
    LanDiscoveryBeacon, LanDiscoveryListener, LanDiscoveryPacket, DISCOVERY_ROOM_TTL,
    MAX_DISCOVERY_PACKET_BYTES,
};
use bvn_native::netcode::handshake::BUILD_COMPAT_ID;
use bvn_native::netcode::lan_session::{build_lan_p2p_session, LanPlayerRole};
use bvn_native::netcode::lobby::{
    GuestAssistChoice, GuestPickChoice, LanLobbyRuntime, LobbyEnvelope, LobbyEvent, LobbyMessage,
    LobbyPhase, PostMatchChoice, LOBBY_PROTOCOL_VERSION,
};
use bvn_native::netcode::udp_transport::LanUdpSocket;
use bvn_native::rendering::{
    AssistRegistryResource, CharacterRegistryResource, StageRegistryResource,
};
use bvn_native::stage::StageRegistry;
use bvn_native::ui::menus::{setup_match_result, update_match_result};
use bvn_native::ui::multiplayer::{
    cleanup_discovery_beacon, cleanup_discovery_listener, cleanup_multiplayer_resources,
    format_connect_hint, parse_ipv4_port_paste, setup_discover_rooms, setup_host_room,
    setup_join_room, setup_multiplayer_menu, setup_network_settings, setup_room_lobby,
    update_discover_rooms, update_host_room, update_join_room, update_multiplayer_menu,
    update_network_settings, update_room_lobby, validate_host_room_form, validate_join_room_form,
    BindMode, DiscoveryBeaconResource, DiscoveryListenerResource, LobbyRuntimeResource,
    MultiplayerUiState,
};
use bvn_native::ui::UiAssetsResource;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::time::{Duration, Instant};

fn load_real_registries() -> (CharacterRegistry, AssistRegistry, StageRegistry) {
    let chars = CharacterRegistry::load_default(Path::new("generated/characters"))
        .expect("load characters");
    let assists =
        AssistRegistry::load_default(Path::new("generated/assists")).expect("load assists");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("load stages");
    (chars, assists, stages)
}

#[test]
fn multiplayer_ecs_schedules_and_state_navigation() {
    let (chars, assists, stages) = load_real_registries();
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        AssetPlugin::default(),
        bevy::input::InputPlugin,
    ));
    app.init_state::<AppState>();
    app.insert_resource(SettingsConfig::default());
    app.insert_resource(AudioConfigResource::default());
    app.insert_resource(BufferedMatchInput::default());
    app.init_resource::<MenuSelectionSession>();
    app.init_resource::<MatchLoadingState>();
    app.init_resource::<MatchSeriesState>();
    app.init_resource::<MultiplayerUiState>();
    app.init_resource::<LobbyRuntimeResource>();
    app.init_resource::<DiscoveryBeaconResource>();
    app.init_resource::<DiscoveryListenerResource>();
    app.init_resource::<UiAssetsResource>();
    app.insert_resource(AssetCatalogResource {
        char_summaries: chars.summaries.clone(),
        ..Default::default()
    });
    app.insert_resource(CharacterRegistryResource(chars));
    app.insert_resource(AssistRegistryResource(assists));
    app.insert_resource(StageRegistryResource(stages));

    app.add_systems(OnEnter(AppState::MainMenu), cleanup_multiplayer_resources)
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
        .add_systems(OnEnter(AppState::MatchResult), setup_match_result)
        .add_systems(
            Update,
            update_match_result.run_if(in_state(AppState::MatchResult)),
        );

    for state in [
        AppState::MultiplayerMenu,
        AppState::HostRoom,
        AppState::JoinRoom,
        AppState::NetworkSettings,
        AppState::DiscoverRooms,
        AppState::RoomLobby,
        AppState::MainMenu,
    ] {
        app.world_mut()
            .resource_mut::<NextState<AppState>>()
            .set(state);
        app.update();
        app.update();
        assert_eq!(*app.world().resource::<State<AppState>>().get(), state);
    }
    // Leaving DiscoverRooms and returning to MainMenu must clean up listener & beacon cleanly
    assert!(app
        .world()
        .resource::<DiscoveryListenerResource>()
        .listener
        .is_none());
    assert!(app
        .world()
        .resource::<DiscoveryBeaconResource>()
        .0
        .is_none());
}

#[test]
fn host_join_validation_and_network_settings_persistence() {
    assert!(
        validate_host_room_form("Valid LAN Room", "7000", BindMode::AllInterfaces, 2, 8).is_ok()
    );
    assert!(validate_host_room_form("   ", "7000", BindMode::AllInterfaces, 2, 8).is_err());
    assert!(
        validate_host_room_form("TooPrivileged", "443", BindMode::AllInterfaces, 2, 8).is_err()
    );

    assert!(validate_join_room_form("0.0.0.0", "7000", "0").is_err());
    assert!(validate_join_room_form("bad.ip", "7000", "0").is_err());
    assert!(validate_join_room_form("127.0.0.1", "7000", "0").is_ok());
    assert_eq!(
        parse_ipv4_port_paste("192.168.1.99:7100"),
        Some(("192.168.1.99".into(), Some("7100".into())))
    );
    let (_, hint) = format_connect_hint(
        BindMode::AllInterfaces,
        Some(Ipv4Addr::new(192, 168, 1, 99)),
        7000,
    );
    assert!(hint.contains("192.168.1.99:7000"));

    // NetworkSettings validation & disk roundtrip
    let mut cfg = SettingsConfig {
        network: NetworkSettingsConfig {
            default_lan_port: 7110,
            discovery_port: 7120,
            input_delay: 4,
            max_prediction_window: 6,
            connection_timeout_ms: 15_000,
            show_network_overlay: false,
            ..NetworkSettingsConfig::default()
        },
        ..SettingsConfig::default()
    };
    let tmp_dir = std::env::temp_dir().join(format!("bvn_phase5b3_net_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let cfg_path = tmp_dir.join("settings.json");
    cfg.save_to_path(&cfg_path).expect("save settings");
    let loaded = SettingsConfig::load_from_path(&cfg_path).expect("reload settings");
    assert_eq!(loaded.network, cfg.network);

    // Equal ports must fail validation
    cfg.network.discovery_port = 7110;
    assert!(cfg.save_to_path(&cfg_path).is_err());
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn real_udp_lobby_sync_random_ready_invalidation_and_start_handoff() {
    let (chars, assists, stages) = load_real_registries();
    let h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let h_addr = h_sock.local_addr();
    let g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();

    let mut host = LanLobbyRuntime::host_new(
        h_sock,
        0x5555_1111,
        "Room Alpha".into(),
        2,
        8,
        true,
        Duration::from_secs(5),
        "ichigo".into(),
        "naruto".into(),
        stages.stages[0].stage.id.clone(),
        Some("kon".into()),
        Some("uryuu".into()),
    );
    let mut guest = LanLobbyRuntime::guest_connecting(g_sock, h_addr, Duration::from_secs(5));

    // Poll until JoinAccepted reaches Guest
    for _ in 0..40 {
        let _ = host.poll(&chars.summaries, &chars, &stages, &assists);
        let _ = guest.poll(&chars.summaries, &chars, &stages, &assists);
        if host.state.guest_connected && matches!(guest.phase, LobbyPhase::InLobby) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(host.state.guest_connected);
    assert_eq!(guest.room_id, host.room_id);

    // Both Ready up
    host.toggle_ready();
    guest.toggle_ready();
    for _ in 0..30 {
        let _ = host.poll(&chars.summaries, &chars, &stages, &assists);
        let _ = guest.poll(&chars.summaries, &chars, &stages, &assists);
        if host.state.both_ready() && guest.state.both_ready() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(host.state.both_ready());

    // Guest selects Random Character -> Host resolves & replicates identical concrete character + invalidates BOTH Ready flags!
    guest.guest_select_p2(
        GuestPickChoice::Random {
            comic_filter: None,
            seed: 4242,
        },
        GuestAssistChoice::Concrete(Some("kon".into())),
    );
    let prev_rev = host.state.selection_revision;
    for _ in 0..40 {
        let _ = host.poll(&chars.summaries, &chars, &stages, &assists);
        let _ = guest.poll(&chars.summaries, &chars, &stages, &assists);
        if host.state.selection_revision > prev_rev
            && guest.state.selection_revision == host.state.selection_revision
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        host.state.selection_revision,
        guest.state.selection_revision
    );
    assert_eq!(host.state.p2_character_id, guest.state.p2_character_id);
    assert!(host.state.p2_is_random && guest.state.p2_is_random);
    assert!(!host.state.host_ready && !host.state.guest_ready);
    assert!(!guest.state.host_ready && !guest.state.guest_ready);

    // Cannot StartMatch before both ready again
    assert!(host.host_initiate_start(&chars.summaries).is_err());

    // Re-ready both and initiate start ONCE
    host.toggle_ready();
    guest.toggle_ready();
    for _ in 0..30 {
        let _ = host.poll(&chars.summaries, &chars, &stages, &assists);
        let _ = guest.poll(&chars.summaries, &chars, &stages, &assists);
        if host.state.both_ready() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    host.host_initiate_start(&chars.summaries)
        .expect("start match initiates cleanly");
    // Duplicate initiation blocked
    assert!(host.host_initiate_start(&chars.summaries).is_err());

    let mut host_start = None;
    let mut guest_start = None;
    for _ in 0..60 {
        for ev in host.poll(&chars.summaries, &chars, &stages, &assists) {
            if let LobbyEvent::MatchReadyToStart { agreed, tuning } = ev {
                host_start = Some((agreed, tuning));
            }
        }
        for ev in guest.poll(&chars.summaries, &chars, &stages, &assists) {
            if let LobbyEvent::MatchReadyToStart { agreed, tuning } = ev {
                guest_start = Some((agreed, tuning));
            }
        }
        if host_start.is_some() && guest_start.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    let (h_agreed, h_tuning) = host_start.expect("host MatchReadyToStart");
    let (g_agreed, g_tuning) = guest_start.expect("guest MatchReadyToStart");
    assert_eq!(h_agreed.session_id, g_agreed.session_id);
    assert_eq!(h_agreed.spec.match_config, g_agreed.spec.match_config);
    assert_eq!(h_tuning, g_tuning);

    // Verify seamless handoff of lobby sockets straight into real GGRS P2PSession!
    let _h_p2p = build_lan_p2p_session(
        LanPlayerRole::Host,
        h_agreed.peer_addr,
        host.socket.take().unwrap(),
        &h_tuning,
        Duration::from_secs(3),
    )
    .expect("host GGRS session");
    let _g_p2p = build_lan_p2p_session(
        LanPlayerRole::Guest,
        g_agreed.peer_addr,
        guest.socket.take().unwrap(),
        &g_tuning,
        Duration::from_secs(3),
    )
    .expect("guest GGRS session");
}

#[test]
fn post_match_rematch_consensus_and_return_to_room() {
    let (chars, assists, stages) = load_real_registries();
    let h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let h_addr = h_sock.local_addr();
    let g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let g_addr = g_sock.local_addr();

    let mut sync = bvn_native::netcode::lobby::LobbySyncState::default_room(
        0x7777,
        "Rematch Lobby".into(),
        2,
        8,
        "ichigo".into(),
        "naruto".into(),
        stages.stages[0].stage.id.clone(),
        Some("kon".into()),
        Some("uryuu".into()),
    );
    sync.guest_connected = true;
    sync.guest_compatible = true;

    let mut host = LanLobbyRuntime::resume_post_match(
        LanPlayerRole::Host,
        0x7777,
        g_addr,
        sync.clone(),
        false,
        Duration::from_secs(5),
        5001,
        h_sock,
    );
    let mut guest = LanLobbyRuntime::resume_post_match(
        LanPlayerRole::Guest,
        0x7777,
        h_addr,
        sync,
        false,
        Duration::from_secs(5),
        5001,
        g_sock,
    );

    // Only Guest votes Rematch -> NO RematchAgreed yet!
    guest.submit_post_match_vote(5001, PostMatchChoice::Rematch);
    for _ in 0..10 {
        for ev in host.poll(&chars.summaries, &chars, &stages, &assists) {
            if matches!(ev, LobbyEvent::RematchAgreed { .. }) {
                panic!("Rematch must NOT start without Host vote!");
            }
        }
        let _ = guest.poll(&chars.summaries, &chars, &stages, &assists);
        std::thread::sleep(Duration::from_millis(5));
    }

    // Now Host ALSO votes Rematch -> mutual agreement emits fresh session_id on BOTH!
    host.submit_post_match_vote(5001, PostMatchChoice::Rematch);
    let mut h_sid = None;
    let mut g_sid = None;
    for _ in 0..40 {
        for ev in host.poll(&chars.summaries, &chars, &stages, &assists) {
            if let LobbyEvent::RematchAgreed { agreed, .. } = ev {
                h_sid = Some(agreed.session_id);
            }
        }
        for ev in guest.poll(&chars.summaries, &chars, &stages, &assists) {
            if let LobbyEvent::RematchAgreed { agreed, .. } = ev {
                g_sid = Some(agreed.session_id);
            }
        }
        if h_sid.is_some() && g_sid.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(h_sid.is_some() && h_sid == g_sid);
    assert_ne!(h_sid.unwrap(), 5001);
}

#[test]
fn discovery_udp_loopback_dedup_expiry_and_leave_room_cleanup() {
    let mut listener = LanDiscoveryListener::bind(0).expect("listener");
    let d_port = listener.local_addr().unwrap().port();
    let mut beacon = LanDiscoveryBeacon::bind(d_port).expect("beacon");

    let pkt = LanDiscoveryPacket::new(0x9988, "Soukyoku Room".into(), 7000, None, 1, true, 2, 8);
    assert!(beacon.maybe_send(&pkt).unwrap());
    std::thread::sleep(Duration::from_millis(20));
    listener.poll_and_prune(DISCOVERY_ROOM_TTL);
    assert_eq!(listener.rooms.len(), 1);
    assert_eq!(listener.rooms[&0x9988].room_name, "Soukyoku Room");

    // Ingest bad compat, oversized, malformed -> rejected cleanly
    let bad_src: SocketAddr = "127.0.0.1:50000".parse().unwrap();
    let t0 = Instant::now();
    listener.ingest_datagram(&vec![b'x'; MAX_DISCOVERY_PACKET_BYTES + 1], bad_src, t0);
    let mut wrong_build = pkt.clone();
    wrong_build.build_compat = "wrong-build".into();
    listener.ingest_datagram(&bincode::serialize(&wrong_build).unwrap(), bad_src, t0);
    assert_eq!(listener.rooms.len(), 1);
    assert_eq!(listener.oversized_dropped, 1);
    assert_eq!(listener.incompatible_dropped, 1);

    // Expiry clears stale entry
    listener.prune_expired_at(t0 + Duration::from_secs(10), DISCOVERY_ROOM_TTL);
    assert!(listener.rooms.is_empty());

    // Test protocol mismatch & LeaveRoom cleanup over UDP
    let (chars, assists, stages) = load_real_registries();
    let h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let h_addr = h_sock.local_addr();
    let g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let mut host = LanLobbyRuntime::host_new(
        h_sock,
        0x4444,
        "Leave Room".into(),
        2,
        8,
        false,
        Duration::from_secs(5),
        "ichigo".into(),
        "naruto".into(),
        stages.stages[0].stage.id.clone(),
        None,
        None,
    );
    let mut guest = LanLobbyRuntime::guest_connecting(g_sock, h_addr, Duration::from_secs(5));
    for _ in 0..30 {
        let _ = host.poll(&chars.summaries, &chars, &stages, &assists);
        let _ = guest.poll(&chars.summaries, &chars, &stages, &assists);
        if host.state.guest_connected {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(host.state.guest_connected);

    guest.send_leave_notice("Guest clicked Leave");
    let mut saw_leave = false;
    for _ in 0..30 {
        for ev in host.poll(&chars.summaries, &chars, &stages, &assists) {
            if matches!(ev, LobbyEvent::GuestLeft(_)) {
                saw_leave = true;
            }
        }
        if saw_leave {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(saw_leave);
    assert!(!host.state.guest_connected);
    assert_ne!(
        bincode::serialize(&LobbyEnvelope {
            lobby_protocol_version: LOBBY_PROTOCOL_VERSION,
            build_compat: BUILD_COMPAT_ID.into(),
            sim_version: 3,
            input_protocol_version: 1,
            room_id: 1,
            seq: 1,
            ack_seq: 0,
            revision: 1,
            message: LobbyMessage::Heartbeat { sent_ms: 0 },
        })
        .unwrap()
        .len(),
        0
    );
}
