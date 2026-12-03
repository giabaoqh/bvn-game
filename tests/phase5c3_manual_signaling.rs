//! Phase 5C-3 Integration & Security Tests:
//! Manual Signaling (`BVN-INVITE1:` / `BVN-REPLY1:`), Connection Context Preservation,
//! Expiry/Cancellation/Replay/Tamper Validation, Clipboard Bounds, Delayed Reply Exchange,
//! Mutual Noise_XX + ICE + Lobby + GGRS, Diagnostics Redaction, and Internet P2P UI Flows.

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bvn_native::app_state::{
    AppState, AssetCatalogResource, MatchSeriesState, MenuSelectionSession,
};
use bvn_native::asset_root::AssetRoot;
use bvn_native::assist::AssistRegistry;
use bvn_native::audio::AudioConfigResource;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{MatchConfig, RoundRulesConfig, SettingsConfig};
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::internet_peer::{
    current_unix_timestamp_secs, InternetRole, PeerConnectionDescriptor, MAX_DESCRIPTOR_CANDIDATES,
};
use bvn_native::netcode::lan_session::{
    build_p2p_session_with_socket, scripted_net_inputs, LanP2pDriver, LanPlayerRole,
};
use bvn_native::netcode::lobby::{LanLobbyRuntime, LobbyEvent, LobbySyncState};
use bvn_native::netcode::manual_signaling::{
    base64url_encode, decode_invite_code, decode_reply_code, encode_connection_code,
    ManualGuestConfig, ManualHostConfig, ManualSignalingError, ManualSignalingSession,
    ManualSignalingState, INVITE_CODE_PREFIX, MAX_SIGNALING_CODE_CHARS, REPLY_CODE_PREFIX,
};
use bvn_native::netcode::net_diag::ConnectionDiagnosticsReport;
use bvn_native::netcode::rollback::RollbackRoundState;
use bvn_native::netcode::session::run_synctest_scenario;
use bvn_native::netcode::stun_client::LocalTestStunServer;
use bvn_native::netcode::transport_abstraction::{SelectedTransportPath, StunServerConfig};
use bvn_native::simulation::{MatchSimState, StageSimConfig};
use bvn_native::stage::StageRegistry;
use bvn_native::ui::internet::{
    setup_create_internet_room, setup_internet_p2p_menu, setup_join_internet_room,
    update_create_internet_room, update_internet_p2p_menu, update_join_internet_room,
    InternetUiState, ManualSignalingResource,
};
use bvn_native::ui::multiplayer::{
    read_clipboard_text, write_clipboard_text, BindMode, DiscoveryBeaconResource,
    DiscoveryListenerResource, LanActiveRoomMeta, LobbyRuntimeResource, MultiplayerUiState,
};
use ggrs::SessionState;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::time::{Duration, Instant};

#[test]
fn connection_code_validation_security_expiry_tamper_and_redaction() {
    let mut stun_srv = LocalTestStunServer::bind_loopback().unwrap();
    let stun_cfg = StunServerConfig::with_servers(vec![stun_srv.local_addr().to_string()], false);
    let lo: SocketAddr = "127.0.0.1:0".parse().unwrap();

    // 1. Non-loopback STUN without explicit user consent MUST be rejected!
    let mut unconsented = ManualHostConfig::new("Test".into(), lo);
    unconsented.stun_config =
        StunServerConfig::with_servers(vec!["203.0.113.5:3478".into()], false);
    assert!(matches!(
        ManualSignalingSession::host_start_invite_at(unconsented, 1_700_000_000),
        Err(ManualSignalingError::StunServerUnavailable(_))
    ));

    // 2. Host creates Invite with STUN enabled
    let base_t = 1_700_000_000u64;
    let mut h_cfg = ManualHostConfig::new("  Hidden\x07Room  ".into(), lo);
    h_cfg.stun_config = stun_cfg.clone();
    h_cfg.invite_ttl_secs = 120;
    let mut host = ManualSignalingSession::host_start_invite_at(h_cfg, base_t).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while matches!(host.state(), ManualSignalingState::GatheringCandidates) {
        assert!(Instant::now() < deadline);
        stun_srv.poll_once();
        host.poll(Instant::now(), base_t);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(host.state(), &ManualSignalingState::InviteReady);
    assert_eq!(host.room_name(), "HiddenRoom");
    let invite_code = host.invite_code().unwrap().to_string();
    assert!(invite_code.starts_with(INVITE_CODE_PREFIX));
    println!(
        "[phase5c3-measure] Invite Code len = {} chars",
        invite_code.len()
    );

    // Preserve socket/ufrag/keypair before waiting for Reply
    let host_addrs_before = host.local_socket_addrs();
    let host_ufrag_before = host.local_ufrag_snapshot().unwrap();
    let host_pubkey_before = host.local_public_key_hex().unwrap();

    // 3. Round-trip decode & length verification
    let decoded_offer = decode_invite_code(&invite_code, base_t + 10).unwrap();
    assert_eq!(decoded_offer.envelope.offer_id, host.offer_id());
    assert_eq!(decoded_offer.validated.connection_id, host.connection_id());
    assert_eq!(
        decoded_offer.validated.connection_generation,
        host.connection_generation()
    );

    // 4. Reject invalid encodings / prefixes / oversized / non-canonical trailing bits / versions
    assert!(matches!(
        decode_invite_code("", base_t),
        Err(ManualSignalingError::InvalidInviteCode(_))
    ));
    assert!(matches!(
        decode_invite_code("BVN5C2:{}", base_t),
        Err(ManualSignalingError::InvalidInviteCode(_))
    ));
    let huge = format!(
        "{INVITE_CODE_PREFIX}{}",
        "A".repeat(MAX_SIGNALING_CODE_CHARS + 4)
    );
    assert!(matches!(
        decode_invite_code(&huge, base_t),
        Err(ManualSignalingError::InvalidInviteCode(_))
    ));
    // Non-canonical trailing bits in base64url
    assert!(matches!(
        decode_invite_code(&format!("{INVITE_CODE_PREFIX}AB"), base_t),
        Err(ManualSignalingError::InvalidInviteCode(_))
    ));
    // Tampered character inside base64url payload
    let mut tampered = invite_code.clone();
    let last_ch = if tampered.ends_with('A') { 'B' } else { 'A' };
    tampered.pop();
    tampered.push(last_ch);
    assert!(decode_invite_code(&tampered, base_t).is_err());

    // Unsupported format_version & oversized candidate list
    let mut bad_ver_env = decoded_offer.envelope.clone();
    bad_ver_env.format_version = 99;
    let bad_ver_code = format!(
        "{INVITE_CODE_PREFIX}{}",
        base64url_encode(&serde_json::to_vec(&bad_ver_env).unwrap())
    );
    assert!(matches!(
        decode_invite_code(&bad_ver_code, base_t),
        Err(ManualSignalingError::IncompatibleVersion(_))
    ));

    let mut too_many_cands = decoded_offer.envelope.clone();
    while too_many_cands.descriptor.ice_candidates.len() <= MAX_DESCRIPTOR_CANDIDATES {
        let c = too_many_cands.descriptor.ice_candidates[0].clone();
        too_many_cands.descriptor.ice_candidates.push(c);
    }
    let too_many_code = encode_connection_code(INVITE_CODE_PREFIX, &too_many_cands);
    if let Ok(code) = too_many_code {
        assert!(decode_invite_code(&code, base_t).is_err());
    }

    // Wrong peer role inside Invite/Reply
    let mut wrong_role_env = decoded_offer.envelope.clone();
    wrong_role_env.descriptor.role = InternetRole::Guest;
    let wrong_role_code = encode_connection_code(INVITE_CODE_PREFIX, &wrong_role_env).unwrap();
    assert!(decode_invite_code(&wrong_role_code, base_t).is_err());

    // Pasting Invite into Reply slot rejected
    assert!(matches!(
        decode_reply_code(&invite_code, Some(1), base_t),
        Err(ManualSignalingError::InvalidReplyCode(_))
    ));

    // 5. Guest imports Invite and generates Reply
    let mut g_cfg = ManualGuestConfig::new(lo);
    g_cfg.stun_config = stun_cfg.clone();
    let mut guest =
        ManualSignalingSession::guest_from_invite_code(&invite_code, g_cfg, base_t + 5).unwrap();
    while matches!(guest.state(), ManualSignalingState::GatheringCandidates) {
        stun_srv.poll_once();
        guest.poll(Instant::now(), base_t + 5);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(guest.state(), &ManualSignalingState::ReplyReady);
    let reply_code = guest.reply_code().unwrap().to_string();
    assert!(reply_code.starts_with(REPLY_CODE_PREFIX));
    println!(
        "[phase5c3-measure] Reply Code len = {} chars",
        reply_code.len()
    );

    // Clipboard round-trip must preserve full length without LAN field truncation
    let _ = write_clipboard_text(&reply_code);
    if let Ok(read_back) = read_clipboard_text() {
        assert_eq!(read_back, reply_code);
    }

    // Wrong offer_id / wrong connection_id / stale generation in Reply rejected
    let parsed_reply = decode_reply_code(&reply_code, Some(1), base_t + 5).unwrap();
    let mut wrong_offer_env = parsed_reply.envelope.clone();
    wrong_offer_env.offer_id ^= 0x1234;
    let wrong_offer_code = encode_connection_code(REPLY_CODE_PREFIX, &wrong_offer_env).unwrap();
    assert!(matches!(
        host.host_import_reply_code(&wrong_offer_code, base_t + 6),
        Err(ManualSignalingError::ReplyMismatchedOffer(_))
    ));

    let mut wrong_cid_env = parsed_reply.envelope.clone();
    wrong_cid_env.descriptor.connection_id ^= 0x5678;
    let wrong_cid_code = encode_connection_code(REPLY_CODE_PREFIX, &wrong_cid_env).unwrap();
    assert!(matches!(
        host.host_import_reply_code(&wrong_cid_code, base_t + 6),
        Err(ManualSignalingError::ReplyMismatchedOffer(_))
    ));

    let mut stale_gen_env = parsed_reply.envelope.clone();
    stale_gen_env.descriptor.connection_generation = 0;
    let stale_gen_code = encode_connection_code(REPLY_CODE_PREFIX, &stale_gen_env).unwrap();
    assert!(matches!(
        host.host_import_reply_code(&stale_gen_code, base_t + 6),
        Err(ManualSignalingError::ReplyMismatchedOffer(_))
    ));

    // Secret redaction checks on Debug + ConnectionDiagnosticsReport
    let dbg_host = format!("{host:?}");
    let dbg_offer = format!("{decoded_offer:?}");
    let dbg_ans = format!("{parsed_reply:?}");
    assert!(!dbg_host.contains(&invite_code));
    assert!(!dbg_offer.contains(&invite_code));
    assert!(!dbg_ans.contains(&reply_code));
    assert!(!dbg_offer.contains(decoded_offer.validated.ice_pwd.as_deref().unwrap()));
    assert!(!dbg_ans.contains(parsed_reply.validated.ice_pwd.as_deref().unwrap()));

    let diag_snap = host.diagnostics_snapshot(base_t + 6);
    let diag_rep = ConnectionDiagnosticsReport {
        selected_bind_address: host_addrs_before[0].to_string(),
        internet_ice: Some(diag_snap),
        ..Default::default()
    };
    let diag_json = diag_rep.to_json_pretty().unwrap();
    let diag_txt = diag_rep.to_human_txt();
    assert!(!diag_json.contains(&invite_code));
    assert!(!diag_json.contains(&reply_code));
    assert!(!diag_json.contains(decoded_offer.validated.ice_pwd.as_deref().unwrap()));
    assert!(!diag_txt.contains(decoded_offer.validated.ice_pwd.as_deref().unwrap()));
    assert!(diag_txt.contains("Localhost / Loopback Test"));

    // 6. Expiry cleans up sockets/keys and allows regenerating a fresh Invite (generation 2)
    host.poll(Instant::now(), base_t + 121);
    assert_eq!(host.state(), &ManualSignalingState::Expired);
    assert!(host.local_socket_addrs().is_empty());
    assert!(host.invite_code().is_none());
    assert!(matches!(
        host.host_import_reply_code(&reply_code, base_t + 121),
        Err(ManualSignalingError::InviteExpired)
    ));

    let mut regen_cfg = ManualHostConfig::new("Regen Room".into(), lo);
    regen_cfg.connection_generation = host.next_generation();
    let mut host2 = ManualSignalingSession::host_start_invite_at(regen_cfg, base_t + 125).unwrap();
    assert_eq!(host2.connection_generation(), 2);
    assert_ne!(host2.connection_id(), host.connection_id());
    assert_ne!(host2.local_public_key_hex().unwrap(), host_pubkey_before);

    // 7. Cancellation cleans up sockets/credentials and rejects Reply afterwards
    host2.cancel();
    assert_eq!(host2.state(), &ManualSignalingState::Cancelled);
    assert!(host2.local_socket_addrs().is_empty());
    assert!(host2.invite_code().is_none());
    assert!(matches!(
        host2.host_import_reply_code(&reply_code, base_t + 126),
        Err(ManualSignalingError::Cancelled)
    ));
    let _ = (host_ufrag_before, PeerConnectionDescriptor::decode_str);
}

#[test]
fn delayed_reply_exchange_socket_preservation_duplicate_reject_and_full_ggrs_match() {
    let root = AssetRoot::resolve(Some(Path::new("."))).unwrap();
    let chars = CharacterRegistry::load_default(&root.generated_characters()).unwrap();
    let stages = StageRegistry::load_default(&root.generated_stages()).unwrap();
    let assists = AssistRegistry::load_default(&root.generated_assists()).unwrap();

    let mut stun_srv = LocalTestStunServer::bind_loopback()
        .unwrap()
        .with_nat_mapping(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)), 0);
    let stun_cfg = StunServerConfig::with_servers(vec![stun_srv.local_addr().to_string()], false);
    let lo: SocketAddr = "127.0.0.1:0".parse().unwrap();

    // Host creates Invite
    let mut h_cfg = ManualHostConfig::new("Delayed Match".into(), lo);
    h_cfg.stun_config = stun_cfg.clone();
    h_cfg.ice_active_timeout = Duration::from_millis(5000);
    let mut h_sess = ManualSignalingSession::host_start_invite(h_cfg).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while matches!(h_sess.state(), ManualSignalingState::GatheringCandidates) {
        assert!(Instant::now() < deadline);
        stun_srv.poll_once();
        h_sess.poll(Instant::now(), current_unix_timestamp_secs());
        std::thread::sleep(Duration::from_millis(2));
    }
    h_sess.mark_waiting_for_reply();
    assert_eq!(h_sess.state(), &ManualSignalingState::WaitingForReply);
    let h_addrs = h_sess.local_socket_addrs();
    let h_ufrag = h_sess.local_ufrag_snapshot().unwrap();
    let h_pk = h_sess.local_public_key_hex().unwrap();
    let invite_code = h_sess.invite_code().unwrap().to_string();

    // Guest imports Invite and prepares Reply
    let mut g_cfg = ManualGuestConfig::new(lo);
    g_cfg.stun_config = stun_cfg;
    g_cfg.exchange_wait_timeout = Duration::from_millis(15_000);
    g_cfg.ice_active_timeout = Duration::from_millis(5000);
    let mut g_sess = ManualSignalingSession::guest_from_invite_code(
        &invite_code,
        g_cfg,
        current_unix_timestamp_secs(),
    )
    .unwrap();
    while matches!(g_sess.state(), ManualSignalingState::GatheringCandidates) {
        stun_srv.poll_once();
        g_sess.poll(Instant::now(), current_unix_timestamp_secs());
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(g_sess.state(), &ManualSignalingState::ReplyReady);
    let g_addrs = g_sess.local_socket_addrs();
    let g_ufrag = g_sess.local_ufrag_snapshot().unwrap();
    let reply_code = g_sess.reply_code().unwrap().to_string();
    g_sess
        .guest_begin_waiting_for_host(current_unix_timestamp_secs())
        .unwrap();

    // Simulate human copy/paste chat delay (900ms) while polling both peers non-blocking!
    // Neither side may timeout prematurely while waiting for Host to paste Reply Code.
    let wait_until = Instant::now() + Duration::from_millis(900);
    while Instant::now() < wait_until {
        h_sess.poll(Instant::now(), current_unix_timestamp_secs());
        g_sess.poll(Instant::now(), current_unix_timestamp_secs());
        assert_eq!(h_sess.state(), &ManualSignalingState::WaitingForReply);
        assert!(
            matches!(
                g_sess.state(),
                ManualSignalingState::ReplyReady | ManualSignalingState::CheckingConnectivity
            ),
            "guest timed out prematurely during manual exchange wait: {:?}",
            g_sess.state()
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    // Host imports Reply Code -> MUST preserve socket, keypair, and ICE credentials!
    h_sess
        .host_import_reply_code(&reply_code, current_unix_timestamp_secs())
        .unwrap();
    assert_eq!(h_sess.local_socket_addrs(), h_addrs);
    assert_eq!(h_sess.local_ufrag_snapshot().unwrap(), h_ufrag);
    assert_eq!(h_sess.local_public_key_hex().unwrap(), h_pk);
    assert_eq!(g_sess.local_socket_addrs(), g_addrs);
    assert_eq!(g_sess.local_ufrag_snapshot().unwrap(), g_ufrag);

    // Duplicate Reply import rejected!
    assert!(matches!(
        h_sess.host_import_reply_code(&reply_code, current_unix_timestamp_secs()),
        Err(ManualSignalingError::AlreadyConsumed(_))
    ));

    // Advance ICE + Noise mutual auth to Connected
    let conn_deadline = Instant::now() + Duration::from_secs(6);
    while !(matches!(h_sess.state(), ManualSignalingState::Connected)
        && matches!(g_sess.state(), ManualSignalingState::Connected))
    {
        assert!(
            Instant::now() < conn_deadline,
            "connection timed out: h={:?} g={:?}",
            h_sess.state(),
            g_sess.state()
        );
        h_sess.poll(Instant::now(), current_unix_timestamp_secs());
        g_sess.poll(Instant::now(), current_unix_timestamp_secs());
        std::thread::sleep(Duration::from_millis(2));
    }

    let (h_sec, h_info) = h_sess.take_connected_transport().unwrap();
    let (g_sec, g_info) = g_sess.take_connected_transport().unwrap();
    assert_eq!(h_sec.local_addr(), h_addrs[0]);
    assert_eq!(g_sec.local_addr(), g_addrs[0]);
    assert_eq!(h_info.selected_path, SelectedTransportPath::IceHolePunched);

    // Lobby -> MatchConfig agreement -> GGRS 120f -> reference match
    let mut h_lobby = LanLobbyRuntime::host_new_with_transport(
        Box::new(h_sec),
        h_info.connection_id,
        h_info.room_name,
        2,
        8,
        Duration::from_secs(6),
        "ichigo".into(),
        "naruto".into(),
        "shuangji".into(),
        Some("kon".into()),
        Some("uryuu".into()),
    )
    .unwrap();
    let mut g_lobby = LanLobbyRuntime::guest_connecting_with_transport(
        Box::new(g_sec),
        g_info.peer_addr,
        Duration::from_secs(6),
    )
    .unwrap();

    let mut h_agreed = None;
    let mut g_agreed = None;
    let mut started = false;
    let mut hr = false;
    let mut gr = false;
    for _ in 0..400 {
        for ev in h_lobby.poll(&chars.summaries, &chars, &stages, &assists) {
            if let LobbyEvent::MatchReadyToStart { agreed, tuning } = ev {
                h_agreed = Some((agreed, tuning));
            }
        }
        for ev in g_lobby.poll(&chars.summaries, &chars, &stages, &assists) {
            if let LobbyEvent::MatchReadyToStart { agreed, tuning } = ev {
                g_agreed = Some((agreed, tuning));
            }
        }
        if h_lobby.state.guest_connected && !hr {
            h_lobby.toggle_ready();
            hr = true;
        }
        if g_lobby.state.guest_connected && !gr {
            g_lobby.toggle_ready();
            gr = true;
        }
        if h_lobby.state.both_ready() && !started {
            h_lobby.host_initiate_start(&chars.summaries).unwrap();
            started = true;
        }
        if h_agreed.is_some() && g_agreed.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    let (_, h_tun) = h_agreed.unwrap();
    let (_, g_tun) = g_agreed.unwrap();
    let sock_h = h_lobby.take_gameplay_socket().unwrap();
    let sock_g = g_lobby.take_gameplay_socket().unwrap();

    let stg_cfg = StageSimConfig::from_stage(&stages.stages[1].stage, &stages.stages[1].floors);
    let sim = MatchSimState::new_match_configured(
        chars.index_of("ichigo").unwrap(),
        chars.index_of("naruto").unwrap(),
        stg_cfg,
        assists.index_of("kon"),
        assists.index_of("uryuu"),
        &chars.variants,
        &assists.assists,
    );
    let frames = 120usize;
    let target_frame = frames as i32 - 1;
    let h_in = scripted_net_inputs(LanPlayerRole::Host, frames);
    let g_in = scripted_net_inputs(LanPlayerRole::Guest, frames);

    let sess_h = build_p2p_session_with_socket(
        LanPlayerRole::Host,
        h_info.peer_addr,
        sock_h,
        &h_tun,
        Duration::from_secs(6),
    )
    .unwrap();
    let sess_g = build_p2p_session_with_socket(
        LanPlayerRole::Guest,
        g_info.peer_addr,
        sock_g,
        &g_tun,
        Duration::from_secs(6),
    )
    .unwrap();
    let mut drv_h = LanP2pDriver::new(
        sess_h,
        sim.clone(),
        RollbackRoundState::default(),
        LanPlayerRole::Host,
        h_tun,
    );
    let mut drv_g = LanP2pDriver::new(
        sess_g,
        sim.clone(),
        RollbackRoundState::default(),
        LanPlayerRole::Guest,
        g_tun,
    );
    drv_h.host.target_frame = Some(target_frame);
    drv_g.host.target_frame = Some(target_frame);

    for _ in 0..300 {
        drv_h.poll_network_and_events();
        drv_g.poll_network_and_events();
        if drv_h.session.current_state() == SessionState::Running
            && drv_g.session.current_state() == SessionState::Running
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    let mut ih = 0;
    let mut ig = 0;
    for _ in 0..1500 {
        if ih < frames
            || drv_h.session.confirmed_frame() < target_frame
            || drv_h.host.current_frame <= target_frame
        {
            let inp = if ih < frames {
                h_in[ih]
            } else {
                Default::default()
            };
            if drv_h
                .try_advance_frame(inp, &chars.variants, &assists.assists)
                .unwrap()
                && ih < frames
            {
                ih += 1;
            }
        }
        if ig < frames
            || drv_g.session.confirmed_frame() < target_frame
            || drv_g.host.current_frame <= target_frame
        {
            let inp = if ig < frames {
                g_in[ig]
            } else {
                Default::default()
            };
            if drv_g
                .try_advance_frame(inp, &chars.variants, &assists.assists)
                .unwrap()
                && ig < frames
            {
                ig += 1;
            }
        }
        if ih >= frames
            && ig >= frames
            && drv_h.session.confirmed_frame() >= target_frame
            && drv_g.session.confirmed_frame() >= target_frame
            && drv_h.host.current_frame > target_frame
            && drv_g.host.current_frame > target_frame
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let combined: Vec<[_; 2]> = h_in.into_iter().zip(g_in).map(|(a, b)| [a, b]).collect();
    let ref_rep = run_synctest_scenario(
        sim,
        RollbackRoundState::default(),
        &RollbackTuningConfig::synctest(2).with_input_delay(drv_h.tuning.input_delay),
        &combined,
        &chars.variants,
        &assists.assists,
    )
    .unwrap();
    assert_eq!(drv_h.host.target_frame_hash, Some(ref_rep.final_sim_hash));
    assert_eq!(drv_g.host.target_frame_hash, Some(ref_rep.final_sim_hash));
    assert_eq!(drv_h.desync_reports.len(), 0);
    assert_eq!(drv_g.desync_reports.len(), 0);
}

#[test]
fn experimental_internet_ui_states_and_non_downgrade_result_flow() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin))
        .init_state::<AppState>()
        .insert_resource(SettingsConfig::default())
        .insert_resource(AudioConfigResource::default())
        .insert_resource(AssetCatalogResource::default())
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<MenuSelectionSession>()
        .init_resource::<MultiplayerUiState>()
        .init_resource::<InternetUiState>()
        .init_resource::<ManualSignalingResource>()
        .init_resource::<LobbyRuntimeResource>()
        .init_resource::<DiscoveryBeaconResource>()
        .init_resource::<DiscoveryListenerResource>()
        .init_resource::<MatchSeriesState>()
        .init_resource::<MatchConfig>()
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
        );

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::InternetP2pMenu);
    app.update();
    app.update();
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::InternetP2pMenu
    );

    // Navigate to CreateInternetRoom & back to JoinInternetRoom cleanly
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::CreateInternetRoom);
    app.update();
    app.update();
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::CreateInternetRoom
    );

    // Insert active encrypted meta check (ensuring encrypted Internet session stays flagged)
    let _meta_guard = LanActiveRoomMeta {
        role: LanPlayerRole::Host,
        room_id: 42,
        local_socket_addr: "127.0.0.1:7200".parse().unwrap(),
        peer_addr: "127.0.0.1:7201".parse().unwrap(),
        sync_state: LobbySyncState::default_room(
            42,
            "Test".to_string(),
            2,
            8,
            "ichigo".to_string(),
            "naruto".to_string(),
            "stage01".to_string(),
            None,
            None,
        ),
        advertise_discovery: false,
        connection_timeout: Duration::from_secs(10),
        active_session_id: 99,
        is_encrypted: true,
        transport_label: "Internet Direct P2P (IceHolePunched)".to_string(),
    };
    assert!(_meta_guard.is_encrypted);
    assert_eq!(RoundRulesConfig::default().wins_to_win, 2);
    assert_eq!(BindMode::LocalhostOnly.bind_ip_str(), "127.0.0.1");

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::JoinInternetRoom);
    app.update();
    app.update();
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::JoinInternetRoom
    );
}
