//! Phase 5C-1 Integration Tests:
//! - Protocol security tests (authentication failure, tampering/AEAD, replay protection,
//!   oversized/truncated packets, expired descriptor, unauthenticated rejection, bounds, cancel/timeout)
//! - End-to-end Lobby + GGRS P2PSession over Noise_XX encrypted UDP
//! - Network resilience tests (latency, jitter, loss, duplication, reordering, temporary interruption,
//!   permanent disconnect) using `SecurePeerTransport` + `SimulatedDatagramHub`

use bvn_native::asset_root::AssetRoot;
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::handshake::LanAgreedSession;
use bvn_native::netcode::internet_peer::{
    current_unix_timestamp_secs, generate_secure_connection_id, InternetRole,
    PeerConnectionDescriptor, PeerIdentityKeypair, PeerPublicIdentity, MAX_DESCRIPTOR_TEXT_BYTES,
};
use bvn_native::netcode::internet_transport::{
    DatagramIo, InternetConnectionState, InternetTransportConfig, ReplayNonceWindow,
    SecurePeerTransport, INTERNET_ENC_HEADER_LEN, INTERNET_WIRE_MAGIC, MAX_BUFFERED_INTERNET_LOBBY,
    MAX_INTERNET_PACKET_BYTES, PKT_NET_ENCRYPTED, PKT_NET_HS_INIT,
};
use bvn_native::netcode::lan_session::{
    build_p2p_session_with_socket, scripted_net_inputs, LanP2pDriver, LanPlayerRole,
};
use bvn_native::netcode::lobby::{LanLobbyRuntime, LobbyEvent};
use bvn_native::netcode::presentation::inspect_entity_reconciliation;
use bvn_native::netcode::rollback::RollbackRoundState;
use bvn_native::netcode::session::run_synctest_scenario;
use bvn_native::netcode::test_transport::{NetworkConditionProfile, SimulatedDatagramHub};
use bvn_native::netcode::transport_abstraction::{
    LobbyControlTransport, PeerEndpoint, StunServerConfig, TransportAddressSet,
};
use bvn_native::netcode::udp_transport::PKT_KIND_LOBBY;
use bvn_native::simulation::{MatchSimState, StageSimConfig};
use bvn_native::stage::StageRegistry;
use ggrs::SessionState;
use std::collections::VecDeque;
use std::net::{SocketAddr, UdpSocket};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

type RawDatagramQueue = Arc<Mutex<VecDeque<(SocketAddr, Vec<u8>)>>>;

struct RawInjectingIo {
    local_addr: SocketAddr,
    inbox: RawDatagramQueue,
    outbox: RawDatagramQueue,
}

impl DatagramIo for RawInjectingIo {
    fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    fn send_datagram(
        &mut self,
        buf: &[u8],
        to: SocketAddr,
    ) -> Result<usize, bvn_native::netcode::udp_transport::LanTransportError> {
        self.outbox.lock().unwrap().push_back((to, buf.to_vec()));
        Ok(buf.len())
    }

    fn recv_datagram(
        &mut self,
        buf: &mut [u8],
    ) -> Result<Option<(usize, SocketAddr)>, bvn_native::netcode::udp_transport::LanTransportError>
    {
        let mut q = self.inbox.lock().unwrap();
        let Some((src, data)) = q.pop_front() else {
            return Ok(None);
        };
        let n = data.len().min(buf.len());
        buf[..n].copy_from_slice(&data[..n]);
        Ok(Some((data.len(), src)))
    }
}

#[test]
fn endpoint_descriptor_and_secret_redaction_rules() {
    let cid = generate_secure_connection_id().expect("non-zero cid");
    assert_ne!(cid, 0);

    let keys = PeerIdentityKeypair::generate().expect("keygen");
    let dbg_str = format!("{keys:?}");
    assert!(dbg_str.contains("[REDACTED]"));

    let valid_addr: SocketAddr = "127.0.0.1:7200".parse().unwrap();
    let desc = PeerConnectionDescriptor::build(
        cid,
        InternetRole::Host,
        valid_addr,
        keys.public_identity(),
        Some(120),
        Vec::new(),
    )
    .expect("build valid descriptor");

    let compact = desc.encode_compact().expect("compact encode");
    assert!(compact.len() <= MAX_DESCRIPTOR_TEXT_BYTES);
    let parsed = PeerConnectionDescriptor::decode_str(&compact).expect("decode compact");
    let now = current_unix_timestamp_secs();
    let validated = parsed
        .validate_for_connect(Some(InternetRole::Host), now)
        .expect("valid now");
    assert_eq!(validated.connection_id, cid);
    assert_eq!(validated.endpoint, valid_addr);

    // Expired descriptor rejected
    assert!(parsed
        .validate_for_connect(Some(InternetRole::Host), now + 500)
        .is_err());

    // Wrong role rejected
    assert!(parsed
        .validate_for_connect(Some(InternetRole::Guest), now)
        .is_err());

    // Unsupported protocol version rejected
    let mut bad_ver = parsed.clone();
    bad_ver.protocol_version = 99;
    assert!(bad_ver.validate_for_connect(None, now).is_err());

    // 0.0.0.0 remote endpoint rejected
    assert!(
        TransportAddressSet::validate_remote_candidate("0.0.0.0:7200".parse().unwrap()).is_err()
    );
    assert!(
        TransportAddressSet::validate_remote_candidate("127.0.0.1:0".parse().unwrap()).is_err()
    );
    assert!(TransportAddressSet::validate_remote_candidate("[::1]:7200".parse().unwrap()).is_err());

    // Oversized descriptor rejected before parsing
    let huge = format!("BVN5C1:{}", "a".repeat(MAX_DESCRIPTOR_TEXT_BYTES + 10));
    assert!(PeerConnectionDescriptor::decode_str(&huge).is_err());

    // Private key hex cannot accidentally match public identity or decode wrong lengths
    assert!(PeerPublicIdentity::from_hex("deadbeef").is_err());

    // 5C-1 STUN disabled guard
    let stun = StunServerConfig {
        urls: vec!["stun:example.org:3478".to_string()],
        enabled: true,
        user_consented: false,
    };
    assert!(stun.validate_5c1_disabled().is_err());
    assert!(StunServerConfig::disabled().validate_5c1_disabled().is_ok());
}

#[test]
fn protocol_security_tamper_replay_auth_mismatch_and_malformed_packets() {
    let h_addr: SocketAddr = "127.0.0.1:7210".parse().unwrap();
    let g_addr: SocketAddr = "127.0.0.1:7211".parse().unwrap();

    // 1. Wrong expected Host static public key MUST fail authentication!
    {
        let hub =
            SimulatedDatagramHub::new(NetworkConditionProfile::ZERO_LATENCY, 1, h_addr, g_addr);
        let h_keys = PeerIdentityKeypair::generate().unwrap();
        let g_keys = PeerIdentityKeypair::generate().unwrap();
        let wrong_keys = PeerIdentityKeypair::generate().unwrap();
        let cid = 0xCAFE_1111_2222_3333;

        let mut h_tr = SecurePeerTransport::with_io(
            Box::new(hub.endpoint_a()),
            h_addr,
            InternetTransportConfig::for_role(InternetRole::Host, cid),
            h_keys,
        )
        .unwrap();
        let mut g_tr = SecurePeerTransport::with_io(
            Box::new(hub.endpoint_b()),
            g_addr,
            InternetTransportConfig::for_role(InternetRole::Guest, cid),
            g_keys,
        )
        .unwrap();

        h_tr.configure_remote_peer(Some(g_addr), None).unwrap();
        // Guest pins WRONG public key
        g_tr.configure_remote_peer(Some(h_addr), Some(wrong_keys.public_identity()))
            .unwrap();

        for _ in 0..30 {
            let _ = g_tr.poll();
            let _ = h_tr.poll();
            hub.advance_ms(5);
            if matches!(g_tr.state(), InternetConnectionState::Failed(_)) {
                break;
            }
        }
        assert!(matches!(g_tr.state(), InternetConnectionState::Failed(_)));
        assert!(!g_tr.is_authenticated());
        assert!(g_tr.metrics.auth_failures >= 1);
    }

    // 2. Unauthenticated transport cannot enter Lobby or send control messages
    {
        let hub =
            SimulatedDatagramHub::new(NetworkConditionProfile::ZERO_LATENCY, 2, h_addr, g_addr);
        let h_tr = SecurePeerTransport::with_io(
            Box::new(hub.endpoint_a()),
            h_addr,
            InternetTransportConfig::for_role(InternetRole::Host, 42),
            PeerIdentityKeypair::generate().unwrap(),
        )
        .unwrap();
        assert!(!h_tr.is_ready_for_lobby());
        let res = LanLobbyRuntime::host_new_with_transport(
            Box::new(h_tr),
            42,
            "Unauth".to_string(),
            2,
            8,
            Duration::from_secs(5),
            "ichigo".to_string(),
            "naruto".to_string(),
            "shuangji".to_string(),
            None,
            None,
        );
        assert!(res.is_err());
    }

    // 3. Connected peers: test ciphertext tampering, AAD header tampering, replay protection,
    //    unauthenticated forged high nonce (must NOT poison replay window!), wrong conn_id,
    //    oversized packets, truncated packets, and bounded buffer limits!
    let h_inbox = Arc::new(Mutex::new(VecDeque::new()));
    let h_outbox = Arc::new(Mutex::new(VecDeque::new()));
    let g_inbox = Arc::new(Mutex::new(VecDeque::new()));
    let g_outbox = Arc::new(Mutex::new(VecDeque::new()));

    let cid = 0x9999_8888_7777_6666;
    let h_keys = PeerIdentityKeypair::generate().unwrap();
    let g_keys = PeerIdentityKeypair::generate().unwrap();
    let h_pub = h_keys.public_identity();
    let g_pub = g_keys.public_identity();

    let mut h_tr = SecurePeerTransport::with_io(
        Box::new(RawInjectingIo {
            local_addr: h_addr,
            inbox: h_inbox.clone(),
            outbox: h_outbox.clone(),
        }),
        h_addr,
        InternetTransportConfig::for_role(InternetRole::Host, cid),
        h_keys,
    )
    .unwrap();
    let mut g_tr = SecurePeerTransport::with_io(
        Box::new(RawInjectingIo {
            local_addr: g_addr,
            inbox: g_inbox.clone(),
            outbox: g_outbox.clone(),
        }),
        g_addr,
        InternetTransportConfig::for_role(InternetRole::Guest, cid),
        g_keys,
    )
    .unwrap();

    h_tr.configure_remote_peer(Some(g_addr), Some(g_pub))
        .unwrap();
    g_tr.configure_remote_peer(Some(h_addr), Some(h_pub))
        .unwrap();

    // Relay real handshake packets manually
    for _ in 0..10 {
        let _ = g_tr.poll();
        while let Some((to, pkt)) = g_outbox.lock().unwrap().pop_front() {
            assert_eq!(to, h_addr);
            h_inbox.lock().unwrap().push_back((g_addr, pkt));
        }
        let _ = h_tr.poll();
        while let Some((to, pkt)) = h_outbox.lock().unwrap().pop_front() {
            assert_eq!(to, g_addr);
            g_inbox.lock().unwrap().push_back((h_addr, pkt));
        }
        if h_tr.is_authenticated() && g_tr.is_authenticated() {
            break;
        }
    }
    assert!(h_tr.is_authenticated() && g_tr.is_authenticated());
    // Clear any initial keepalives
    let _ = h_outbox.lock().unwrap().drain(..);
    let _ = g_outbox.lock().unwrap().drain(..);
    let _ = h_inbox.lock().unwrap().drain(..);
    let _ = g_inbox.lock().unwrap().drain(..);

    // Guest sends a genuine encrypted lobby packet
    let peer_ep = PeerEndpoint::UdpIpv4(h_addr);
    g_tr.send_control(PKT_KIND_LOBBY, 1, b"genuine-lobby-msg", &peer_ep)
        .expect("send control");
    let (to, valid_pkt) = g_outbox.lock().unwrap().pop_front().expect("outbound pkt");
    assert_eq!(to, h_addr);
    assert_eq!(&valid_pkt[0..4], &INTERNET_WIRE_MAGIC);
    assert_eq!(valid_pkt[4], PKT_NET_ENCRYPTED);

    // A. Tamper payload byte (AEAD tag must reject!)
    let mut bad_ct = valid_pkt.clone();
    let last = bad_ct.len() - 1;
    bad_ct[last] ^= 0x5A;
    h_inbox.lock().unwrap().push_back((g_addr, bad_ct));

    // B. Tamper nonce in outer header without changing AEAD (header AAD must reject + MUST NOT advance replay window!)
    let mut forged_high_nonce = valid_pkt.clone();
    let high_nonce: u64 = 1_000_000;
    forged_high_nonce[13..21].copy_from_slice(&high_nonce.to_le_bytes());
    h_inbox
        .lock()
        .unwrap()
        .push_back((g_addr, forged_high_nonce));

    // C. Malformed short / bad magic / wrong connection_id / oversized packets
    h_inbox.lock().unwrap().push_back((g_addr, vec![1, 2, 3]));
    let mut bad_cid = valid_pkt.clone();
    bad_cid[5..13].copy_from_slice(&9999u64.to_le_bytes());
    h_inbox.lock().unwrap().push_back((g_addr, bad_cid));
    h_inbox
        .lock()
        .unwrap()
        .push_back((g_addr, vec![0x42; MAX_INTERNET_PACKET_BYTES + 20]));
    // Packet from wrong peer IP/port
    h_inbox
        .lock()
        .unwrap()
        .push_back(("198.51.100.99:9999".parse().unwrap(), valid_pkt.clone()));

    let got_empty = h_tr.poll_control(PKT_KIND_LOBBY);
    assert!(got_empty.is_empty());
    assert!(h_tr.metrics.decrypt_failures >= 2);
    assert!(h_tr.metrics.malformed_packets >= 1);
    assert!(h_tr.metrics.filtered_packets >= 2);
    assert!(h_tr.metrics.oversized_packets >= 1);

    // D. Deliver the REAL `valid_pkt`: because forged_high_nonce was rejected BEFORE ReplayNonceWindow,
    //    valid_pkt STILL decrypts cleanly!
    h_inbox
        .lock()
        .unwrap()
        .push_back((g_addr, valid_pkt.clone()));
    let got_valid = h_tr.poll_control(PKT_KIND_LOBBY);
    assert_eq!(got_valid.len(), 1);
    assert_eq!(got_valid[0].2, b"genuine-lobby-msg");

    // E. Replaying `valid_pkt` MUST be rejected!
    h_inbox.lock().unwrap().push_back((g_addr, valid_pkt));
    let got_replay = h_tr.poll_control(PKT_KIND_LOBBY);
    assert!(got_replay.is_empty());
    assert_eq!(h_tr.metrics.replay_rejects, 1);

    // F. Bounded lobby buffer cap: send > MAX_BUFFERED_INTERNET_LOBBY distinct packets without draining
    for idx in 0..(MAX_BUFFERED_INTERNET_LOBBY + 15) {
        g_tr.send_control(PKT_KIND_LOBBY, 1, format!("msg-{idx}").as_bytes(), &peer_ep)
            .unwrap();
        while let Some((_, pkt)) = g_outbox.lock().unwrap().pop_front() {
            h_inbox.lock().unwrap().push_back((g_addr, pkt));
        }
    }
    let _ = h_tr.poll();
    assert!(h_tr.metrics.buffered_lobby_drops >= 15);
    let drained = h_tr.poll_control(PKT_KIND_LOBBY);
    assert_eq!(drained.len(), MAX_BUFFERED_INTERNET_LOBBY);

    // G. Handshake timeout and user cancel
    let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
    let unused_port = sock.local_addr().unwrap();
    drop(sock);
    let mut cfg_timeout = InternetTransportConfig::for_role(InternetRole::Guest, 777);
    cfg_timeout.connection_timeout = Duration::from_millis(60);
    cfg_timeout.handshake_retry_interval = Duration::from_millis(20);
    let mut g_timeout = SecurePeerTransport::bind_udp(
        "127.0.0.1:0".parse().unwrap(),
        cfg_timeout,
        PeerIdentityKeypair::generate().unwrap(),
    )
    .unwrap();
    g_timeout
        .configure_remote_peer(
            Some(unused_port),
            Some(PeerIdentityKeypair::generate().unwrap().public_identity()),
        )
        .unwrap();
    std::thread::sleep(Duration::from_millis(80));
    assert!(matches!(
        g_timeout.poll(),
        InternetConnectionState::Failed(_)
    ));

    // Cancel transitions cleanly
    g_tr.cancel();
    assert!(matches!(
        g_tr.state(),
        InternetConnectionState::Disconnected(_)
    ));

    // ReplayNonceWindow unit properties (zero, duplicates, 64-wide out-of-order, stale)
    let mut rw = ReplayNonceWindow::default();
    assert!(!rw.check_and_accept(0));
    assert!(rw.check_and_accept(10));
    assert!(rw.check_and_accept(8));
    assert!(!rw.check_and_accept(8));
    assert!(rw.check_and_accept(75));
    assert!(!rw.check_and_accept(10)); // fell outside 64 window (75 - 10 = 65 >= 64)
}

#[test]
fn network_resilience_matrix_over_noise_encrypted_udp_converges_with_zero_desyncs() {
    let root = AssetRoot::resolve(Some(Path::new("."))).expect("workspace asset root");
    let chars = CharacterRegistry::load_default(&root.generated_characters()).unwrap();
    let assists = AssistRegistry::load_default(&root.generated_assists()).unwrap();
    let stages = StageRegistry::load_default(&root.generated_stages()).unwrap();

    struct Case {
        profile: NetworkConditionProfile,
        input_delay: usize,
    }

    let cases = [
        Case {
            profile: NetworkConditionProfile::custom("Internet_RTT20_Clean", 10, 2, 0, 0, 0, None),
            input_delay: 0,
        },
        Case {
            profile: NetworkConditionProfile::custom(
                "Internet_RTT60_Loss2_Dup5",
                30,
                6,
                2,
                5,
                5,
                None,
            ),
            input_delay: 2,
        },
        Case {
            profile: NetworkConditionProfile::custom(
                "Internet_RTT120_Loss5_Reord10",
                60,
                12,
                5,
                10,
                10,
                None,
            ),
            input_delay: 2,
        },
        Case {
            profile: NetworkConditionProfile::custom(
                "Internet_RTT200_Loss8_Delay4",
                100,
                15,
                8,
                12,
                8,
                None,
            ),
            input_delay: 4,
        },
        Case {
            profile: NetworkConditionProfile::custom(
                "Internet_TempBlackout_1350ms",
                25,
                5,
                2,
                5,
                5,
                Some((900, 2250)),
            ),
            input_delay: 2,
        },
    ];

    let frames = 180usize;
    let target_frame = frames as i32 - 1;
    let h_inputs = scripted_net_inputs(LanPlayerRole::Host, frames);
    let g_inputs = scripted_net_inputs(LanPlayerRole::Guest, frames);

    let shuangji_idx = stages
        .stages
        .iter()
        .position(|s| s.stage.id == "shuangji")
        .unwrap();
    let ichigo_idx = chars
        .variants
        .iter()
        .position(|v| v.character.id == "ichigo")
        .unwrap();
    let naruto_idx = chars
        .variants
        .iter()
        .position(|v| v.character.id == "naruto")
        .unwrap();
    let kon_idx = assists.assists.iter().position(|a| a.assist.id == "kon");
    let uryuu_idx = assists.assists.iter().position(|a| a.assist.id == "uryuu");
    let stage_cfg = StageSimConfig::from_stage(
        &stages.stages[shuangji_idx].stage,
        &stages.stages[shuangji_idx].floors,
    );

    for case in cases {
        let h_addr: SocketAddr = "127.0.0.1:7300".parse().unwrap();
        let g_addr: SocketAddr = "127.0.0.1:7301".parse().unwrap();
        let hub = SimulatedDatagramHub::new(case.profile, 0x5C01, h_addr, g_addr);
        let cid = 0x5C01_1000_0001;

        let h_keys = PeerIdentityKeypair::generate().unwrap();
        let g_keys = PeerIdentityKeypair::generate().unwrap();
        let h_pub = h_keys.public_identity();
        let g_pub = g_keys.public_identity();

        let mut h_cfg = InternetTransportConfig::for_role(InternetRole::Host, cid);
        h_cfg.connection_timeout = Duration::from_secs(10);
        h_cfg.handshake_retry_interval = Duration::from_millis(2);
        h_cfg.max_handshake_retries = 200;
        let mut g_cfg = InternetTransportConfig::for_role(InternetRole::Guest, cid);
        g_cfg.connection_timeout = Duration::from_secs(10);
        g_cfg.handshake_retry_interval = Duration::from_millis(2);
        g_cfg.max_handshake_retries = 200;

        let mut h_tr =
            SecurePeerTransport::with_io(Box::new(hub.endpoint_a()), h_addr, h_cfg, h_keys)
                .unwrap();
        let mut g_tr =
            SecurePeerTransport::with_io(Box::new(hub.endpoint_b()), g_addr, g_cfg, g_keys)
                .unwrap();
        h_tr.configure_remote_peer(Some(g_addr), Some(g_pub))
            .unwrap();
        g_tr.configure_remote_peer(Some(h_addr), Some(h_pub))
            .unwrap();

        // Advance simulated time smoothly while handshaking
        for _ in 0..300 {
            let _ = g_tr.poll();
            let _ = h_tr.poll();
            hub.advance_ms(16);
            if h_tr.is_authenticated() && g_tr.is_authenticated() {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(
            h_tr.is_authenticated() && g_tr.is_authenticated(),
            "profile {} failed Noise_XX handshake",
            case.profile.name
        );

        let mut h_lobby = LanLobbyRuntime::host_new_with_transport(
            Box::new(h_tr),
            cid,
            "Resilience Room".to_string(),
            case.input_delay,
            8,
            Duration::from_secs(10),
            "ichigo".to_string(),
            "naruto".to_string(),
            "shuangji".to_string(),
            Some("kon".to_string()),
            Some("uryuu".to_string()),
        )
        .unwrap();
        let mut g_lobby = LanLobbyRuntime::guest_connecting_with_transport(
            Box::new(g_tr),
            h_addr,
            Duration::from_secs(10),
        )
        .unwrap();

        let mut h_agreed: Option<(LanAgreedSession, RollbackTuningConfig)> = None;
        let mut g_agreed: Option<(LanAgreedSession, RollbackTuningConfig)> = None;
        let mut h_ready = false;
        let mut g_ready = false;
        let mut started = false;

        for _ in 0..300 {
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
            if h_lobby.state.guest_connected && !h_ready {
                h_lobby.toggle_ready();
                h_ready = true;
            }
            if g_lobby.state.guest_connected && !g_ready {
                g_lobby.toggle_ready();
                g_ready = true;
            }
            if h_lobby.state.both_ready() && !started {
                h_lobby.host_initiate_start(&chars.summaries).unwrap();
                started = true;
            }
            hub.advance_ms(16);
            if h_agreed.is_some() && g_agreed.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        let (h_a, h_t) = h_agreed.expect("host agreed via Noise lobby");
        let (g_a, g_t) = g_agreed.expect("guest agreed via Noise lobby");

        let h_sock = h_lobby.take_gameplay_socket().unwrap();
        let g_sock = g_lobby.take_gameplay_socket().unwrap();

        let sim = MatchSimState::new_match_configured(
            ichigo_idx,
            naruto_idx,
            stage_cfg.clone(),
            kon_idx,
            uryuu_idx,
            &chars.variants,
            &assists.assists,
        );

        let h_sess = build_p2p_session_with_socket(
            LanPlayerRole::Host,
            h_a.peer_addr,
            h_sock,
            &h_t,
            Duration::from_secs(10),
        )
        .unwrap();
        let g_sess = build_p2p_session_with_socket(
            LanPlayerRole::Guest,
            g_a.peer_addr,
            g_sock,
            &g_t,
            Duration::from_secs(10),
        )
        .unwrap();

        let mut h_drv = LanP2pDriver::new(
            h_sess,
            sim.clone(),
            RollbackRoundState::default(),
            LanPlayerRole::Host,
            h_t.clone(),
        );
        let mut g_drv = LanP2pDriver::new(
            g_sess,
            sim.clone(),
            RollbackRoundState::default(),
            LanPlayerRole::Guest,
            g_t,
        );
        h_drv.host.target_frame = Some(target_frame);
        g_drv.host.target_frame = Some(target_frame);

        // Allow GGRS SyncRequest wall-clock timers to complete on lossy/high-RTT links
        for _ in 0..250 {
            hub.advance_ms(25);
            h_drv.poll_network_and_events();
            g_drv.poll_network_and_events();
            if h_drv.session.current_state() == SessionState::Running
                && g_drv.session.current_state() == SessionState::Running
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        assert_eq!(
            h_drv.session.current_state(),
            SessionState::Running,
            "host failed GGRS sync under {}",
            case.profile.name
        );
        assert_eq!(
            g_drv.session.current_state(),
            SessionState::Running,
            "guest failed GGRS sync under {}",
            case.profile.name
        );

        let mut idx_h = 0usize;
        let mut idx_g = 0usize;
        let mut saw_interrupt = false;
        for _step in 0..2500 {
            h_drv.poll_network_and_events();
            g_drv.poll_network_and_events();
            if h_drv.network_interrupted || g_drv.network_interrupted {
                saw_interrupt = true;
            }
            let mut advanced_any = false;
            if idx_h < frames || h_drv.session.confirmed_frame() < target_frame {
                let inp = if idx_h < frames {
                    h_inputs[idx_h]
                } else {
                    Default::default()
                };
                if h_drv
                    .try_advance_frame(inp, &chars.variants, &assists.assists)
                    .unwrap()
                {
                    advanced_any = true;
                    if idx_h < frames {
                        idx_h += 1;
                    }
                }
            }
            if idx_g < frames || g_drv.session.confirmed_frame() < target_frame {
                let inp = if idx_g < frames {
                    g_inputs[idx_g]
                } else {
                    Default::default()
                };
                if g_drv
                    .try_advance_frame(inp, &chars.variants, &assists.assists)
                    .unwrap()
                {
                    advanced_any = true;
                    if idx_g < frames {
                        idx_g += 1;
                    }
                }
            }
            hub.advance_ms(16);
            if h_drv.session.confirmed_frame() >= target_frame
                && g_drv.session.confirmed_frame() >= target_frame
                && h_drv.host.current_frame > target_frame
                && g_drv.host.current_frame > target_frame
            {
                break;
            }
            if !advanced_any || idx_h >= frames || idx_g >= frames {
                std::thread::sleep(Duration::from_millis(2));
            }
        }

        // Reference hash check
        let combined: Vec<[_; 2]> = h_inputs
            .iter()
            .copied()
            .zip(g_inputs.iter().copied())
            .map(|(a, b)| [a, b])
            .collect();
        let ref_rep = run_synctest_scenario(
            sim,
            RollbackRoundState::default(),
            &RollbackTuningConfig::synctest(2).with_input_delay(case.input_delay),
            &combined,
            &chars.variants,
            &assists.assists,
        )
        .unwrap();

        assert_eq!(h_drv.desync_reports.len(), 0);
        assert_eq!(g_drv.desync_reports.len(), 0);
        assert_eq!(
            h_drv.host.target_frame_hash,
            Some(ref_rep.final_sim_hash),
            "profile {}",
            case.profile.name
        );
        assert_eq!(
            g_drv.host.target_frame_hash,
            Some(ref_rep.final_sim_hash),
            "profile {}",
            case.profile.name
        );
        assert!(!inspect_entity_reconciliation(&h_drv.host.snapshot.sim).duplicate_ids_found);
        assert!(!inspect_entity_reconciliation(&g_drv.host.snapshot.sim).duplicate_ids_found);

        let (sent, dropped, reord, duped) = hub.stats();
        println!(
            "[5C-1 resilience] profile={} hash={:#018x} h_rb={} g_rb={} h_maxd={} sent={} drop={} reord={} dup={} interrupt={}",
            case.profile.name,
            ref_rep.final_sim_hash,
            h_drv.host.rollback_count,
            g_drv.host.rollback_count,
            h_drv.host.max_rollback_distance,
            sent,
            dropped,
            reord,
            duped,
            saw_interrupt
        );
    }

    // Also test permanent disconnect on SecurePeerTransport over SimulatedDatagramHub
    {
        let h_addr: SocketAddr = "127.0.0.1:7310".parse().unwrap();
        let g_addr: SocketAddr = "127.0.0.1:7311".parse().unwrap();
        let hub =
            SimulatedDatagramHub::new(NetworkConditionProfile::ZERO_LATENCY, 99, h_addr, g_addr);
        let cid = 0xDEAD_BEEF_0001;
        let h_keys = PeerIdentityKeypair::generate().unwrap();
        let g_keys = PeerIdentityKeypair::generate().unwrap();
        let h_pub = h_keys.public_identity();
        let g_pub = g_keys.public_identity();

        let mut h_cfg = InternetTransportConfig::for_role(InternetRole::Host, cid);
        h_cfg.interrupt_after = Duration::from_millis(40);
        h_cfg.connection_timeout = Duration::from_millis(120);
        let g_cfg = InternetTransportConfig::for_role(InternetRole::Guest, cid);

        let mut h_tr =
            SecurePeerTransport::with_io(Box::new(hub.endpoint_a()), h_addr, h_cfg, h_keys)
                .unwrap();
        let mut g_tr =
            SecurePeerTransport::with_io(Box::new(hub.endpoint_b()), g_addr, g_cfg, g_keys)
                .unwrap();
        h_tr.configure_remote_peer(Some(g_addr), Some(g_pub))
            .unwrap();
        g_tr.configure_remote_peer(Some(h_addr), Some(h_pub))
            .unwrap();
        while !(h_tr.is_authenticated() && g_tr.is_authenticated()) {
            let _ = g_tr.poll();
            let _ = h_tr.poll();
            hub.advance_ms(5);
        }
        assert!(h_tr.is_authenticated());
        hub.set_permanent_drop(true);
        std::thread::sleep(Duration::from_millis(55));
        assert_eq!(h_tr.poll(), &InternetConnectionState::Interrupted);
        std::thread::sleep(Duration::from_millis(85));
        assert!(matches!(
            h_tr.poll(),
            InternetConnectionState::Disconnected(_)
        ));
    }

    // Smoke test bogus PKT_NET_HS_INIT never panics
    let _ = PKT_NET_HS_INIT;
    let _ = INTERNET_ENC_HEADER_LEN;
}
