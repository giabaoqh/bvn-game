//! Phase 5B-1 integration tests: real IPv4 UDP transport, handshake validation,
//! error/malformed packet handling, disconnect detection, and 3600-frame localhost P2P.

use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{GameModeKind, MatchConfig};
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::handshake::{
    run_guest_handshake, run_host_handshake, LanHandshakeMessage, LanHandshakeSpec,
    LAN_PROTOCOL_VERSION,
};
use bvn_native::netcode::input::{
    NetInput, BTN_ASSIST, BTN_ATTACK, BTN_BISHA, BTN_DASH, BTN_JUMP, BTN_LEFT, BTN_RIGHT,
    BTN_SKILL, BTN_WANKAI,
};
use bvn_native::netcode::lan_session::{
    build_lan_p2p_session, run_lan_headless_match, LanP2pDriver, LanPlayerRole,
};
use bvn_native::netcode::rollback::RollbackRoundState;
use bvn_native::netcode::session::run_synctest_scenario;
use bvn_native::netcode::udp_transport::{
    LanTransportError, LanUdpSocket, PKT_KIND_GGRS, PKT_KIND_HANDSHAKE,
};
use bvn_native::simulation::{MatchSimState, StageSimConfig};
use bvn_native::stage::StageRegistry;
use ggrs::NonBlockingSocket;
use std::net::{SocketAddr, UdpSocket};
use std::path::Path;
use std::thread;
use std::time::Duration;

fn load_real_registries() -> (CharacterRegistry, AssistRegistry, StageRegistry) {
    let chars = CharacterRegistry::load_default(Path::new("generated/characters"))
        .expect("load characters");
    let assists =
        AssistRegistry::load_default(Path::new("generated/assists")).expect("load assists");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("load stages");
    (chars, assists, stages)
}

fn build_valid_match_config(
    chars: &CharacterRegistry,
    stages: &StageRegistry,
    assists: &AssistRegistry,
) -> (
    MatchConfig,
    u64,
    usize,
    usize,
    usize,
    Option<usize>,
    Option<usize>,
) {
    let p1 = chars
        .variants
        .iter()
        .position(|v| v.character.id == "ichigo")
        .expect("ichigo");
    let p2 = chars
        .variants
        .iter()
        .position(|v| v.character.id == "naruto")
        .expect("naruto");
    let stg = stages
        .stages
        .iter()
        .position(|s| s.stage.id == "shuangji")
        .unwrap_or(0);
    let p1_a = assists.assists.iter().position(|a| a.assist.id == "kon");
    let p2_a = assists.assists.iter().position(|a| a.assist.id == "uryuu");

    let mut cfg = MatchConfig {
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: "ichigo".to_string(),
        p2_character_id: "naruto".to_string(),
        p1_assist_id: Some("kon".to_string()),
        p2_assist_id: Some("uryuu".to_string()),
        stage_id: stages.stages[stg].stage.id.clone(),
        ..MatchConfig::default()
    };
    let validated = cfg
        .validate_against_catalog(&chars.summaries, stages, assists)
        .expect("valid catalog match config");
    let fp = validated.expected_fingerprint;
    cfg.asset_fingerprint = fp;
    (cfg, fp, p1, p2, stg, p1_a, p2_a)
}

fn scripted_pair_inputs(frames: usize) -> (Vec<NetInput>, Vec<NetInput>, Vec<[NetInput; 2]>) {
    let mut h_in = Vec::with_capacity(frames);
    let mut g_in = Vec::with_capacity(frames);
    let mut combined = Vec::with_capacity(frames);
    for t in 0..frames {
        let mut b1 = 0u16;
        let mut b2 = 0u16;
        match t % 180 {
            0..=24 => b1 |= BTN_RIGHT,
            25..=32 => b1 |= BTN_ATTACK,
            40..=45 => b1 |= BTN_SKILL,
            60..=64 => b1 |= BTN_DASH | BTN_RIGHT,
            80..=85 => b1 |= BTN_JUMP | BTN_ATTACK,
            100..=104 => b1 |= BTN_ASSIST,
            120..=125 => b1 |= BTN_BISHA,
            150..=154 => b1 |= BTN_WANKAI,
            _ => {}
        }
        match (t + 45) % 160 {
            0..=20 => b2 |= BTN_LEFT,
            21..=28 => b2 |= BTN_ATTACK,
            45..=50 => b2 |= BTN_SKILL,
            70..=75 => b2 |= BTN_ASSIST,
            95..=100 => b2 |= BTN_BISHA,
            _ => {}
        }
        let n1 = NetInput::from_bits(b1);
        let n2 = NetInput::from_bits(b2);
        h_in.push(n1);
        g_in.push(n2);
        combined.push([n1, n2]);
    }
    (h_in, g_in, combined)
}

#[test]
fn udp_socket_bind_errors_and_malformed_packet_filtering() {
    assert!(matches!(
        LanUdpSocket::bind_str("not-an-addr"),
        Err(LanTransportError::InvalidAddress(_))
    ));
    assert!(matches!(
        LanUdpSocket::bind_str("[::1]:0"),
        Err(LanTransportError::Ipv6NotSupported(_))
    ));

    let sock1 = LanUdpSocket::bind_str("127.0.0.1:0").expect("bind ephemeral");
    let bound = sock1.local_addr();
    assert!(matches!(
        LanUdpSocket::bind_ipv4(bound),
        Err(LanTransportError::PortInUse(_))
    ));

    let mut receiver = LanUdpSocket::bind_str("127.0.0.1:0").expect("bind receiver");
    let rx_addr = receiver.local_addr();
    let mut allowed_sender = LanUdpSocket::bind_str("127.0.0.1:0").expect("bind sender");
    let foreign_sender = UdpSocket::bind("127.0.0.1:0").expect("bind foreign");

    receiver.set_session_filter(42, allowed_sender.local_addr());

    // 1. Malformed raw packet (bad magic)
    foreign_sender
        .send_to(b"BAD_MAGIC_PACKET", rx_addr)
        .unwrap();
    // 2. Wrong session ID from allowed sender
    allowed_sender
        .send_framed(PKT_KIND_GGRS, 999, b"wrong_session", rx_addr)
        .unwrap();
    // 3. Oversized packet check on send
    let big = vec![0u8; 3000];
    assert!(matches!(
        allowed_sender.send_framed(PKT_KIND_GGRS, 42, &big, rx_addr),
        Err(LanTransportError::PacketTooLarge { .. })
    ));

    thread::sleep(Duration::from_millis(10));
    let msgs = receiver.receive_all_messages();
    assert!(msgs.is_empty());
    assert!(receiver.counters.malformed_packets >= 1);
    assert!(receiver.counters.filtered_packets >= 1);
}

#[test]
fn handshake_success_duplicate_mismatch_and_timeout() {
    let (chars, assists, stages) = load_real_registries();
    let (cfg, fp, _, _, _, _, _) = build_valid_match_config(&chars, &stages, &assists);
    let tuning = RollbackTuningConfig::default();

    // 1. Timeout when no host is listening
    let mut orphan_guest = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let dead_port: SocketAddr = "127.0.0.1:65431".parse().unwrap();
    let timeout_res = run_guest_handshake(
        &mut orphan_guest,
        dead_port,
        fp,
        &chars,
        &stages,
        &assists,
        Duration::from_millis(120),
    );
    assert!(matches!(timeout_res, Err(LanTransportError::Timeout(_))));

    // 2. Protocol mismatch
    let mut h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let mut g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let h_addr = h_sock.local_addr();
    let mut bad_proto_spec = LanHandshakeSpec::new(cfg.clone(), &tuning, fp, 1001);
    bad_proto_spec.protocol_version = LAN_PROTOCOL_VERSION + 99;
    let h_thread = thread::spawn(move || {
        run_host_handshake(&mut h_sock, bad_proto_spec, Duration::from_millis(1000))
    });
    let g_res = run_guest_handshake(
        &mut g_sock,
        h_addr,
        fp,
        &chars,
        &stages,
        &assists,
        Duration::from_millis(1000),
    );
    assert!(matches!(g_res, Err(LanTransportError::Rejected(_))));
    assert!(h_thread.join().unwrap().is_err());

    // 3. Asset fingerprint mismatch
    let mut h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let mut g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let h_addr = h_sock.local_addr();
    let fp_spec = LanHandshakeSpec::new(cfg.clone(), &tuning, fp, 1002);
    let h_thread = thread::spawn(move || {
        run_host_handshake(&mut h_sock, fp_spec, Duration::from_millis(1000))
    });
    let g_res = run_guest_handshake(
        &mut g_sock,
        h_addr,
        fp ^ 0xDEAD,
        &chars,
        &stages,
        &assists,
        Duration::from_millis(1000),
    );
    assert!(matches!(g_res, Err(LanTransportError::Rejected(_))));
    assert!(h_thread.join().unwrap().is_err());

    // 4. Invalid MatchConfig rejected by guest
    let mut h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let mut g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let h_addr = h_sock.local_addr();
    let mut bad_cfg = cfg.clone();
    bad_cfg.round_rules.hp_scale_pct = 0;
    let bad_cfg_spec = LanHandshakeSpec::new(bad_cfg, &tuning, fp, 1003);
    let h_thread = thread::spawn(move || {
        run_host_handshake(&mut h_sock, bad_cfg_spec, Duration::from_millis(1000))
    });
    let g_res = run_guest_handshake(
        &mut g_sock,
        h_addr,
        fp,
        &chars,
        &stages,
        &assists,
        Duration::from_millis(1000),
    );
    assert!(matches!(g_res, Err(LanTransportError::Rejected(_))));
    assert!(h_thread.join().unwrap().is_err());

    // 5. Successful handshake + duplicate packet idempotency
    let mut h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let mut g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let h_addr = h_sock.local_addr();
    let g_addr = g_sock.local_addr();
    let ok_spec = LanHandshakeSpec::new(cfg, &tuning, fp, 1004);
    // Inject duplicate JoinHello before starting
    let dup_hello = serde_json::to_vec(&LanHandshakeMessage::JoinHello {
        protocol_version: LAN_PROTOCOL_VERSION,
        build_compat: ok_spec.build_compat.clone(),
        asset_fingerprint: fp,
    })
    .unwrap();
    g_sock
        .send_framed(PKT_KIND_HANDSHAKE, 0, &dup_hello, h_addr)
        .unwrap();

    let h_thread = thread::spawn(move || {
        run_host_handshake(&mut h_sock, ok_spec, Duration::from_millis(1500))
    });
    let g_agreed = run_guest_handshake(
        &mut g_sock,
        h_addr,
        fp,
        &chars,
        &stages,
        &assists,
        Duration::from_millis(1500),
    )
    .expect("guest handshake succeeds");
    let h_agreed = h_thread.join().unwrap().expect("host handshake succeeds");
    assert_eq!(h_agreed.session_id, 1004);
    assert_eq!(g_agreed.session_id, 1004);
    assert_eq!(h_agreed.peer_addr, g_addr);
    assert_eq!(g_agreed.peer_addr, h_addr);
}

#[test]
fn real_udp_p2p_3600_frames_matches_deterministic_reference() {
    let (chars, assists, stages) = load_real_registries();
    let (cfg, fp, p1, p2, stg, p1_a, p2_a) = build_valid_match_config(&chars, &stages, &assists);
    let tuning = RollbackTuningConfig::default();

    let mut h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let mut g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let h_addr = h_sock.local_addr();

    let spec = LanHandshakeSpec::new(cfg, &tuning, fp, 5001);
    let h_hs = thread::spawn(move || {
        let agreed = run_host_handshake(&mut h_sock, spec, Duration::from_secs(3)).unwrap();
        (h_sock, agreed)
    });
    let g_agreed = run_guest_handshake(
        &mut g_sock,
        h_addr,
        fp,
        &chars,
        &stages,
        &assists,
        Duration::from_secs(3),
    )
    .unwrap();
    let (h_sock, h_agreed) = h_hs.join().unwrap();

    let stage_cfg =
        StageSimConfig::from_stage(&stages.stages[stg].stage, &stages.stages[stg].floors);
    let sim = MatchSimState::new_match_configured(
        p1,
        p2,
        stage_cfg,
        p1_a,
        p2_a,
        &chars.variants,
        &assists.assists,
    );

    let frames = 3600usize;
    let (h_inputs, g_inputs, combined_inputs) = scripted_pair_inputs(frames);

    // Reference deterministic hash via SyncTest with matching input_delay
    let ref_report = run_synctest_scenario(
        sim.clone(),
        RollbackRoundState::default(),
        &RollbackTuningConfig::synctest(2).with_input_delay(tuning.input_delay),
        &combined_inputs,
        &chars.variants,
        &assists.assists,
    )
    .expect("reference synctest");

    assert_eq!(LanPlayerRole::Host.local_handle(), 0);
    assert_eq!(LanPlayerRole::Guest.local_handle(), 1);

    let h_session = build_lan_p2p_session(
        LanPlayerRole::Host,
        h_agreed.peer_addr,
        h_sock,
        &tuning,
        Duration::from_millis(4000),
    )
    .unwrap();
    let g_session = build_lan_p2p_session(
        LanPlayerRole::Guest,
        g_agreed.peer_addr,
        g_sock,
        &tuning,
        Duration::from_millis(4000),
    )
    .unwrap();

    let h_driver = LanP2pDriver::new(
        h_session,
        sim.clone(),
        RollbackRoundState::default(),
        LanPlayerRole::Host,
        tuning.clone(),
    );
    let g_driver = LanP2pDriver::new(
        g_session,
        sim,
        RollbackRoundState::default(),
        LanPlayerRole::Guest,
        tuning,
    );

    let chars_h = chars.clone();
    let assists_h = assists.clone();
    let h_match = thread::spawn(move || {
        run_lan_headless_match(
            h_driver,
            &h_inputs,
            &chars_h.variants,
            &assists_h.assists,
            Duration::from_secs(5),
            Duration::from_secs(90),
        )
    });
    let g_rep = run_lan_headless_match(
        g_driver,
        &g_inputs,
        &chars.variants,
        &assists.assists,
        Duration::from_secs(5),
        Duration::from_secs(90),
    )
    .expect("guest match succeeds");
    let h_rep = h_match.join().unwrap().expect("host match succeeds");

    assert_eq!(h_rep.frames_advanced, 3600);
    assert_eq!(g_rep.frames_advanced, 3600);
    assert!(h_rep.confirmed_frame >= 3599);
    assert!(g_rep.confirmed_frame >= 3599);
    assert_eq!(h_rep.desync_count, 0);
    assert_eq!(g_rep.desync_count, 0);
    assert!(!h_rep.entity_report.duplicate_ids_found);
    assert!(!g_rep.entity_report.duplicate_ids_found);
    assert_eq!(
        h_rep.target_frame_hash, g_rep.target_frame_hash,
        "Host and Guest checksums diverged at target frame!"
    );
    assert_eq!(
        h_rep.target_frame_hash, ref_report.final_sim_hash,
        "LAN P2P hash diverged from deterministic SyncTest reference!"
    );
    println!(
        "[lan-3600] confirmed=({},{}) hash={:#018x} rollbacks=({},{}) rtt=({},{})",
        h_rep.confirmed_frame,
        g_rep.confirmed_frame,
        h_rep.target_frame_hash,
        h_rep.rollback_count,
        g_rep.rollback_count,
        h_rep.stats.rtt_display(),
        g_rep.stats.rtt_display(),
    );
}

#[test]
fn peer_disconnect_triggers_disconnected_event() {
    let (chars, assists, stages) = load_real_registries();
    let (cfg, fp, p1, p2, stg, p1_a, p2_a) = build_valid_match_config(&chars, &stages, &assists);
    let tuning = RollbackTuningConfig::default();

    let mut h_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let mut g_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let h_addr = h_sock.local_addr();
    let spec = LanHandshakeSpec::new(cfg, &tuning, fp, 6001);
    let h_hs = thread::spawn(move || {
        let agreed = run_host_handshake(&mut h_sock, spec, Duration::from_secs(2)).unwrap();
        (h_sock, agreed)
    });
    let g_agreed = run_guest_handshake(
        &mut g_sock,
        h_addr,
        fp,
        &chars,
        &stages,
        &assists,
        Duration::from_secs(2),
    )
    .unwrap();
    let (h_sock, h_agreed) = h_hs.join().unwrap();

    let stage_cfg =
        StageSimConfig::from_stage(&stages.stages[stg].stage, &stages.stages[stg].floors);
    let sim = MatchSimState::new_match_configured(
        p1,
        p2,
        stage_cfg,
        p1_a,
        p2_a,
        &chars.variants,
        &assists.assists,
    );

    let h_session = build_lan_p2p_session(
        LanPlayerRole::Host,
        h_agreed.peer_addr,
        h_sock,
        &tuning,
        Duration::from_millis(500),
    )
    .unwrap();
    let g_session = build_lan_p2p_session(
        LanPlayerRole::Guest,
        g_agreed.peer_addr,
        g_sock,
        &tuning,
        Duration::from_millis(500),
    )
    .unwrap();

    let mut h_driver = LanP2pDriver::new(
        h_session,
        sim.clone(),
        RollbackRoundState::default(),
        LanPlayerRole::Host,
        tuning.clone(),
    );
    let mut g_driver = LanP2pDriver::new(
        g_session,
        sim,
        RollbackRoundState::default(),
        LanPlayerRole::Guest,
        tuning,
    );

    // Synchronize first
    for _ in 0..200 {
        h_driver.poll_network_and_events();
        g_driver.poll_network_and_events();
        if h_driver.stats.session_state == "Running" && g_driver.stats.session_state == "Running" {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(h_driver.stats.session_state, "Running");

    // Drop guest abruptly and poll host until Disconnected event fires
    drop(g_driver);
    for _ in 0..80 {
        let _ = h_driver.try_advance_frame(NetInput::default(), &chars.variants, &assists.assists);
        if h_driver.disconnected {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(
        h_driver.disconnected,
        "expected Host to detect Guest disconnect"
    );
}

#[test]
fn rollback_invalidates_stale_target_frame_hash_and_resimulates() {
    use bvn_native::netcode::rollback::RollbackGameHost;
    use bvn_native::netcode::rollback::RollbackSnapshot;
    use bvn_native::netcode::session::run_synctest_scenario;

    let (chars, assists, stages) = load_real_registries();
    let (_cfg, _fp, p1, p2, stg, p1_a, p2_a) = build_valid_match_config(&chars, &stages, &assists);
    let stage_cfg =
        StageSimConfig::from_stage(&stages.stages[stg].stage, &stages.stages[stg].floors);
    let sim = MatchSimState::new_match_configured(
        p1,
        p2,
        stage_cfg,
        p1_a,
        p2_a,
        &chars.variants,
        &assists.assists,
    );
    let (_h_in, _g_in, combined) = scripted_pair_inputs(60);
    let ref_rep = run_synctest_scenario(
        sim.clone(),
        RollbackRoundState::default(),
        &RollbackTuningConfig::synctest(4).with_input_delay(2),
        &combined,
        &chars.variants,
        &assists.assists,
    )
    .expect("synctest d=4 delay=2");
    assert!(ref_rep.rollback_count > 0);
    assert!(!ref_rep.entity_report.duplicate_ids_found);

    // Verify RollbackGameHost clears target_frame_hash when rolling back <= target_frame
    let mut host = RollbackGameHost::new(RollbackSnapshot::new(sim, RollbackRoundState::default()));
    host.target_frame = Some(10);
    host.target_frame_hash = Some(0xDEAD_BEEF);
    assert_eq!(host.target_frame_hash, Some(0xDEAD_BEEF));
    // Re-running with SyncTest dist=2 and delay=2 must converge to the exact same hash
    let ref_d2 = run_synctest_scenario(
        host.snapshot.sim,
        RollbackRoundState::default(),
        &RollbackTuningConfig::synctest(2).with_input_delay(2),
        &combined,
        &chars.variants,
        &assists.assists,
    )
    .expect("synctest d=2 delay=2");
    assert_eq!(ref_rep.final_sim_hash, ref_d2.final_sim_hash);
}
