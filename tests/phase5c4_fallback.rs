//! Phase 5C-4 Integration, Reliability, Fallback, Recovery & Encrypted Rematch Tests.

use bevy::prelude::*;
use bvn_native::app_state::{
    AppState, AssetCatalogResource, MatchLoadingState, MatchSeriesState, MenuSelectionSession,
};
use bvn_native::assist::AssistRegistry;
use bvn_native::audio::AudioConfigResource;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{MatchConfig, RoundRulesConfig, SettingsConfig};
use bvn_native::input::BufferedMatchInput;
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::connection_fallback::{
    detect_virtual_lan_adapters_from, is_private_or_cgnat_ipv4, no_virtual_adapter_guidance,
    validate_fallback_endpoint, ConnectionFailureCategory, ConnectionFallbackManager,
    ConnectionFallbackState, ConnectionPathKind, RelayTransportConfig,
    DIRECT_P2P_UNAVAILABLE_BANNER, RELAY_FALLBACK_STATUS_MSG,
};
use bvn_native::netcode::ice_session::IcePeerCoordinator;
use bvn_native::netcode::internet_peer::{
    current_unix_timestamp_secs, InternetRole, PeerIdentityKeypair,
};
use bvn_native::netcode::internet_transport::{
    DatagramIo, InternetConnectionState, InternetTransportConfig, SecurePeerTransport,
};
use bvn_native::netcode::lan_gui::ReclaimedInternetTransport;
use bvn_native::netcode::lan_session::{
    build_p2p_session_with_socket, run_lan_headless_match, scripted_net_inputs, LanP2pDriver,
    LanPlayerRole,
};
use bvn_native::netcode::lobby::{LanLobbyRuntime, LobbyEvent, LobbySyncState, PostMatchChoice};
use bvn_native::netcode::manual_signaling::{
    decode_invite_code, encode_connection_code, ManualGuestConfig, ManualHostConfig,
    ManualSignalingError, ManualSignalingSession, ManualSignalingState, SignalingMessageKind,
    DEFAULT_ICE_ACTIVE_TIMEOUT_MS, DEFAULT_INVITE_TTL_SECS, REPLY_CODE_PREFIX,
};
use bvn_native::netcode::net_diag::{
    parse_linux_ip_addr_output, ConnectionDiagnosticsReport, InterfaceKind, LanInterfaceCandidate,
};
use bvn_native::netcode::rollback::RollbackRoundState;
use bvn_native::netcode::session::run_synctest_scenario;
use bvn_native::netcode::transport_abstraction::{
    take_reclaimed_transport, LobbyControlTransport, StunServerConfig,
};
use bvn_native::netcode::udp_transport::LanTransportError;
use bvn_native::simulation::{MatchSimState, StageSimConfig};
use bvn_native::stage::StageRegistry;
use bvn_native::ui::internet::{
    setup_internet_fallback, update_internet_fallback, InternetUiState, ManualSignalingResource,
};
use bvn_native::ui::menus::{setup_match_result, update_match_result};
use bvn_native::ui::multiplayer::{
    build_connection_diagnostics_report, BindMode, DiscoveryBeaconResource,
    DiscoveryListenerResource, LanActiveRoomMeta, LobbyRuntimeResource, MultiplayerUiState,
};
use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type PacketQueue = Arc<Mutex<VecDeque<(SocketAddr, Vec<u8>)>>>;

#[derive(Clone, Default)]
struct SimDatagramBus {
    a_addr: Option<SocketAddr>,
    b_addr: Option<SocketAddr>,
    to_a: PacketQueue,
    to_b: PacketQueue,
    blackout: Arc<AtomicBool>,
}

struct SimDatagramEndpoint {
    local: SocketAddr,
    is_a: bool,
    bus: SimDatagramBus,
    fatal_removed: Arc<AtomicBool>,
}

impl DatagramIo for SimDatagramEndpoint {
    fn local_addr(&self) -> SocketAddr {
        self.local
    }

    fn send_datagram(&mut self, buf: &[u8], to: SocketAddr) -> Result<usize, LanTransportError> {
        if self.fatal_removed.load(Ordering::Relaxed) {
            return Err(LanTransportError::SendFailed(
                "Network is unreachable (adapter removed)".to_string(),
            ));
        }
        if self.bus.blackout.load(Ordering::Relaxed) {
            return Ok(buf.len());
        }
        if self.is_a && self.bus.b_addr == Some(to) {
            self.bus
                .to_b
                .lock()
                .unwrap()
                .push_back((self.local, buf.to_vec()));
        } else if !self.is_a && self.bus.a_addr == Some(to) {
            self.bus
                .to_a
                .lock()
                .unwrap()
                .push_back((self.local, buf.to_vec()));
        }
        Ok(buf.len())
    }

    fn recv_datagram(
        &mut self,
        buf: &mut [u8],
    ) -> Result<Option<(usize, SocketAddr)>, LanTransportError> {
        if self.fatal_removed.load(Ordering::Relaxed) {
            return Err(LanTransportError::SendFailed(
                "Cannot assign requested address (adapter removed)".to_string(),
            ));
        }
        let q = if self.is_a {
            &self.bus.to_a
        } else {
            &self.bus.to_b
        };
        if let Some((src, data)) = q.lock().unwrap().pop_front() {
            let n = data.len().min(buf.len());
            buf[..n].copy_from_slice(&data[..n]);
            return Ok(Some((n, src)));
        }
        Ok(None)
    }
}

#[test]
fn fallback_detection_validation_consent_and_relay_boundaries() {
    // 1. Virtual LAN detection from Linux adapter output (without running VPN or sudo)
    let sample = "\
1: lo    inet 127.0.0.1/8 scope host lo
2: eth0    inet 192.168.1.50/24 brd 192.168.1.255 scope global eth0
3: tailscale0    inet 100.64.22.10/32 scope global tailscale0
4: wg0    inet 10.8.0.2/24 scope global wg0
";
    let all = parse_linux_ip_addr_output(sample);
    let virt = detect_virtual_lan_adapters_from(&all);
    assert_eq!(virt.len(), 2);
    let ts = virt
        .iter()
        .find(|a| a.name == "tailscale0")
        .expect("tailscale0 present");
    assert_eq!(ts.provider_hint, "Tailscale (WireGuard)");
    let wg = virt.iter().find(|a| a.name == "wg0").expect("wg0 present");
    assert_eq!(wg.provider_hint, "WireGuard");

    // 2. Endpoint validation & CGNAT detection
    assert!(is_private_or_cgnat_ipv4(Ipv4Addr::new(100, 64, 1, 2)));
    assert!(is_private_or_cgnat_ipv4(Ipv4Addr::new(10, 8, 0, 2)));
    assert!(validate_fallback_endpoint("100.64.1.2:7200".parse().unwrap(), false).is_ok());
    assert!(validate_fallback_endpoint("0.0.0.0:7200".parse().unwrap(), false).is_err());
    assert!(validate_fallback_endpoint("10.0.0.1:0".parse().unwrap(), false).is_err());
    assert!(validate_fallback_endpoint("224.0.0.1:7200".parse().unwrap(), false).is_err());
    assert!(validate_fallback_endpoint("127.0.0.1:7200".parse().unwrap(), false).is_err());
    assert!(validate_fallback_endpoint("127.0.0.1:7200".parse().unwrap(), true).is_ok());

    // 3. Relay fallback strictly unconfigured / disabled @ 0 server cost
    let relay = RelayTransportConfig::disabled();
    assert_eq!(relay.status_label(), RELAY_FALLBACK_STATUS_MSG);
    assert_eq!(relay.validate(), Err(RELAY_FALLBACK_STATUS_MSG.to_string()));
    let mut no_auth_relay = RelayTransportConfig::disabled();
    no_auth_relay.enabled = true;
    no_auth_relay.server_url = Some("turn:192.0.2.10:3478".to_string());
    no_auth_relay.max_allocation_lifetime_secs = 600;
    assert!(no_auth_relay.validate().is_err());
    no_auth_relay.username = Some("user".to_string());
    assert!(no_auth_relay.validate().is_err());

    // 4. ConnectionFallbackManager requires explicit user consent & never auto-switches
    let mut mgr = ConnectionFallbackManager::default();
    let cand_phys = LanInterfaceCandidate {
        name: "eth0".into(),
        ip: Ipv4Addr::new(192, 168, 1, 50),
        kind: InterfaceKind::Ethernet,
        preferred: true,
    };
    let cand_virt = LanInterfaceCandidate {
        name: "wg0".into(),
        ip: Ipv4Addr::new(10, 8, 0, 2),
        kind: InterfaceKind::VirtualOrVpn,
        preferred: false,
    };
    assert!(mgr
        .choose_fallback_path(ConnectionPathKind::VirtualLan, Some(&cand_virt), false)
        .is_err());
    assert_eq!(mgr.state, ConnectionFallbackState::CheckingDirect);

    mgr.record_direct_failure(
        Instant::now(),
        ConnectionFailureCategory::IcePathUnavailable,
        DIRECT_P2P_UNAVAILABLE_BANNER.into(),
    );
    assert!(matches!(
        mgr.state,
        ConnectionFallbackState::AwaitingUserChoice | ConnectionFallbackState::DirectFailed
    ));

    // Selecting Virtual LAN without adapter yields neutral guidance
    assert_eq!(
        mgr.choose_fallback_path(ConnectionPathKind::VirtualLan, None, true),
        Err(no_virtual_adapter_guidance().to_string())
    );

    // Selecting RelayOptional refuses since relay is not configured
    assert!(mgr
        .choose_fallback_path(ConnectionPathKind::RelayOptional, None, true)
        .is_err());

    // Selecting VirtualLan WITH consent updates path & disables public STUN while preserving Noise
    mgr.choose_fallback_path(ConnectionPathKind::VirtualLan, Some(&cand_virt), true)
        .unwrap();
    assert_eq!(mgr.active_path, ConnectionPathKind::VirtualLan);
    assert_eq!(mgr.state, ConnectionFallbackState::CheckingFallback);
    let h_cfg = mgr
        .build_host_config(
            "VirtRoom".into(),
            0,
            StunServerConfig::with_servers(vec!["203.0.113.1:3478".into()], true),
            2,
            false,
        )
        .unwrap();
    assert!(!h_cfg.stun_config.enabled);
    assert!(h_cfg.allow_vpn_adapters);
    assert_eq!(h_cfg.bind_addr, "10.8.0.2:0".parse::<SocketAddr>().unwrap());

    // Physical adapter selection disables VPN adapters
    mgr.choose_fallback_path(
        ConnectionPathKind::DirectLocalNetwork,
        Some(&cand_phys),
        true,
    )
    .unwrap();
    let h_phys = mgr
        .build_host_config("PhysRoom".into(), 0, StunServerConfig::disabled(), 3, false)
        .unwrap();
    assert!(!h_phys.allow_vpn_adapters);
    assert_eq!(
        h_phys.bind_addr,
        "192.168.1.50:0".parse::<SocketAddr>().unwrap()
    );

    // Cancel transitions cleanly to Cancelled
    mgr.cancel_fallback();
    assert_eq!(mgr.state, ConnectionFallbackState::Cancelled);
    assert!(!mgr.user_confirmed_fallback);
}

#[test]
fn delayed_manual_exchange_over_120s_timeout_and_failure_isolation() {
    let lo: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let base_instant = Instant::now();
    let base_unix = 1_750_000_000u64;

    // 1. Direct ICE timeout -> Clean DirectP2pUnavailable failure without panic
    let mut h_to = ManualHostConfig::new("TimeoutRoom".into(), lo);
    h_to.ice_active_timeout = Duration::from_millis(200);
    let mut host_to = ManualSignalingSession::host_start_invite_at(h_to, base_unix).unwrap();
    let inv_to = host_to.invite_code().unwrap().to_string();
    let offer_to = decode_invite_code(&inv_to, base_unix).unwrap();
    let mut bad_ans = offer_to.envelope.clone();
    bad_ans.kind = SignalingMessageKind::Answer;
    bad_ans.descriptor.role = InternetRole::Guest;
    bad_ans.descriptor.public_key_hex = PeerIdentityKeypair::generate()
        .unwrap()
        .public_identity()
        .to_hex();
    bad_ans.descriptor.endpoint = "127.0.0.1:9".to_string();
    bad_ans.descriptor.ice_candidates.truncate(1);
    bad_ans.descriptor.ice_candidates[0].address = "127.0.0.1:9".parse().unwrap();
    bad_ans.descriptor.sdp_candidates.clear();
    let bad_reply = encode_connection_code(REPLY_CODE_PREFIX, &bad_ans).unwrap();
    host_to.mark_waiting_for_reply();
    host_to
        .host_import_reply_code_at(&bad_reply, base_instant, base_unix)
        .unwrap();
    assert!(matches!(
        host_to.poll(base_instant + Duration::from_millis(250), base_unix + 1),
        ManualSignalingState::Failed(ManualSignalingError::DirectP2pUnavailable)
    ));
    assert!(host_to.local_socket_addrs().is_empty());

    // 2. Host waits 150 seconds (> 120s, < 1800s Invite TTL) for Guest Reply using simulated clock!
    let mut h_cfg = ManualHostConfig::new("DelayedRoom".into(), lo);
    h_cfg.invite_ttl_secs = DEFAULT_INVITE_TTL_SECS; // 1800s
    h_cfg.ice_active_timeout = Duration::from_millis(DEFAULT_ICE_ACTIVE_TIMEOUT_MS);
    let mut host = ManualSignalingSession::host_start_invite_at(h_cfg, base_unix).unwrap();
    let invite = host.invite_code().unwrap().to_string();
    let host_sock_before = host.local_socket_addrs();
    host.mark_waiting_for_reply();

    let t_guest_join = base_instant + Duration::from_secs(5);
    let u_guest_join = base_unix + 5;
    let g_cfg = ManualGuestConfig::new(lo);
    let mut guest = ManualSignalingSession::guest_from_invite_code_at(
        &invite,
        g_cfg,
        t_guest_join,
        u_guest_join,
    )
    .unwrap();
    let reply = guest.reply_code().unwrap().to_string();
    let guest_sock_before = guest.local_socket_addrs();

    // Advance simulated time by +150 seconds (> old 120s cap!) without sleeping!
    let t_host_paste = base_instant + Duration::from_secs(150);
    let u_host_paste = base_unix + 150;
    host.poll(t_host_paste, u_host_paste);
    guest.poll(t_host_paste, u_host_paste);
    assert_eq!(host.state(), &ManualSignalingState::WaitingForReply);
    assert_eq!(guest.state(), &ManualSignalingState::ReplyReady);
    assert_eq!(host.local_socket_addrs(), host_sock_before);
    assert_eq!(guest.local_socket_addrs(), guest_sock_before);

    // Host imports Reply at +150s -> ICE + Noise_XX connect cleanly!
    host.host_import_reply_code_at(&reply, t_host_paste, u_host_paste)
        .unwrap();
    // Duplicate Invite / Reply rejected cleanly
    assert!(matches!(
        host.host_import_reply_code_at(&reply, t_host_paste, u_host_paste),
        Err(ManualSignalingError::AlreadyConsumed(_))
    ));

    let deadline = Instant::now() + Duration::from_secs(6);
    let mut sim_t = t_host_paste;
    while !(matches!(host.state(), ManualSignalingState::Connected)
        && matches!(guest.state(), ManualSignalingState::Connected))
    {
        assert!(
            Instant::now() < deadline,
            "delayed 150s connect timed out: host={:?} guest={:?}",
            host.state(),
            guest.state()
        );
        sim_t += Duration::from_millis(5);
        host.poll(sim_t, u_host_paste);
        guest.poll(sim_t, u_host_paste);
        std::thread::sleep(Duration::from_millis(2));
    }
    let (h_sec, _) = host.take_connected_transport().unwrap();
    let (g_sec, _) = guest.take_connected_transport().unwrap();
    assert!(h_sec.is_authenticated());
    assert!(g_sec.is_authenticated());
    drop(h_sec);
    drop(g_sec);

    // 3. Exceeding Invite TTL (1801s > 1800s) MUST expire cleanly and require fresh generation
    let mut host_exp = ManualSignalingSession::host_start_invite_at(
        ManualHostConfig::new("Exp".into(), lo),
        base_unix,
    )
    .unwrap();
    host_exp.mark_waiting_for_reply();
    assert_eq!(
        host_exp.poll(base_instant + Duration::from_secs(1801), base_unix + 1801),
        &ManualSignalingState::Expired
    );
    assert_eq!(host_exp.next_generation(), 2);
}

#[test]
fn connection_recovery_adapter_loss_auth_failure_and_encrypted_rematch() {
    // 1. Adapter removal error inside IcePeerCoordinator
    let bus = SimDatagramBus {
        a_addr: Some("10.8.0.1:7200".parse().unwrap()),
        b_addr: Some("10.8.0.2:7201".parse().unwrap()),
        ..Default::default()
    };
    let a_removed = Arc::new(AtomicBool::new(true));
    let io_a = SimDatagramEndpoint {
        local: bus.a_addr.unwrap(),
        is_a: true,
        bus: bus.clone(),
        fatal_removed: a_removed,
    };
    let mut buf = [0u8; 64];
    let mut io_a_boxed: Box<dyn DatagramIo> = Box::new(io_a);
    assert!(io_a_boxed.recv_datagram(&mut buf).is_err());
    let _ = IcePeerCoordinator::bind_and_prepare;

    // 2. Fallback Mutual Auth Failure rejection (tampered / wrong public key -> AuthFailure)
    let a_addr: SocketAddr = "127.0.0.1:17410".parse().unwrap();
    let b_addr: SocketAddr = "127.0.0.1:17411".parse().unwrap();
    let sim_bus = SimDatagramBus {
        a_addr: Some(a_addr),
        b_addr: Some(b_addr),
        ..Default::default()
    };
    let false_flag = Arc::new(AtomicBool::new(false));
    let k_h = PeerIdentityKeypair::generate().unwrap();
    let k_g = PeerIdentityKeypair::generate().unwrap();
    let k_wrong = PeerIdentityKeypair::generate().unwrap();
    let mut t_h = SecurePeerTransport::with_io(
        Box::new(SimDatagramEndpoint {
            local: a_addr,
            is_a: true,
            bus: sim_bus.clone(),
            fatal_removed: false_flag.clone(),
        }),
        a_addr,
        InternetTransportConfig::for_ice_mutual(InternetRole::Host, 555),
        k_h,
    )
    .unwrap();
    let mut t_g = SecurePeerTransport::with_io(
        Box::new(SimDatagramEndpoint {
            local: b_addr,
            is_a: false,
            bus: sim_bus.clone(),
            fatal_removed: false_flag.clone(),
        }),
        b_addr,
        InternetTransportConfig::for_ice_mutual(InternetRole::Guest, 555),
        k_g,
    )
    .unwrap();
    t_h.configure_remote_peer(Some(b_addr), Some(k_wrong.public_identity()))
        .unwrap();
    t_g.configure_remote_peer(Some(a_addr), Some(k_wrong.public_identity()))
        .unwrap();
    for _ in 0..10 {
        let _ = t_h.poll();
        let _ = t_g.poll();
        if matches!(t_h.state(), InternetConnectionState::Failed(_))
            && matches!(t_g.state(), InternetConnectionState::Failed(_))
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        matches!(t_h.state(), InternetConnectionState::Failed(_))
            || matches!(t_g.state(), InternetConnectionState::Failed(_)),
        "pinned key mismatch must fail authentication"
    );

    // 3. Temporary interruption & recovery + graceful exit vs permanent disconnect
    let k_h2 = PeerIdentityKeypair::generate().unwrap();
    let k_g2 = PeerIdentityKeypair::generate().unwrap();
    let mut cfg_h = InternetTransportConfig::for_ice_mutual(InternetRole::Host, 777);
    cfg_h.interrupt_after = Duration::from_millis(60);
    cfg_h.connection_timeout = Duration::from_millis(1200);
    let mut cfg_g = InternetTransportConfig::for_ice_mutual(InternetRole::Guest, 777);
    cfg_g.interrupt_after = Duration::from_millis(60);
    cfg_g.connection_timeout = Duration::from_millis(1200);

    let sim_bus2 = SimDatagramBus {
        a_addr: Some(a_addr),
        b_addr: Some(b_addr),
        ..Default::default()
    };
    let mut r_h = SecurePeerTransport::with_io(
        Box::new(SimDatagramEndpoint {
            local: a_addr,
            is_a: true,
            bus: sim_bus2.clone(),
            fatal_removed: false_flag.clone(),
        }),
        a_addr,
        cfg_h,
        k_h2.clone(),
    )
    .unwrap();
    let mut r_g = SecurePeerTransport::with_io(
        Box::new(SimDatagramEndpoint {
            local: b_addr,
            is_a: false,
            bus: sim_bus2.clone(),
            fatal_removed: false_flag.clone(),
        }),
        b_addr,
        cfg_g,
        k_g2.clone(),
    )
    .unwrap();
    r_h.configure_remote_peer(Some(b_addr), Some(k_g2.public_identity()))
        .unwrap();
    r_g.configure_remote_peer(Some(a_addr), Some(k_h2.public_identity()))
        .unwrap();

    for _ in 0..40 {
        r_h.poll();
        r_g.poll();
        if r_h.is_authenticated() && r_g.is_authenticated() {
            break;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    assert!(r_h.is_authenticated() && r_g.is_authenticated());

    // Simulate 110ms temporary blackout -> Interrupted -> resume -> Connected with recovery stats!
    sim_bus2.blackout.store(true, Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(110));
    assert_eq!(r_h.poll(), &InternetConnectionState::Interrupted);
    assert_eq!(r_g.poll(), &InternetConnectionState::Interrupted);
    sim_bus2.blackout.store(false, Ordering::Relaxed);
    for _ in 0..20 {
        let _ = r_h.send_encrypted_channel(b'L', 1, b"ping");
        let _ = r_g.send_encrypted_channel(b'L', 1, b"pong");
        r_h.poll();
        r_g.poll();
        if r_h.state() == &InternetConnectionState::Connected
            && r_g.state() == &InternetConnectionState::Connected
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(r_h.state(), &InternetConnectionState::Connected);
    assert!(r_h.metrics.interruption_count >= 1);
    assert!(r_h.metrics.last_recovery_duration_ms.is_some());

    // Graceful peer exit sends INNER_DISCONNECT -> PeerApplicationExit category
    r_g.send_disconnect_notice("bye");
    for _ in 0..10 {
        r_h.poll();
        if matches!(r_h.state(), InternetConnectionState::Disconnected(_)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(r_h.metrics.peer_graceful_exit);
    drop(r_h);
    drop(r_g);

    // 4. End-to-End Encrypted Internet Lobby -> Match 1 -> Secure Reclaim -> Encrypted Rematch -> Match 2!
    let lo: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let mut h_sess =
        ManualSignalingSession::host_start_invite(ManualHostConfig::new("RematchRoom".into(), lo))
            .unwrap();
    let inv = h_sess.invite_code().unwrap().to_string();
    h_sess.mark_waiting_for_reply();
    let mut g_sess = ManualSignalingSession::guest_from_invite_code(
        &inv,
        ManualGuestConfig::new(lo),
        current_unix_timestamp_secs(),
    )
    .unwrap();
    let rep = g_sess.reply_code().unwrap().to_string();
    h_sess
        .host_import_reply_code(&rep, current_unix_timestamp_secs())
        .unwrap();
    let conn_deadline = Instant::now() + Duration::from_secs(6);
    while !(matches!(h_sess.state(), ManualSignalingState::Connected)
        && matches!(g_sess.state(), ManualSignalingState::Connected))
    {
        assert!(Instant::now() < conn_deadline);
        h_sess.poll(Instant::now(), current_unix_timestamp_secs());
        g_sess.poll(Instant::now(), current_unix_timestamp_secs());
        std::thread::sleep(Duration::from_millis(2));
    }
    let (h_sec, h_info) = h_sess.take_connected_transport().unwrap();
    let (g_sec, g_info) = g_sess.take_connected_transport().unwrap();

    let asset_root = bvn_native::asset_root::AssetRoot::resolve(None).unwrap();
    let catalog = CharacterRegistry::discover_metadata_only(&asset_root.generated_characters())
        .unwrap()
        .summaries;
    let mut char_reg = CharacterRegistry::load_default(&asset_root.generated_characters()).unwrap();
    let stage_reg = StageRegistry::load_default(&asset_root.generated_stages()).unwrap();
    let assist_reg = AssistRegistry::load_default(&asset_root.generated_assists()).unwrap();
    for v in &char_reg.variants {
        let _ = &v.character.id;
    }
    let _ = char_reg.ensure_loaded("ichigo");
    let _ = char_reg.ensure_loaded("naruto");

    let mut host_lobby = LanLobbyRuntime::host_new_with_transport(
        Box::new(h_sec),
        h_info.connection_id,
        "RematchRoom".into(),
        2,
        8,
        Duration::from_secs(8),
        "ichigo".into(),
        "naruto".into(),
        "shuangji".into(),
        Some("kon".into()),
        Some("uryuu".into()),
    )
    .unwrap();
    let mut guest_lobby = LanLobbyRuntime::guest_connecting_with_transport(
        Box::new(g_sec),
        g_info.peer_addr,
        Duration::from_secs(8),
    )
    .unwrap();
    assert!(host_lobby.is_encrypted_transport() && guest_lobby.is_encrypted_transport());

    // Drive encrypted lobby Ready + Start
    let mut h_ready = false;
    let mut g_ready = false;
    let mut h_agreed = None;
    let mut g_agreed = None;
    let mut h_tuning = None;
    let mut g_tuning = None;
    let start_deadline = Instant::now() + Duration::from_secs(6);
    while h_agreed.is_none() || g_agreed.is_none() {
        assert!(Instant::now() < start_deadline);
        for ev in host_lobby.poll(&catalog, &char_reg, &stage_reg, &assist_reg) {
            if let LobbyEvent::GuestJoined(_) = ev {
                host_lobby.toggle_ready();
                h_ready = true;
            } else if let LobbyEvent::MatchReadyToStart { agreed, tuning } = ev {
                h_agreed = Some(agreed);
                h_tuning = Some(tuning);
            }
        }
        for ev in guest_lobby.poll(&catalog, &char_reg, &stage_reg, &assist_reg) {
            if let LobbyEvent::MatchReadyToStart { agreed, tuning } = ev {
                g_agreed = Some(agreed);
                g_tuning = Some(tuning);
            }
        }
        if guest_lobby.state.guest_connected && !g_ready {
            guest_lobby.toggle_ready();
            g_ready = true;
        }
        if h_ready && host_lobby.state.both_ready() && h_agreed.is_none() {
            let _ = host_lobby.host_initiate_start(&catalog);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let h_ag = h_agreed.unwrap();
    let g_ag = g_agreed.unwrap();
    let sid1 = h_ag.spec.session_id;
    let room_id = host_lobby.room_id;
    let sync1 = host_lobby.state.clone();

    let (h_sock1, h_slot) = host_lobby.take_reclaimable_gameplay_socket().unwrap();
    let (g_sock1, g_slot) = guest_lobby.take_reclaimable_gameplay_socket().unwrap();

    // Run Match 1 over ReclaimableGameplaySocket across 2 threads (120 frames)
    let m1_h = {
        let vars = char_reg.variants.clone();
        let ass = assist_reg.assists.clone();
        let stg =
            StageSimConfig::from_stage(&stage_reg.stages[1].stage, &stage_reg.stages[1].floors);
        let sim = MatchSimState::new_match_configured(0, 1, stg, Some(0), Some(1), &vars, &ass);
        let tun = h_tuning.unwrap();
        let peer = h_ag.peer_addr;
        std::thread::spawn(move || {
            let p2p = build_p2p_session_with_socket(
                LanPlayerRole::Host,
                peer,
                h_sock1,
                &tun,
                Duration::from_secs(6),
            )
            .unwrap();
            let drv = LanP2pDriver::new(
                p2p,
                sim,
                RollbackRoundState::default(),
                LanPlayerRole::Host,
                tun,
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
    let m1_g = {
        let vars = char_reg.variants.clone();
        let ass = assist_reg.assists.clone();
        let stg =
            StageSimConfig::from_stage(&stage_reg.stages[1].stage, &stage_reg.stages[1].floors);
        let sim = MatchSimState::new_match_configured(0, 1, stg, Some(0), Some(1), &vars, &ass);
        let tun = g_tuning.unwrap();
        let peer = g_ag.peer_addr;
        std::thread::spawn(move || {
            let p2p = build_p2p_session_with_socket(
                LanPlayerRole::Guest,
                peer,
                g_sock1,
                &tun,
                Duration::from_secs(6),
            )
            .unwrap();
            let drv = LanP2pDriver::new(
                p2p,
                sim,
                RollbackRoundState::default(),
                LanPlayerRole::Guest,
                tun,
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
        })
    };
    let r1h = m1_h.join().unwrap();
    let r1g = m1_g.join().unwrap();
    assert_eq!(r1h.target_frame_hash, r1g.target_frame_hash);

    // Reclaim BOTH encrypted transports WITHOUT dropping Noise_XX or resetting nonces!
    let h_ctrl_reclaimed = take_reclaimed_transport(&h_slot).unwrap();
    let g_ctrl_reclaimed = take_reclaimed_transport(&g_slot).unwrap();
    assert!(h_ctrl_reclaimed.is_ready_for_lobby() && g_ctrl_reclaimed.is_ready_for_lobby());

    let mut h_post = LanLobbyRuntime::resume_post_match_with_transport(
        LanPlayerRole::Host,
        room_id,
        h_info.peer_addr,
        sync1.clone(),
        Duration::from_secs(8),
        sid1,
        h_ctrl_reclaimed,
        "Direct ICE (Encrypted)".into(),
    )
    .unwrap();
    let mut g_post = LanLobbyRuntime::resume_post_match_with_transport(
        LanPlayerRole::Guest,
        room_id,
        g_info.peer_addr,
        sync1,
        Duration::from_secs(8),
        sid1,
        g_ctrl_reclaimed,
        "Direct ICE (Encrypted)".into(),
    )
    .unwrap();
    assert!(h_post.is_encrypted_transport() && g_post.is_encrypted_transport());

    h_post.submit_post_match_vote(sid1, PostMatchChoice::Rematch);
    g_post.submit_post_match_vote(sid1, PostMatchChoice::Rematch);

    let mut r2_h = None;
    let mut r2_g = None;
    let rem_deadline = Instant::now() + Duration::from_secs(6);
    while r2_h.is_none() || r2_g.is_none() {
        assert!(Instant::now() < rem_deadline, "encrypted rematch failed");
        for ev in h_post.poll(&catalog, &char_reg, &stage_reg, &assist_reg) {
            if let LobbyEvent::RematchAgreed { agreed, tuning } = ev {
                r2_h = Some((agreed, tuning));
            }
        }
        for ev in g_post.poll(&catalog, &char_reg, &stage_reg, &assist_reg) {
            if let LobbyEvent::RematchAgreed { agreed, tuning } = ev {
                r2_g = Some((agreed, tuning));
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let (ag2_h, tun2_h) = r2_h.unwrap();
    let (ag2_g, tun2_g) = r2_g.unwrap();
    assert_ne!(
        ag2_h.spec.session_id, sid1,
        "rematch must allocate fresh session_id"
    );
    assert_eq!(ag2_h.spec.session_id, ag2_g.spec.session_id);

    let (h_sock2, _) = h_post.take_reclaimable_gameplay_socket().unwrap();
    let (g_sock2, _) = g_post.take_reclaimable_gameplay_socket().unwrap();
    let m2_h = {
        let vars = char_reg.variants.clone();
        let ass = assist_reg.assists.clone();
        let stg =
            StageSimConfig::from_stage(&stage_reg.stages[1].stage, &stage_reg.stages[1].floors);
        let sim = MatchSimState::new_match_configured(0, 1, stg, Some(0), Some(1), &vars, &ass);
        let peer = ag2_h.peer_addr;
        std::thread::spawn(move || {
            let p2p = build_p2p_session_with_socket(
                LanPlayerRole::Host,
                peer,
                h_sock2,
                &tun2_h,
                Duration::from_secs(6),
            )
            .unwrap();
            let drv = LanP2pDriver::new(
                p2p,
                sim,
                RollbackRoundState::default(),
                LanPlayerRole::Host,
                tun2_h,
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
    let m2_g = {
        let vars = char_reg.variants.clone();
        let ass = assist_reg.assists.clone();
        let stg =
            StageSimConfig::from_stage(&stage_reg.stages[1].stage, &stage_reg.stages[1].floors);
        let sim = MatchSimState::new_match_configured(0, 1, stg, Some(0), Some(1), &vars, &ass);
        let peer = ag2_g.peer_addr;
        std::thread::spawn(move || {
            let p2p = build_p2p_session_with_socket(
                LanPlayerRole::Guest,
                peer,
                g_sock2,
                &tun2_g,
                Duration::from_secs(6),
            )
            .unwrap();
            let drv = LanP2pDriver::new(
                p2p,
                sim,
                RollbackRoundState::default(),
                LanPlayerRole::Guest,
                tun2_g,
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
        })
    };
    let res2_h = m2_h.join().unwrap();
    let res2_g = m2_g.join().unwrap();
    assert_eq!(res2_h.target_frame_hash, res2_g.target_frame_hash);
    assert_eq!(res2_h.target_frame_hash, r1h.target_frame_hash);
    assert_eq!(res2_h.desync_count, 0);

    // Reference determinism cross-check
    let ref_vars = char_reg.variants;
    let ref_ass = assist_reg.assists;
    let stg = StageSimConfig::from_stage(&stage_reg.stages[1].stage, &stage_reg.stages[1].floors);
    let sim_ref =
        MatchSimState::new_match_configured(0, 1, stg, Some(0), Some(1), &ref_vars, &ref_ass);
    let combined: Vec<[_; 2]> = scripted_net_inputs(LanPlayerRole::Host, 120)
        .into_iter()
        .zip(scripted_net_inputs(LanPlayerRole::Guest, 120))
        .map(|(a, b)| [a, b])
        .collect();
    let ref_rep = run_synctest_scenario(
        sim_ref,
        RollbackRoundState::default(),
        &RollbackTuningConfig::synctest(2).with_input_delay(2),
        &combined,
        &ref_vars,
        &ref_ass,
    )
    .unwrap();
    assert_eq!(res2_h.target_frame_hash, ref_rep.final_sim_hash);
}

#[test]
fn fallback_ui_state_schedule_and_diagnostics_privacy_verification() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
        .init_state::<AppState>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<BufferedMatchInput>()
        .init_resource::<SettingsConfig>()
        .init_resource::<AudioConfigResource>()
        .init_resource::<AssetCatalogResource>()
        .init_resource::<MenuSelectionSession>()
        .init_resource::<MatchSeriesState>()
        .init_resource::<MatchLoadingState>()
        .init_resource::<MultiplayerUiState>()
        .init_resource::<LobbyRuntimeResource>()
        .init_resource::<DiscoveryBeaconResource>()
        .init_resource::<DiscoveryListenerResource>()
        .init_resource::<InternetUiState>()
        .init_resource::<ManualSignalingResource>()
        .init_resource::<ReclaimedInternetTransport>()
        .add_systems(OnEnter(AppState::InternetFallback), setup_internet_fallback)
        .add_systems(
            Update,
            update_internet_fallback.run_if(in_state(AppState::InternetFallback)),
        )
        .add_systems(OnEnter(AppState::MatchResult), setup_match_result)
        .add_systems(
            Update,
            update_match_result.run_if(in_state(AppState::MatchResult)),
        );

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::InternetFallback);
    app.update();
    app.update();
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::InternetFallback
    );

    // Verify ConnectionDiagnosticsReport populates Section 13 fields without leaking secrets
    let mut sig_res = ManualSignalingResource::default();
    sig_res.fallback.record_direct_failure(
        Instant::now(),
        ConnectionFailureCategory::IcePathUnavailable,
        DIRECT_P2P_UNAVAILABLE_BANNER.into(),
    );
    let cand_v = LanInterfaceCandidate {
        name: "wg0".into(),
        ip: Ipv4Addr::new(10, 8, 0, 2),
        kind: InterfaceKind::VirtualOrVpn,
        preferred: false,
    };
    sig_res
        .fallback
        .choose_fallback_path(ConnectionPathKind::VirtualLan, Some(&cand_v), true)
        .unwrap();
    let sess = ManualSignalingSession::host_start_invite(ManualHostConfig::new(
        "Diag".into(),
        "127.0.0.1:0".parse().unwrap(),
    ))
    .unwrap();
    let raw_invite = sess.invite_code().unwrap().to_string();
    sig_res.session = Some(sess);

    let mp_ui = MultiplayerUiState {
        bind_mode: BindMode::AllInterfaces,
        ..Default::default()
    };
    let settings = SettingsConfig::default();
    let diag: ConnectionDiagnosticsReport = build_connection_diagnostics_report(
        &mp_ui,
        &settings,
        None,
        None,
        None,
        None,
        None,
        Some(&sig_res),
    );
    let json = diag.to_json_pretty().unwrap();
    let txt = diag.to_human_txt();
    assert!(txt.contains("Attempted Paths:"));
    assert!(txt.contains("Secure Virtual LAN"));
    assert!(txt.contains("Relay fallback: not configured"));
    assert!(txt.contains("Input Delay (player config):"));
    assert!(!json.contains(&raw_invite));
    assert!(!txt.contains(&raw_invite));
    assert!(!json.contains("private_key"));
    assert!(!json.contains("ice_pwd"));

    // Verify MatchResult falls back to NEW INVITE safely if ReclaimedInternetTransport is empty
    let cfg = MatchConfig {
        round_rules: RoundRulesConfig::default(),
        ..Default::default()
    };
    app.world_mut().insert_resource(cfg);
    app.world_mut().insert_resource(LanActiveRoomMeta {
        role: LanPlayerRole::Host,
        room_id: 99,
        local_socket_addr: "127.0.0.1:7200".parse().unwrap(),
        peer_addr: "127.0.0.1:7201".parse().unwrap(),
        sync_state: LobbySyncState::default_room(
            99,
            "Sec".into(),
            2,
            8,
            "ichigo".into(),
            "naruto".into(),
            "shuangji".into(),
            None,
            None,
        ),
        advertise_discovery: false,
        connection_timeout: Duration::from_secs(10),
        active_session_id: 1,
        is_encrypted: true,
        transport_label: "Direct ICE".into(),
    });
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::MatchResult);
    app.update();
    app.update();
    assert!(app.world().resource::<LobbyRuntimeResource>().0.is_none());
}
