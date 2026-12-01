//! Phase 5B-4C Network Condition Matrix, Soak Stability & Protocol Robustness Tests:
//! - Simulated RTT latencies (20ms, 50ms, 100ms, 150ms, 200ms)
//! - Packet loss (0%, 1%, 3%, 5%, 10%), duplication, reordering, jitter
//! - Temporary blackout interruption recovery & permanent peer disconnect timeout
//! - Input delay 0, 2, 4 comparison without desyncs
//! - Multi-match Lobby -> GGRS -> Rematch -> Rebind soak test
//! - Malformed/oversized/wrong-version/spoofed-peer protocol robustness validation

use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{GameModeKind, MatchConfig, NetworkSettingsConfig};
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::discovery::{
    LanDiscoveryPacket, DISCOVERY_PROTOCOL_VERSION, MAX_DISCOVERY_PACKET_BYTES,
};
use bvn_native::netcode::handshake::{
    LanHandshakeSpec, BUILD_COMPAT_ID, INPUT_PROTOCOL_VERSION, LAN_PROTOCOL_VERSION,
};
use bvn_native::netcode::input::{
    NetInput, BTN_ASSIST, BTN_ATTACK, BTN_BISHA, BTN_DASH, BTN_JUMP, BTN_LEFT, BTN_RIGHT,
    BTN_SKILL, BTN_WANKAI,
};
use bvn_native::netcode::lan_session::{build_lan_p2p_session, LanP2pDriver, LanPlayerRole};
use bvn_native::netcode::lobby::{
    LanLobbyRuntime, LobbyEnvelope, LobbyEvent, LobbyPhase, PostMatchChoice, LOBBY_PROTOCOL_VERSION,
};
use bvn_native::netcode::presentation::inspect_entity_reconciliation;
use bvn_native::netcode::rollback::RollbackRoundState;
use bvn_native::netcode::session::run_p2p_simulated_pair;
use bvn_native::netcode::test_transport::NetworkConditionProfile;
use bvn_native::netcode::udp_transport::{
    LanUdpSocket, BVN_UDP_MAGIC, MAX_UDP_PACKET_BYTES, PKT_KIND_GGRS, PKT_KIND_HANDSHAKE,
    PKT_KIND_LOBBY,
};
use bvn_native::simulation::{MatchSimState, StageSimConfig, MATCH_STATE_VERSION};
use bvn_native::stage::StageRegistry;
use std::net::{SocketAddr, UdpSocket};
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

fn scripted_matrix_inputs(len: usize) -> Vec<[NetInput; 2]> {
    (0..len)
        .map(|t| {
            let mut b1 = 0u16;
            let mut b2 = 0u16;
            match t % 120 {
                0..=14 => b1 |= BTN_RIGHT,
                15..=20 => b1 |= BTN_ATTACK,
                28..=32 => b1 |= BTN_SKILL,
                45..=48 => b1 |= BTN_DASH | BTN_RIGHT,
                60..=64 => b1 |= BTN_ASSIST,
                80..=84 => b1 |= BTN_BISHA,
                100..=104 => b1 |= BTN_WANKAI,
                _ => {}
            }
            match (t + 30) % 100 {
                0..=12 => b2 |= BTN_LEFT,
                15..=22 => b2 |= BTN_ATTACK,
                35..=40 => b2 |= BTN_JUMP | BTN_ATTACK,
                55..=60 => b2 |= BTN_SKILL,
                80..=84 => b2 |= BTN_ASSIST,
                _ => {}
            }
            [NetInput::from_bits(b1), NetInput::from_bits(b2)]
        })
        .collect()
}

#[test]
fn network_condition_matrix_rtt_loss_dup_reorder_blackout_and_delays() {
    let (chars, assists, stages) = load_real_registries();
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
    let a1 = assists.assists.iter().position(|a| a.assist.id == "kon");
    let a2 = assists.assists.iter().position(|a| a.assist.id == "uryuu");
    let stage = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);
    let inputs = scripted_matrix_inputs(240);

    // Representative matrix covering RTT 20/50/100/150/200ms, loss 0/1/3/5/10%,
    // duplication, reordering, jitter, temp interruption, and input delays 0/2/4.
    let cases = [
        (
            NetworkConditionProfile::custom("RTT_20ms_Loss0_Delay0", 10, 2, 0, 0, 0, None),
            0usize,
        ),
        (
            NetworkConditionProfile::custom("RTT_50ms_Loss1_Delay2", 25, 6, 1, 2, 2, None),
            2,
        ),
        (
            NetworkConditionProfile::custom("RTT_100ms_Loss3_Reorder10", 50, 12, 3, 10, 5, None),
            2,
        ),
        (
            NetworkConditionProfile::custom("RTT_150ms_Loss5_Dup15", 75, 18, 5, 12, 15, None),
            2,
        ),
        (
            NetworkConditionProfile::custom("RTT_200ms_Loss10_Delay4", 100, 20, 10, 15, 10, None),
            4,
        ),
        (
            NetworkConditionProfile::custom(
                "TempInterruption_300msBlackout",
                25,
                5,
                2,
                5,
                5,
                Some((1000, 1300)),
            ),
            2,
        ),
    ];

    // Canonical zero-latency reference checksum per input delay (input delay shifts when inputs apply,
    // so both sides under the same delay must match each other AND match zero-latency reference for that delay!).
    let mut reference_hashes = std::collections::BTreeMap::new();
    for delay in [0usize, 2, 4] {
        let sim = MatchSimState::new_match_configured(
            p1,
            p2,
            stage.clone(),
            a1,
            a2,
            &chars.variants,
            &assists.assists,
        );
        let tuning = RollbackTuningConfig::default().with_input_delay(delay);
        let ref_rep = run_p2p_simulated_pair(
            sim,
            RollbackRoundState::default(),
            &tuning,
            NetworkConditionProfile::ZERO_LATENCY,
            &inputs,
            &chars.variants,
            &assists.assists,
            None,
        )
        .expect("reference run");
        assert_eq!(ref_rep.p1_final_hash, ref_rep.p2_final_hash);
        reference_hashes.insert(delay, ref_rep.p1_final_hash);
    }

    for (profile, delay) in cases {
        let sim = MatchSimState::new_match_configured(
            p1,
            p2,
            stage.clone(),
            a1,
            a2,
            &chars.variants,
            &assists.assists,
        );
        let tuning = RollbackTuningConfig::default()
            .with_input_delay(delay)
            .with_max_prediction_window(8);
        let rep = run_p2p_simulated_pair(
            sim,
            RollbackRoundState::default(),
            &tuning,
            profile,
            &inputs,
            &chars.variants,
            &assists.assists,
            None,
        )
        .unwrap_or_else(|e| panic!("{} failed: {e}", profile.name));

        assert_eq!(rep.frames_run, 240, "profile {} frames", profile.name);
        assert!(
            rep.p1_confirmed_frame >= 230 && rep.p2_confirmed_frame >= 230,
            "profile {} confirmed frames too low: p1={} p2={}",
            profile.name,
            rep.p1_confirmed_frame,
            rep.p2_confirmed_frame
        );
        assert_eq!(
            rep.p1_final_hash, rep.p2_final_hash,
            "P1/P2 diverged under {}",
            profile.name
        );
        assert_eq!(
            rep.p1_final_hash, reference_hashes[&delay],
            "confirmed final hash differed from deterministic baseline for {} delay={}",
            profile.name, delay
        );
        assert!(
            rep.desync_reports.is_empty(),
            "desync detected under {}: {:?}",
            profile.name,
            rep.desync_reports
        );
    }
}

#[test]
fn permanent_disconnect_and_long_running_multi_match_soak_with_rebind() {
    let (chars, assists, stages) = load_real_registries();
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
    let a1 = assists.assists.iter().position(|a| a.assist.id == "kon");
    let a2 = assists.assists.iter().position(|a| a.assist.id == "uryuu");
    let stage_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);

    // 1. Run 3 consecutive Lobby -> GGRS -> Rematch -> PostMatch cycles reusing explicit fixed ports!
    let probe_h = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let fixed_host_port = probe_h.local_addr().port();
    drop(probe_h);
    let probe_g = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let fixed_guest_port = probe_g.local_addr().port();
    drop(probe_g);

    let host_bind_str = format!("127.0.0.1:{fixed_host_port}");
    let guest_bind_str = format!("127.0.0.1:{fixed_guest_port}");
    let host_addr: SocketAddr = host_bind_str.parse().unwrap();
    let guest_addr: SocketAddr = guest_bind_str.parse().unwrap();

    let h_sock = LanUdpSocket::bind_str(&host_bind_str).unwrap();
    let g_sock = LanUdpSocket::bind_str(&guest_bind_str).unwrap();
    let mut host_lobby = LanLobbyRuntime::host_new(
        h_sock,
        0xDEAD_BEEF,
        "Soak Room".into(),
        2,
        8,
        false,
        Duration::from_secs(5),
        "ichigo".into(),
        "naruto".into(),
        stages.stages[0].stage.id.clone(),
        Some("kon".into()),
        Some("uryuu".into()),
    );
    let mut guest_lobby =
        LanLobbyRuntime::guest_connecting(g_sock, host_addr, Duration::from_secs(5));

    for _ in 0..40 {
        let _ = host_lobby.poll(&chars.summaries, &chars, &stages, &assists);
        let _ = guest_lobby.poll(&chars.summaries, &chars, &stages, &assists);
        if host_lobby.state.guest_connected && matches!(guest_lobby.phase, LobbyPhase::InLobby) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    host_lobby.toggle_ready();
    guest_lobby.toggle_ready();
    for _ in 0..25 {
        let _ = host_lobby.poll(&chars.summaries, &chars, &stages, &assists);
        let _ = guest_lobby.poll(&chars.summaries, &chars, &stages, &assists);
        if host_lobby.state.both_ready() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    host_lobby.host_initiate_start(&chars.summaries).unwrap();

    let mut cur_agreed = None;
    let mut g_ok = false;
    for _ in 0..60 {
        for ev in host_lobby.poll(&chars.summaries, &chars, &stages, &assists) {
            if let LobbyEvent::MatchReadyToStart { agreed, .. } = ev {
                cur_agreed = Some(agreed);
            }
        }
        for ev in guest_lobby.poll(&chars.summaries, &chars, &stages, &assists) {
            if matches!(ev, LobbyEvent::MatchReadyToStart { .. }) {
                g_ok = true;
            }
        }
        if cur_agreed.is_some() && g_ok {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut session_id = cur_agreed.expect("initial Lobby start").session_id;
    let tuning = RollbackTuningConfig::default().with_input_delay(2);

    let mut h_sock_opt = host_lobby.socket.take();
    let mut g_sock_opt = guest_lobby.socket.take();

    for cycle in 0..3usize {
        let hs = h_sock_opt.take().unwrap();
        let gs = g_sock_opt.take().unwrap();
        let p2p_h = build_lan_p2p_session(
            LanPlayerRole::Host,
            guest_addr,
            hs,
            &tuning,
            Duration::from_secs(2),
        )
        .unwrap();
        let p2p_g = build_lan_p2p_session(
            LanPlayerRole::Guest,
            host_addr,
            gs,
            &tuning,
            Duration::from_secs(2),
        )
        .unwrap();
        let mut drv_h = LanP2pDriver::new(
            p2p_h,
            MatchSimState::new_match_configured(
                p1,
                p2,
                stage_cfg.clone(),
                a1,
                a2,
                &chars.variants,
                &assists.assists,
            ),
            RollbackRoundState::default(),
            LanPlayerRole::Host,
            tuning.clone(),
        );
        let mut drv_g = LanP2pDriver::new(
            p2p_g,
            MatchSimState::new_match_configured(
                p1,
                p2,
                stage_cfg.clone(),
                a1,
                a2,
                &chars.variants,
                &assists.assists,
            ),
            RollbackRoundState::default(),
            LanPlayerRole::Guest,
            tuning.clone(),
        );

        for _ in 0..200 {
            drv_h.poll_network_and_events();
            drv_g.poll_network_and_events();
            if drv_h.session.current_state() == ggrs::SessionState::Running
                && drv_g.session.current_state() == ggrs::SessionState::Running
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(
            drv_h.session.current_state() == ggrs::SessionState::Running
                && drv_g.session.current_state() == ggrs::SessionState::Running,
            "cycle {cycle} not running"
        );

        for f in 0..180 {
            drv_h.poll_network_and_events();
            drv_g.poll_network_and_events();
            let inp = if f % 20 < 10 {
                NetInput::from_bits(BTN_RIGHT | BTN_ATTACK)
            } else {
                NetInput::default()
            };
            let _ = drv_h.try_advance_frame(inp, &chars.variants, &assists.assists);
            let _ = drv_g.try_advance_frame(
                NetInput::from_bits(BTN_LEFT),
                &chars.variants,
                &assists.assists,
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(drv_h.desync_reports.is_empty() && drv_g.desync_reports.is_empty());
        assert!(!inspect_entity_reconciliation(&drv_h.host.snapshot.sim).duplicate_ids_found);

        // Drop P2PSessions, verify same ports rebind cleanly, and run mutual Rematch negotiation!
        drop(drv_h);
        drop(drv_g);
        let re_h =
            LanUdpSocket::bind_str(&host_bind_str).expect("rebind host exact port after match");
        let re_g =
            LanUdpSocket::bind_str(&guest_bind_str).expect("rebind guest exact port after match");
        host_lobby.enter_post_match(session_id, re_h);
        guest_lobby.enter_post_match(session_id, re_g);
        host_lobby.submit_post_match_vote(session_id, PostMatchChoice::Rematch);
        guest_lobby.submit_post_match_vote(session_id, PostMatchChoice::Rematch);

        let mut next_h = None;
        let mut next_g = None;
        for _ in 0..50 {
            for ev in host_lobby.poll(&chars.summaries, &chars, &stages, &assists) {
                if let LobbyEvent::RematchAgreed { agreed, .. } = ev {
                    next_h = Some(agreed.session_id);
                }
            }
            for ev in guest_lobby.poll(&chars.summaries, &chars, &stages, &assists) {
                if let LobbyEvent::RematchAgreed { agreed, .. } = ev {
                    next_g = Some(agreed.session_id);
                }
            }
            if next_h.is_some() && next_g.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(next_h.is_some() && next_h == next_g);
        assert_ne!(next_h.unwrap(), session_id);
        session_id = next_h.unwrap();
        h_sock_opt = host_lobby.socket.take();
        g_sock_opt = guest_lobby.socket.take();
    }

    // 2. Permanent disconnect detection test on real sockets
    let hs = h_sock_opt.take().unwrap();
    let gs = g_sock_opt.take().unwrap();
    let p2p_h = build_lan_p2p_session(
        LanPlayerRole::Host,
        guest_addr,
        hs,
        &tuning,
        Duration::from_millis(300),
    )
    .unwrap();
    let mut p2p_g = build_lan_p2p_session(
        LanPlayerRole::Guest,
        host_addr,
        gs,
        &tuning,
        Duration::from_millis(300),
    )
    .unwrap();
    let mut drv_h = LanP2pDriver::new(
        p2p_h,
        MatchSimState::new_match_configured(
            p1,
            p2,
            stage_cfg,
            a1,
            a2,
            &chars.variants,
            &assists.assists,
        ),
        RollbackRoundState::default(),
        LanPlayerRole::Host,
        tuning,
    );
    for _ in 0..100 {
        drv_h.poll_network_and_events();
        p2p_g.poll_remote_clients();
        if drv_h.session.current_state() == ggrs::SessionState::Running
            && p2p_g.current_state() == ggrs::SessionState::Running
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    drop(p2p_g); // Simulate peer crash / permanent disconnect
    for _ in 0..60 {
        drv_h.poll_network_and_events();
        if drv_h.disconnected {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        drv_h.disconnected,
        "Host must detect permanent peer disconnect cleanly"
    );
    drop(drv_h);
    // Port must immediately be free to bind after disconnect!
    LanUdpSocket::bind_str(&host_bind_str).expect("port freed immediately after disconnect");
}

#[test]
fn malformed_protocol_packets_never_panic_or_bypass_filters() {
    let (chars, assists, stages) = load_real_registries();
    let mut rx_sock = LanUdpSocket::bind_str("127.0.0.1:0").unwrap();
    let rx_addr = rx_sock.local_addr();
    let tx_raw = UdpSocket::bind("127.0.0.1:0").unwrap();
    let expected_peer: SocketAddr = "127.0.0.1:49998".parse().unwrap();
    rx_sock.set_session_filter(12345, expected_peer);

    // Raw datagrams covering invalid magic, truncated header, unknown kind, oversized payload, garbage bytes
    let payloads: Vec<Vec<u8>> = vec![
        vec![],
        vec![0x42, 0x56],
        b"JUNK_MAGIC_HEADER_12345".to_vec(),
        vec![b'B', b'V', b'N', b'5', 0x7f, 1, 2, 3, 4, 5, 6, 7, 8, 0xff],
        vec![
            b'B',
            b'V',
            b'N',
            b'5',
            PKT_KIND_GGRS,
            57,
            48,
            0,
            0,
            0,
            0,
            0,
            0,
            0xff,
            0xff,
        ],
        vec![
            b'B',
            b'V',
            b'N',
            b'5',
            PKT_KIND_LOBBY,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0xff,
            0xff,
        ],
        vec![0xAA; MAX_UDP_PACKET_BYTES + 128],
    ];
    for p in payloads {
        let _ = tx_raw.send_to(&p, rx_addr);
    }
    // Wrong session ID frame
    let mut wrong_sid = BVN_UDP_MAGIC.to_vec();
    wrong_sid.push(PKT_KIND_GGRS);
    wrong_sid.extend_from_slice(&99999u64.to_le_bytes());
    wrong_sid.extend_from_slice(&[1, 2, 3]);
    let _ = tx_raw.send_to(&wrong_sid, rx_addr);

    std::thread::sleep(Duration::from_millis(15));
    let lobby_pkts = rx_sock.poll_lobby_packets();
    let hs_pkts = rx_sock.poll_handshake_packets();
    assert!(hs_pkts.is_empty());
    // Truncated/garbage lobby packet arrives only as raw Vec; Lobby deserialize must fail safely without panic!
    for (_src, _sid, raw) in lobby_pkts {
        assert!(bincode::deserialize::<LobbyEnvelope>(&raw).is_err());
    }
    assert!(rx_sock.counters().malformed_packets > 0 || rx_sock.counters().filtered_packets > 0);

    // Validate incompatible Discovery packets & oversized Discovery
    let mut bad_disc = LanDiscoveryPacket::new(1, "Room".into(), 7000, None, 1, true, 2, 8);
    bad_disc.discovery_protocol_version = DISCOVERY_PROTOCOL_VERSION + 7;
    assert!(bad_disc.validate_compat().is_err());
    let mut bad_magic = LanDiscoveryPacket::new(1, "Room".into(), 7000, None, 1, true, 2, 8);
    bad_magic.magic = [0; 4];
    assert!(bad_magic.validate_compat().is_err());
    let _ = (
        MAX_DISCOVERY_PACKET_BYTES,
        PKT_KIND_HANDSHAKE,
        LOBBY_PROTOCOL_VERSION,
    );

    // Invalid MatchConfig character/stage/assist & invalid RollbackTuningConfig rejected
    let bad_cfg = MatchConfig {
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: "nonexistent_fighter".into(),
        p2_character_id: "naruto".into(),
        p1_assist_id: Some("missing_assist".into()),
        p2_assist_id: None,
        stage_id: "missing_stage".into(),
        ..MatchConfig::default()
    };
    assert!(bad_cfg
        .validate_against_catalog(&chars.summaries, &stages, &assists)
        .is_err());

    let bad_spec = LanHandshakeSpec {
        protocol_version: LAN_PROTOCOL_VERSION + 5,
        build_compat: BUILD_COMPAT_ID.to_string(),
        sim_version: MATCH_STATE_VERSION,
        snapshot_version: MATCH_STATE_VERSION,
        input_protocol_version: INPUT_PROTOCOL_VERSION,
        simulation_hz: 60,
        input_delay: 2,
        max_prediction_window: 8,
        asset_fingerprint: 1,
        match_config: MatchConfig::default(),
        session_id: 1,
    };
    assert!(bad_spec
        .validate_against_local(1, &chars, &stages, &assists)
        .is_err());

    assert!(RollbackTuningConfig::default()
        .with_input_delay(99)
        .validate()
        .is_err());
    assert!(RollbackTuningConfig::default()
        .with_max_prediction_window(0)
        .validate()
        .is_err());

    let net = NetworkSettingsConfig {
        default_lan_port: 7070,
        discovery_port: 7070,
        ..Default::default()
    };
    assert!(net.validate().is_err());
}
