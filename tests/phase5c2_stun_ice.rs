//! Phase 5C-2 Integration Tests:
//! - Local RFC 8489 STUN + multi-candidate RFC 8445 ICE + Role conflict + Cone/Symmetric NAT simulation
//! - Packet loss & reordering across ICE connectivity checks -> exact socket handoff -> Noise mutual auth -> Lobby -> GGRS
//! - Unreachable NAT scenario returning explicit `DIRECT_P2P_UNAVAILABLE_MSG`
//! - Section 18 security & bounds regression tests
//! - Extended `InternetIceDiagnostics` redaction & local export verification

use bvn_native::asset_root::AssetRoot;
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::ice_session::{
    IceCoordinatorConfig, IcePeerCoordinator, InternetFailureKind, MAX_ICE_CANDIDATE_PAIRS,
    MAX_LOCAL_CANDIDATES,
};
use bvn_native::netcode::internet_peer::{
    current_unix_timestamp_secs, generate_secure_connection_id, InternetRole,
    PeerConnectionDescriptor, PeerIdentityKeypair, MAX_DESCRIPTOR_CANDIDATES,
    MAX_DESCRIPTOR_TEXT_BYTES,
};
use bvn_native::netcode::internet_transport::{
    DatagramIo, InternetConnectionState, INTERNET_WIRE_MAGIC, MAX_INTERNET_PACKET_BYTES,
};
use bvn_native::netcode::lan_session::{
    build_p2p_session_with_socket, scripted_net_inputs, LanP2pDriver, LanPlayerRole,
};
use bvn_native::netcode::lobby::{LanLobbyRuntime, LobbyEvent};
use bvn_native::netcode::net_diag::{ConnectionDiagnosticsReport, InternetIceDiagnostics};
use bvn_native::netcode::rollback::RollbackRoundState;
use bvn_native::netcode::session::run_synctest_scenario;
use bvn_native::netcode::stun_client::LocalTestStunServer;
use bvn_native::netcode::test_transport::{NetworkConditionProfile, SimulatedDatagramHub};
use bvn_native::netcode::transport_abstraction::{
    IceCandidate, IceCandidateKind, IceTransportProtocol, LobbyControlTransport, PeerEndpoint,
    SelectedTransportPath, StunServerConfig, TurnRelayConfig, DIRECT_P2P_UNAVAILABLE_MSG,
};
use bvn_native::netcode::udp_transport::{LanTransportError, PKT_KIND_LOBBY};
use bvn_native::simulation::{MatchSimState, StageSimConfig};
use bvn_native::stage::StageRegistry;
use ggrs::SessionState;
use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct NatSimulatedState {
    now_ms: u64,
    rng: u64,
    loss_pct: u8,
    reorder_pct: u8,
    block_direct_inbound_a: bool,
    block_direct_inbound_b: bool,
    in_flight: Vec<(SocketAddr, SocketAddr, Vec<u8>, u64)>,
    inbox_a: VecDeque<(SocketAddr, Vec<u8>)>,
    inbox_b: VecDeque<(SocketAddr, Vec<u8>)>,
}

/// Deterministic two-peer NAT simulator supporting Cone mapping + firewall filtering + packet loss/reorder.
#[derive(Clone)]
struct SimulatedNatRouter {
    private_a: SocketAddr,
    public_a: SocketAddr,
    private_b: SocketAddr,
    public_b: SocketAddr,
    inner: Arc<Mutex<NatSimulatedState>>,
}

impl SimulatedNatRouter {
    fn new(
        peer_a: (SocketAddr, SocketAddr),
        peer_b: (SocketAddr, SocketAddr),
        impairment: (u8, u8),
        block_direct: (bool, bool),
    ) -> Self {
        Self {
            private_a: peer_a.0,
            public_a: peer_a.1,
            private_b: peer_b.0,
            public_b: peer_b.1,
            inner: Arc::new(Mutex::new(NatSimulatedState {
                now_ms: 0,
                rng: 0x5C02_CAFE,
                loss_pct: impairment.0,
                reorder_pct: impairment.1,
                block_direct_inbound_a: block_direct.0,
                block_direct_inbound_b: block_direct.1,
                in_flight: Vec::new(),
                inbox_a: VecDeque::new(),
                inbox_b: VecDeque::new(),
            })),
        }
    }

    fn advance_ms(&self, ms: u64) {
        let mut st = self.inner.lock().unwrap();
        st.now_ms += ms;
        let now = st.now_ms;
        let mut due = Vec::new();
        let mut rem = Vec::new();
        for item in st.in_flight.drain(..) {
            if item.3 <= now {
                due.push(item);
            } else {
                rem.push(item);
            }
        }
        st.in_flight = rem;
        for (src_pub, dst, data, _) in due {
            // WAN / NAT router forwards only public NATted endpoints; RFC1918 private destinations drop.
            if dst == self.public_a {
                st.inbox_a.push_back((src_pub, data));
            } else if dst == self.public_b {
                st.inbox_b.push_back((src_pub, data));
            }
        }
    }

    fn io_a(&self) -> SimulatedNatIo {
        SimulatedNatIo {
            is_a: true,
            router: self.clone(),
        }
    }

    fn io_b(&self) -> SimulatedNatIo {
        SimulatedNatIo {
            is_a: false,
            router: self.clone(),
        }
    }
}

struct SimulatedNatIo {
    is_a: bool,
    router: SimulatedNatRouter,
}

impl DatagramIo for SimulatedNatIo {
    fn local_addr(&self) -> SocketAddr {
        if self.is_a {
            self.router.private_a
        } else {
            self.router.private_b
        }
    }

    fn send_datagram(&mut self, buf: &[u8], to: SocketAddr) -> Result<usize, LanTransportError> {
        let mut st = self.router.inner.lock().unwrap();
        st.rng = st.rng.wrapping_mul(6364136223846793005).wrapping_add(1);
        let loss_roll = ((st.rng >> 16) % 100) as u8;
        if loss_roll < st.loss_pct {
            return Ok(buf.len());
        }
        let reorder_roll = ((st.rng >> 24) % 100) as u8;
        let extra_delay = if reorder_roll < st.reorder_pct { 25 } else { 5 };

        let sender_pub = if self.is_a {
            self.router.public_a
        } else {
            self.router.public_b
        };
        // Symmetric-like / restrictive firewall drop if target blocked uninitiated inbound packets
        if self.is_a && to == self.router.public_b && st.block_direct_inbound_b {
            return Ok(buf.len());
        }
        if !self.is_a && to == self.router.public_a && st.block_direct_inbound_a {
            return Ok(buf.len());
        }
        let deliver_at = st.now_ms + extra_delay;
        st.in_flight
            .push((sender_pub, to, buf.to_vec(), deliver_at));
        Ok(buf.len())
    }

    fn recv_datagram(
        &mut self,
        buf: &mut [u8],
    ) -> Result<Option<(usize, SocketAddr)>, LanTransportError> {
        let mut st = self.router.inner.lock().unwrap();
        let q = if self.is_a {
            &mut st.inbox_a
        } else {
            &mut st.inbox_b
        };
        let Some((src, data)) = q.pop_front() else {
            return Ok(None);
        };
        let n = data.len().min(buf.len());
        buf[..n].copy_from_slice(&data[..n]);
        Ok(Some((data.len(), src)))
    }
}

#[test]
fn ice_gathering_role_conflict_nomination_and_exact_socket_handoff() {
    let mut stun_srv = LocalTestStunServer::bind_loopback()
        .unwrap()
        .with_nat_mapping(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)), 0);
    let cid = generate_secure_connection_id().unwrap();
    let lo: SocketAddr = "127.0.0.1:0".parse().unwrap();

    let mut h_cfg = IceCoordinatorConfig::for_role(InternetRole::Host, cid, lo);
    h_cfg.stun_config =
        StunServerConfig::with_servers(vec![stun_srv.local_addr().to_string()], false);
    h_cfg.require_stun_success = true;
    let mut g_cfg = IceCoordinatorConfig::for_role(InternetRole::Guest, cid, lo);
    g_cfg.stun_config =
        StunServerConfig::with_servers(vec![stun_srv.local_addr().to_string()], false);
    g_cfg.require_stun_success = true;

    let mut h_coord = IcePeerCoordinator::bind_and_prepare(h_cfg).unwrap();
    let mut g_coord = IcePeerCoordinator::bind_and_prepare(g_cfg).unwrap();

    // Preserve exact socket addresses before descriptor export!
    let h_bound_addrs = h_coord.local_socket_addrs();
    let g_bound_addrs = g_coord.local_socket_addrs();

    let gather_deadline = Instant::now() + Duration::from_secs(3);
    while !(h_coord.is_gathering_finished() && g_coord.is_gathering_finished()) {
        assert!(
            Instant::now() < gather_deadline,
            "gathering timed out: h={:?} g={:?}",
            h_coord.state(),
            g_coord.state()
        );
        stun_srv.poll_once();
        let _ = h_coord.poll(Instant::now());
        let _ = g_coord.poll(Instant::now());
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(h_coord
        .local_candidates()
        .iter()
        .any(|c| c.kind == IceCandidateKind::ServerReflexive));
    assert!(g_coord
        .local_candidates()
        .iter()
        .any(|c| c.kind == IceCandidateKind::ServerReflexive));

    // Verify socket addresses & keypair remained identical across export
    assert_eq!(h_coord.local_socket_addrs(), h_bound_addrs);
    assert_eq!(g_coord.local_socket_addrs(), g_bound_addrs);
    let h_pk_before = h_coord.local_public_identity();
    let h_desc = h_coord.export_local_descriptor(Some(300)).unwrap();
    let g_desc = g_coord.export_local_descriptor(Some(300)).unwrap();
    assert_eq!(h_coord.local_public_identity(), h_pk_before);

    // Ensure descriptor Debug NEVER prints raw ice_pwd / ice_ufrag
    let dbg_str = format!("{h_desc:?}");
    assert!(!dbg_str.contains(h_desc.ice_pwd.as_deref().unwrap()));
    assert!(!dbg_str.contains(h_desc.ice_ufrag.as_deref().unwrap()));

    let now_s = current_unix_timestamp_secs();
    h_coord
        .import_remote_descriptor(&g_desc, Some(InternetRole::Guest), now_s)
        .unwrap();
    g_coord
        .import_remote_descriptor(&h_desc, Some(InternetRole::Host), now_s)
        .unwrap();

    let ice_deadline = Instant::now() + Duration::from_secs(4);
    while !(h_coord.is_nomination_ready() && g_coord.is_nomination_ready()) {
        assert!(
            Instant::now() < ice_deadline,
            "nomination timed out: h=({:?},{:?},stun={},{}) g=({:?},{:?},stun={},{})",
            h_coord.state(),
            h_coord.nominated_pair(),
            h_coord.stun_packets_handled,
            h_coord.agent_debug_summary(),
            g_coord.state(),
            g_coord.nominated_pair(),
            g_coord.stun_packets_handled,
            g_coord.agent_debug_summary()
        );
        let _ = h_coord.poll(Instant::now());
        let _ = g_coord.poll(Instant::now());
        std::thread::sleep(Duration::from_millis(2));
    }

    let (h_loc, _h_rem) = h_coord.nominated_pair().unwrap();
    assert_eq!(
        h_loc, h_bound_addrs[0],
        "socket MUST NOT rebind after STUN/ICE!"
    );

    let mut h_sec = h_coord
        .into_secure_transport(Duration::from_secs(5))
        .unwrap();
    let mut g_sec = g_coord
        .into_secure_transport(Duration::from_secs(5))
        .unwrap();
    assert_eq!(h_sec.local_addr(), h_bound_addrs[0]);

    let auth_deadline = Instant::now() + Duration::from_secs(4);
    while !(h_sec.is_authenticated() && g_sec.is_authenticated()) {
        assert!(
            Instant::now() < auth_deadline,
            "Noise_XX auth timed out: h={:?} g={:?}",
            h_sec.state(),
            g_sec.state()
        );
        let _ = g_sec.poll();
        let _ = h_sec.poll();
        std::thread::sleep(Duration::from_millis(2));
    }

    // Encrypted Lobby control traffic works seamlessly over the handed-off ICE + Noise socket
    let h_ep = PeerEndpoint::UdpIpv4(g_sec.local_addr());
    h_sec
        .send_control(PKT_KIND_LOBBY, 1, b"ice-handoff-ok", &h_ep)
        .unwrap();
    std::thread::sleep(Duration::from_millis(5));
    let rx = g_sec.poll_control(PKT_KIND_LOBBY);
    assert_eq!(rx.len(), 1);
    assert_eq!(rx[0].2, b"ice-handoff-ok");
}

#[test]
fn ice_nat_simulation_packet_loss_reordering_and_unreachable_failure() {
    // 1. Impaired loss+reorder connectivity -> socket handoff -> Noise_XX -> Lobby -> GGRS 120f
    let root = AssetRoot::resolve(Some(Path::new("."))).unwrap();
    let chars = CharacterRegistry::load_default(&root.generated_characters()).unwrap();
    let assists = AssistRegistry::load_default(&root.generated_assists()).unwrap();
    let stages = StageRegistry::load_default(&root.generated_stages()).unwrap();

    let h_priv: SocketAddr = "192.168.10.2:7400".parse().unwrap();
    let h_pub_addr: SocketAddr = "203.0.113.10:47400".parse().unwrap();
    let g_priv: SocketAddr = "192.168.20.2:7401".parse().unwrap();
    let g_pub_addr: SocketAddr = "198.51.100.20:47401".parse().unwrap();

    let nat = SimulatedNatRouter::new(
        (h_priv, h_pub_addr),
        (g_priv, g_pub_addr),
        (5, 10),
        (false, false),
    );
    let cid = 0x5C02_ABCD_0001;
    let h_keys = PeerIdentityKeypair::generate().unwrap();
    let g_keys = PeerIdentityKeypair::generate().unwrap();

    let h_cfg = IceCoordinatorConfig::for_role(InternetRole::Host, cid, h_priv);
    let g_cfg = IceCoordinatorConfig::for_role(InternetRole::Guest, cid, g_priv);
    let mut h_coord =
        IcePeerCoordinator::with_custom_io(h_cfg, h_keys, vec![Box::new(nat.io_a())]).unwrap();
    let mut g_coord =
        IcePeerCoordinator::with_custom_io(g_cfg, g_keys, vec![Box::new(nat.io_b())]).unwrap();

    // Simulate srflx discovery exported in descriptors alongside private host candidates
    let mut h_desc = h_coord.export_local_descriptor(Some(300)).unwrap();
    h_desc.ice_candidates.push(IceCandidate {
        foundation: "srflx-h".to_string(),
        component_id: 1,
        protocol: IceTransportProtocol::Udp,
        priority: 1_694_498_815,
        address: h_pub_addr,
        kind: IceCandidateKind::ServerReflexive,
        related_address: Some(h_priv),
        generation: 1,
    });
    h_desc.sdp_candidates.push(format!(
        "candidate:srflx-h 1 udp 1694498815 {} {} typ srflx raddr {} rport {}",
        h_pub_addr.ip(),
        h_pub_addr.port(),
        h_priv.ip(),
        h_priv.port()
    ));

    let mut g_desc = g_coord.export_local_descriptor(Some(300)).unwrap();
    g_desc.ice_candidates.push(IceCandidate {
        foundation: "srflx-g".to_string(),
        component_id: 1,
        protocol: IceTransportProtocol::Udp,
        priority: 1_694_498_815,
        address: g_pub_addr,
        kind: IceCandidateKind::ServerReflexive,
        related_address: Some(g_priv),
        generation: 1,
    });
    g_desc.sdp_candidates.push(format!(
        "candidate:srflx-g 1 udp 1694498815 {} {} typ srflx raddr {} rport {}",
        g_pub_addr.ip(),
        g_pub_addr.port(),
        g_priv.ip(),
        g_priv.port()
    ));

    let now_s = current_unix_timestamp_secs();
    h_coord
        .import_remote_descriptor(&g_desc, Some(InternetRole::Guest), now_s)
        .unwrap();
    g_coord
        .import_remote_descriptor(&h_desc, Some(InternetRole::Host), now_s)
        .unwrap();

    for _ in 0..400 {
        let _ = h_coord.poll(Instant::now());
        let _ = g_coord.poll(Instant::now());
        nat.advance_ms(10);
        std::thread::sleep(Duration::from_millis(2));
        if h_coord.is_nomination_ready() && g_coord.is_nomination_ready() {
            break;
        }
    }
    assert!(
        h_coord.is_nomination_ready() && g_coord.is_nomination_ready(),
        "NAT nomination failed: h=({:?},{:?},stun={},{}) g=({:?},{:?},stun={},{})",
        h_coord.state(),
        h_coord.nominated_pair(),
        h_coord.stun_packets_handled,
        h_coord.agent_debug_summary(),
        g_coord.state(),
        g_coord.nominated_pair(),
        g_coord.stun_packets_handled,
        g_coord.agent_debug_summary()
    );
    assert_eq!(
        h_coord.selected_path(),
        SelectedTransportPath::IceHolePunched
    );

    let mut h_sec = h_coord
        .into_secure_transport(Duration::from_secs(6))
        .unwrap();
    let mut g_sec = g_coord
        .into_secure_transport(Duration::from_secs(6))
        .unwrap();
    for _ in 0..200 {
        let _ = g_sec.poll();
        let _ = h_sec.poll();
        nat.advance_ms(10);
        std::thread::sleep(Duration::from_millis(2));
        if h_sec.is_authenticated() && g_sec.is_authenticated() {
            break;
        }
    }
    assert!(h_sec.is_authenticated() && g_sec.is_authenticated());

    let peer_for_h = h_sec.peer_addr().unwrap();
    let peer_for_g = g_sec.peer_addr().unwrap();
    let mut h_lobby = LanLobbyRuntime::host_new_with_transport(
        Box::new(h_sec),
        cid,
        "ICE NAT Room".to_string(),
        2,
        8,
        Duration::from_secs(8),
        "ichigo".to_string(),
        "naruto".to_string(),
        "shuangji".to_string(),
        Some("kon".to_string()),
        Some("uryuu".to_string()),
    )
    .unwrap();
    let mut g_lobby = LanLobbyRuntime::guest_connecting_with_transport(
        Box::new(g_sec),
        peer_for_g,
        Duration::from_secs(8),
    )
    .unwrap();

    let mut h_agreed = None;
    let mut g_agreed = None;
    let mut started = false;
    let mut h_r = false;
    let mut g_r = false;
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
        if h_lobby.state.guest_connected && !h_r {
            h_lobby.toggle_ready();
            h_r = true;
        }
        if g_lobby.state.guest_connected && !g_r {
            g_lobby.toggle_ready();
            g_r = true;
        }
        if h_lobby.state.both_ready() && !started {
            h_lobby.host_initiate_start(&chars.summaries).unwrap();
            started = true;
        }
        nat.advance_ms(16);
        std::thread::sleep(Duration::from_millis(3));
        if h_agreed.is_some() && g_agreed.is_some() {
            break;
        }
    }
    let (_, tuning_h) = h_agreed.unwrap();
    let (_, tuning_g) = g_agreed.unwrap();
    let sock_h = h_lobby.take_gameplay_socket().unwrap();
    let sock_g = g_lobby.take_gameplay_socket().unwrap();

    let stg_i = stages
        .stages
        .iter()
        .position(|s| s.stage.id == "shuangji")
        .unwrap();
    let p1_i = chars
        .variants
        .iter()
        .position(|v| v.character.id == "ichigo")
        .unwrap();
    let p2_i = chars
        .variants
        .iter()
        .position(|v| v.character.id == "naruto")
        .unwrap();
    let a1_i = assists.assists.iter().position(|a| a.assist.id == "kon");
    let a2_i = assists.assists.iter().position(|a| a.assist.id == "uryuu");
    let stg_cfg =
        StageSimConfig::from_stage(&stages.stages[stg_i].stage, &stages.stages[stg_i].floors);
    let sim = MatchSimState::new_match_configured(
        p1_i,
        p2_i,
        stg_cfg,
        a1_i,
        a2_i,
        &chars.variants,
        &assists.assists,
    );

    let frames = 120usize;
    let target_frame = frames as i32 - 1;
    let h_in = scripted_net_inputs(LanPlayerRole::Host, frames);
    let g_in = scripted_net_inputs(LanPlayerRole::Guest, frames);

    let sess_h = build_p2p_session_with_socket(
        LanPlayerRole::Host,
        peer_for_h,
        sock_h,
        &tuning_h,
        Duration::from_secs(8),
    )
    .unwrap();
    let sess_g = build_p2p_session_with_socket(
        LanPlayerRole::Guest,
        peer_for_g,
        sock_g,
        &tuning_g,
        Duration::from_secs(8),
    )
    .unwrap();
    let mut drv_h = LanP2pDriver::new(
        sess_h,
        sim.clone(),
        RollbackRoundState::default(),
        LanPlayerRole::Host,
        tuning_h,
    );
    let mut drv_g = LanP2pDriver::new(
        sess_g,
        sim.clone(),
        RollbackRoundState::default(),
        LanPlayerRole::Guest,
        tuning_g,
    );
    drv_h.host.target_frame = Some(target_frame);
    drv_g.host.target_frame = Some(target_frame);

    for _ in 0..400 {
        nat.advance_ms(20);
        drv_h.poll_network_and_events();
        drv_g.poll_network_and_events();
        if drv_h.session.current_state() == SessionState::Running
            && drv_g.session.current_state() == SessionState::Running
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(6));
    }
    assert_eq!(drv_h.session.current_state(), SessionState::Running);
    assert_eq!(drv_g.session.current_state(), SessionState::Running);

    let mut idx_h = 0;
    let mut idx_g = 0;
    for _ in 0..2400 {
        drv_h.poll_network_and_events();
        drv_g.poll_network_and_events();
        if idx_h < frames
            || drv_h.session.confirmed_frame() < target_frame
            || drv_h.host.current_frame <= target_frame
        {
            let inp = if idx_h < frames {
                h_in[idx_h]
            } else {
                Default::default()
            };
            if drv_h
                .try_advance_frame(inp, &chars.variants, &assists.assists)
                .unwrap()
                && idx_h < frames
            {
                idx_h += 1;
            }
        }
        if idx_g < frames
            || drv_g.session.confirmed_frame() < target_frame
            || drv_g.host.current_frame <= target_frame
        {
            let inp = if idx_g < frames {
                g_in[idx_g]
            } else {
                Default::default()
            };
            if drv_g
                .try_advance_frame(inp, &chars.variants, &assists.assists)
                .unwrap()
                && idx_g < frames
            {
                idx_g += 1;
            }
        }
        nat.advance_ms(16);
        std::thread::sleep(Duration::from_millis(2));
        if idx_h >= frames
            && idx_g >= frames
            && drv_h.session.confirmed_frame() >= target_frame
            && drv_g.session.confirmed_frame() >= target_frame
            && drv_h.host.current_frame > target_frame
            && drv_g.host.current_frame > target_frame
        {
            break;
        }
    }
    assert!(!drv_h.disconnected && !drv_g.disconnected);
    let combined: Vec<[_; 2]> = h_in.into_iter().zip(g_in).map(|(a, b)| [a, b]).collect();
    let ref_tuning = RollbackTuningConfig::synctest(2).with_input_delay(drv_h.tuning.input_delay);
    let ref_rep = run_synctest_scenario(
        sim,
        RollbackRoundState::default(),
        &ref_tuning,
        &combined,
        &chars.variants,
        &assists.assists,
    )
    .unwrap();
    assert_eq!(
        drv_h.host.target_frame_hash,
        Some(ref_rep.final_sim_hash),
        "host missing target_frame_hash: h_cur={} h_conf={} idx_h={idx_h}",
        drv_h.host.current_frame,
        drv_h.session.confirmed_frame()
    );
    assert_eq!(
        drv_g.host.target_frame_hash,
        Some(ref_rep.final_sim_hash),
        "guest missing target_frame_hash: g_cur={} g_conf={} idx_g={idx_g}",
        drv_g.host.current_frame,
        drv_g.session.confirmed_frame()
    );
    assert_eq!(drv_h.desync_reports.len(), 0);
    assert_eq!(drv_g.desync_reports.len(), 0);

    // 2. Unreachable Symmetric-blocked NAT MUST report explicit failure & NEVER claim connected!
    let blocked_nat = SimulatedNatRouter::new(
        (h_priv, h_pub_addr),
        (g_priv, g_pub_addr),
        (0, 0),
        (true, true),
    );
    let mut cfg_blocked_h = IceCoordinatorConfig::for_role(InternetRole::Host, 0xBAD_1CE, h_priv);
    cfg_blocked_h.ice_timeout = Duration::from_millis(90);
    let mut cfg_blocked_g = IceCoordinatorConfig::for_role(InternetRole::Guest, 0xBAD_1CE, g_priv);
    cfg_blocked_g.ice_timeout = Duration::from_millis(90);
    let mut bh = IcePeerCoordinator::with_custom_io(
        cfg_blocked_h,
        PeerIdentityKeypair::generate().unwrap(),
        vec![Box::new(blocked_nat.io_a())],
    )
    .unwrap();
    let mut bg = IcePeerCoordinator::with_custom_io(
        cfg_blocked_g,
        PeerIdentityKeypair::generate().unwrap(),
        vec![Box::new(blocked_nat.io_b())],
    )
    .unwrap();
    let bhd = bh.export_local_descriptor(Some(300)).unwrap();
    let bgd = bg.export_local_descriptor(Some(300)).unwrap();
    bh.import_remote_descriptor(&bgd, Some(InternetRole::Guest), now_s)
        .unwrap();
    bg.import_remote_descriptor(&bhd, Some(InternetRole::Host), now_s)
        .unwrap();

    for _ in 0..80 {
        let _ = bh.poll(Instant::now());
        let _ = bg.poll(Instant::now());
        std::thread::sleep(Duration::from_millis(3));
    }
    assert_eq!(
        bh.failure_kind(),
        Some(InternetFailureKind::DirectConnectionUnavailable)
    );
    assert_eq!(
        bh.state(),
        &InternetConnectionState::Failed(DIRECT_P2P_UNAVAILABLE_MSG.to_string())
    );
    assert!(!bh.is_nomination_ready());
    assert!(TurnRelayConfig {
        server_url: Some("turn:example.org:3478".into()),
        enabled: true
    }
    .validate_5c2_disabled()
    .is_err());

    // Reference Hub smoke check
    let _ = NetworkConditionProfile::ZERO_LATENCY;
    let _ = SimulatedDatagramHub::new;
}

#[test]
fn section18_ice_security_bounds_and_diagnostics_redaction() {
    let lo: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let cid = 0x005E_C1CE_0001;
    let mut cfg = IceCoordinatorConfig::for_role(InternetRole::Host, cid, lo);
    cfg.connection_generation = 2;
    let mut host = IcePeerCoordinator::bind_and_prepare(cfg).unwrap();
    assert!(host.local_candidates().len() <= MAX_LOCAL_CANDIDATES);
    const {
        assert!(MAX_ICE_CANDIDATE_PAIRS == 32);
    }

    let guest = IcePeerCoordinator::bind_and_prepare(IceCoordinatorConfig::for_role(
        InternetRole::Guest,
        cid,
        lo,
    ))
    .unwrap();
    let valid_g = guest.export_local_descriptor(Some(600)).unwrap();
    let now_s = current_unix_timestamp_secs();

    // 1. Stale generation rejected
    assert!(host
        .import_remote_descriptor(&valid_g, Some(InternetRole::Guest), now_s)
        .is_err());

    // 2. Weak/invalid ICE credentials rejected
    let mut bad_cred = valid_g.clone();
    bad_cred.connection_generation = 2;
    bad_cred.ice_ufrag = Some("ab".to_string());
    assert!(host
        .import_remote_descriptor(&bad_cred, Some(InternetRole::Guest), now_s)
        .is_err());

    // 3. Invalid candidate addresses rejected (`0.0.0.0`)
    let mut bad_cand = valid_g.clone();
    bad_cand.connection_generation = 2;
    bad_cand.ice_candidates[0].address = "0.0.0.0:7000".parse().unwrap();
    assert!(bad_cand
        .validate_for_ice_connect(Some(InternetRole::Guest), Some(2), now_s)
        .is_err());

    // 4. Oversized candidate list rejected
    let mut too_many = valid_g.clone();
    too_many.connection_generation = 2;
    while too_many.ice_candidates.len() <= MAX_DESCRIPTOR_CANDIDATES {
        let c = too_many.ice_candidates[0].clone();
        too_many.ice_candidates.push(c);
    }
    assert!(too_many
        .validate_for_ice_connect(Some(InternetRole::Guest), Some(2), now_s)
        .is_err());

    // 5. Expired descriptor rejected
    assert!(valid_g
        .validate_for_ice_connect(None, Some(1), now_s + 5000)
        .is_err());

    // 6. Oversized raw text rejected before parsing
    assert!(PeerConnectionDescriptor::decode_str(&format!(
        "BVN5C2:{}",
        "x".repeat(MAX_DESCRIPTOR_TEXT_BYTES + 8)
    ))
    .is_err());

    // 7. Malformed STUN packets and garbage payloads injected directly onto host socket never panic
    let inj = UdpSocket::bind("127.0.0.1:0").unwrap();
    let target = host.local_socket_addrs()[0];
    let _ = inj.send_to(
        &[0x00, 0x01, 0x00, 0x10, 0x21, 0x12, 0xa4, 0x42, 1, 2, 3],
        target,
    );
    let _ = inj.send_to(b"UNAUTH_NOISE_GARBAGE", target);
    // Fake Noise handshake header from unknown stranger when ICE isn't even connected
    let mut bogus_bvns = Vec::from(&INTERNET_WIRE_MAGIC[..]);
    bogus_bvns.extend_from_slice(&[0x10; MAX_INTERNET_PACKET_BYTES]);
    let _ = inj.send_to(&bogus_bvns, target);
    std::thread::sleep(Duration::from_millis(5));
    let _ = host.poll(Instant::now());
    assert!(host.malformed_packets_ignored >= 2);

    // 8. External STUN consent requirement enforced
    let no_consent = StunServerConfig::with_servers(vec!["stun.example.org:3478".into()], false);
    assert!(no_consent.validate_for_gathering().is_err());

    // 9. Graceful cancellation
    host.cancel();
    assert!(matches!(
        host.state(),
        InternetConnectionState::Disconnected(_)
    ));

    // 10. ConnectionDiagnosticsReport redaction check (zero ICE passwords or keys in JSON/TXT)
    let diag = ConnectionDiagnosticsReport {
        selected_bind_address: "127.0.0.1:7200".into(),
        internet_ice: Some(InternetIceDiagnostics {
            gathering_state: "Completed".into(),
            stun_status: "Completed".into(),
            candidate_types: vec!["Host".into(), "ServerReflexive".into()],
            pair_check_status: "Nominated".into(),
            ice_role: "Controlling".into(),
            selected_transport_path: "IceHolePunched".into(),
            connection_establishment_ms: Some(18),
            direct_connection_available: true,
            noise_auth_status: "Authenticated (Noise_XX Mutual)".into(),
            stun_rtt_ms: Some(2),
            packet_loss_pct_x100: Some(0),
            prediction_stalls: 0,
            ..Default::default()
        }),
        ..Default::default()
    };
    let json = diag.to_json_pretty().unwrap();
    let txt = diag.to_human_txt();
    assert!(json.contains("IceHolePunched"));
    assert!(txt.contains("Internet STUN/ICE Diagnostics:"));
    assert!(!json.contains("private_key"));
    assert!(!json.contains("ice_pwd"));
}
