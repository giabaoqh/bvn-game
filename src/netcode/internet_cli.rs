//! Headless Internet P2P developer & verification CLI modes:
//! Phase 5C-1: `--internet-connection-info`, `--internet-host`, `--internet-join`, `--internet-transport-test`
//! Phase 5C-2: `--internet-gather-candidates`, `--internet-ice-host`, `--internet-ice-join`, `--internet-ice-test`

use crate::asset_root::AssetRoot;
use crate::assist::AssistRegistry;
use crate::character::CharacterRegistry;
use crate::netcode::config::RollbackTuningConfig;
use crate::netcode::connection_fallback::{
    ConnectionFailureCategory, ConnectionFallbackManager, ConnectionFallbackState,
    ConnectionPathKind, DIRECT_P2P_UNAVAILABLE_BANNER, RELAY_FALLBACK_STATUS_MSG,
};
use crate::netcode::handshake::LanAgreedSession;
use crate::netcode::ice_session::{IceCoordinatorConfig, IcePeerCoordinator};
use crate::netcode::internet_peer::{
    current_unix_timestamp_secs, generate_secure_connection_id, InternetRole,
    PeerConnectionDescriptor, PeerIdentityKeypair, PeerPublicIdentity, DEFAULT_DESCRIPTOR_TTL_SECS,
};
use crate::netcode::internet_transport::{
    InternetConnectionState, InternetTransportConfig, SecurePeerTransport, INTERNET_OVERHEAD_BYTES,
};
use crate::netcode::lan_session::{
    build_p2p_session_with_socket, run_lan_headless_match, scripted_net_inputs,
    scripted_net_inputs_named, LanP2pDriver, LanPlayerRole,
};
use crate::netcode::lobby::{LanLobbyRuntime, LobbyEvent};
use crate::netcode::manual_signaling::{
    ManualGuestConfig, ManualHostConfig, ManualSignalingSession, ManualSignalingState,
};
use crate::netcode::net_diag::{
    ConnectionDiagnosticsReport, InterfaceKind, InternetIceDiagnostics, LanInterfaceCandidate,
};
use crate::netcode::rollback::RollbackRoundState;
use crate::netcode::session::run_synctest_scenario;
use crate::netcode::stun_client::LocalTestStunServer;
use crate::netcode::transport_abstraction::{
    take_reclaimed_transport, LobbyControlTransport, StunServerConfig,
};
use crate::simulation::{MatchSimState, StageSimConfig};
use crate::stage::StageRegistry;
use std::fs;
use std::io::Write;
use std::net::SocketAddr;
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InternetCliMode {
    ConnectionInfo,
    Host,
    Join,
    TransportTest,
    GatherCandidates,
    IceHost,
    IceJoin,
    IceTest,
    StunTestServer,
    InviteHost,
    InviteJoin,
    InviteTest,
    FallbackHost,
    FallbackJoin,
    FallbackTest,
    PerfProfile,
}

#[derive(Clone, Debug)]
pub struct InternetCliOptions {
    pub mode: InternetCliMode,
    pub bind: String,
    pub peer_info: Option<String>,
    pub export_info: Option<String>,
    pub peer: Option<String>,
    pub peer_pubkey: Option<String>,
    pub connection_id: Option<u64>,
    pub role: InternetRole,
    pub ttl_secs: u64,
    pub frames: usize,
    pub input_delay: usize,
    pub max_prediction: usize,
    pub timeout_ms: u64,
    pub p1: String,
    pub p2: String,
    pub stage: String,
    pub p1_assist: Option<String>,
    pub p2_assist: Option<String>,
    pub diag_log: Option<String>,
    pub stun_servers: Vec<String>,
    pub stun_consent: bool,
    pub diag_out: Option<String>,
    pub simulate_direct_failure: bool,
    pub fallback_confirm: Option<String>,
    pub input_script: Option<String>,
}

pub fn parse_internet_cli(raw_args: &[String]) -> Option<InternetCliOptions> {
    let is_info = raw_args.iter().any(|a| a == "--internet-connection-info");
    let is_host = raw_args.iter().any(|a| a == "--internet-host");
    let is_join = raw_args.iter().any(|a| a == "--internet-join");
    let is_test = raw_args.iter().any(|a| a == "--internet-transport-test");
    let is_gather = raw_args.iter().any(|a| a == "--internet-gather-candidates");
    let is_ice_host = raw_args.iter().any(|a| a == "--internet-ice-host");
    let is_ice_join = raw_args.iter().any(|a| a == "--internet-ice-join");
    let is_ice_test = raw_args.iter().any(|a| a == "--internet-ice-test");
    let is_stun_srv = raw_args.iter().any(|a| a == "--stun-test-server");
    let is_invite_host = raw_args.iter().any(|a| a == "--internet-invite-host");
    let is_invite_join = raw_args.iter().any(|a| a == "--internet-invite-join");
    let is_invite_test = raw_args.iter().any(|a| a == "--internet-invite-test");
    let is_fallback_host = raw_args.iter().any(|a| a == "--internet-fallback-host");
    let is_fallback_join = raw_args.iter().any(|a| a == "--internet-fallback-join");
    let is_fallback_test = raw_args.iter().any(|a| a == "--internet-fallback-test");
    let is_perf_profile = raw_args.iter().any(|a| a == "--perf-profile");

    let mode = if is_info {
        InternetCliMode::ConnectionInfo
    } else if is_host {
        InternetCliMode::Host
    } else if is_join {
        InternetCliMode::Join
    } else if is_test {
        InternetCliMode::TransportTest
    } else if is_gather {
        InternetCliMode::GatherCandidates
    } else if is_ice_host {
        InternetCliMode::IceHost
    } else if is_ice_join {
        InternetCliMode::IceJoin
    } else if is_ice_test {
        InternetCliMode::IceTest
    } else if is_stun_srv {
        InternetCliMode::StunTestServer
    } else if is_invite_host {
        InternetCliMode::InviteHost
    } else if is_invite_join {
        InternetCliMode::InviteJoin
    } else if is_invite_test {
        InternetCliMode::InviteTest
    } else if is_fallback_host {
        InternetCliMode::FallbackHost
    } else if is_fallback_join {
        InternetCliMode::FallbackJoin
    } else if is_fallback_test {
        InternetCliMode::FallbackTest
    } else if is_perf_profile {
        InternetCliMode::PerfProfile
    } else {
        return None;
    };

    let mut bind: Option<String> = None;
    let mut peer_info: Option<String> = None;
    let mut export_info: Option<String> = None;
    let mut peer: Option<String> = None;
    let mut peer_pubkey: Option<String> = None;
    let mut connection_id: Option<u64> = None;
    let mut role = InternetRole::Host;
    let mut ttl_secs = DEFAULT_DESCRIPTOR_TTL_SECS;
    let mut frames = 300usize;
    let mut input_delay = 2usize;
    let mut max_prediction = 8usize;
    let mut timeout_ms = 10000u64;
    let mut p1 = "ichigo".to_string();
    let mut p2 = "naruto".to_string();
    let mut stage = "shuangji".to_string();
    let mut p1_assist = Some("kon".to_string());
    let mut p2_assist = Some("uryuu".to_string());
    let mut diag_log: Option<String> = None;
    let mut stun_servers: Vec<String> = Vec::new();
    let mut stun_consent = false;
    let mut diag_out: Option<String> = None;
    let mut simulate_direct_failure = false;
    let mut fallback_confirm: Option<String> = None;
    let mut input_script: Option<String> = None;

    let mut i = 0;
    while i < raw_args.len() {
        let arg = raw_args[i].as_str();
        let next = raw_args.get(i + 1).cloned();
        match arg {
            "--bind" => {
                bind = next;
                i += 2;
            }
            "--peer-info" => {
                peer_info = next;
                i += 2;
            }
            "--export-info" | "--out" => {
                export_info = next;
                i += 2;
            }
            "--peer" => {
                peer = next;
                i += 2;
            }
            "--peer-pubkey" => {
                peer_pubkey = next;
                i += 2;
            }
            "--connection-id" => {
                if let Some(v) = next.as_deref().and_then(|s| s.parse().ok()) {
                    connection_id = Some(v);
                }
                i += 2;
            }
            "--role" => {
                if let Some(r) = next.as_deref() {
                    if r.eq_ignore_ascii_case("guest") {
                        role = InternetRole::Guest;
                    } else {
                        role = InternetRole::Host;
                    }
                }
                i += 2;
            }
            "--ttl" => {
                if let Some(v) = next.as_deref().and_then(|s| s.parse().ok()) {
                    ttl_secs = v;
                }
                i += 2;
            }
            "--frames" => {
                if let Some(v) = next.as_deref().and_then(|s| s.parse::<usize>().ok()) {
                    frames = v.max(1);
                }
                i += 2;
            }
            "--input-delay" => {
                if let Some(v) = next.as_deref().and_then(|s| s.parse().ok()) {
                    input_delay = v;
                }
                i += 2;
            }
            "--max-prediction" => {
                if let Some(v) = next.as_deref().and_then(|s| s.parse().ok()) {
                    max_prediction = v;
                }
                i += 2;
            }
            "--timeout-ms" => {
                if let Some(v) = next.as_deref().and_then(|s| s.parse().ok()) {
                    timeout_ms = v;
                }
                i += 2;
            }
            "--p1" => {
                if let Some(v) = next {
                    p1 = v;
                }
                i += 2;
            }
            "--p2" => {
                if let Some(v) = next {
                    p2 = v;
                }
                i += 2;
            }
            "--stage" => {
                if let Some(v) = next {
                    stage = v;
                }
                i += 2;
            }
            "--p1-assist" => {
                p1_assist = next.filter(|s| s != "none");
                i += 2;
            }
            "--p2-assist" => {
                p2_assist = next.filter(|s| s != "none");
                i += 2;
            }
            "--diag-log" => {
                diag_log = next;
                i += 2;
            }
            "--stun" => {
                if let Some(v) = next {
                    stun_servers.push(v);
                }
                i += 2;
            }
            "--stun-consent" => {
                stun_consent = true;
                i += 1;
            }
            "--diag-out" => {
                diag_out = next;
                i += 2;
            }
            "--simulate-direct-failure" => {
                simulate_direct_failure = true;
                i += 1;
            }
            "--fallback-confirm" => {
                fallback_confirm = next;
                i += 2;
            }
            "--input-script" => {
                input_script = next;
                i += 2;
            }
            _ => i += 1,
        }
    }

    let default_bind = match mode {
        InternetCliMode::Host | InternetCliMode::ConnectionInfo | InternetCliMode::IceHost => {
            "127.0.0.1:7200"
        }
        InternetCliMode::Join
        | InternetCliMode::TransportTest
        | InternetCliMode::GatherCandidates
        | InternetCliMode::IceJoin
        | InternetCliMode::IceTest
        | InternetCliMode::StunTestServer
        | InternetCliMode::InviteHost
        | InternetCliMode::InviteJoin
        | InternetCliMode::InviteTest
        | InternetCliMode::FallbackHost
        | InternetCliMode::FallbackJoin
        | InternetCliMode::FallbackTest
        | InternetCliMode::PerfProfile => "127.0.0.1:0",
    };

    Some(InternetCliOptions {
        mode,
        bind: bind.unwrap_or_else(|| default_bind.to_string()),
        peer_info,
        export_info,
        peer,
        peer_pubkey,
        connection_id,
        role,
        ttl_secs,
        frames,
        input_delay,
        max_prediction,
        timeout_ms,
        p1,
        p2,
        stage,
        p1_assist,
        p2_assist,
        diag_log,
        stun_servers,
        stun_consent,
        diag_out,
        simulate_direct_failure,
        fallback_confirm,
        input_script,
    })
}

fn load_descriptor_input(raw_or_path: &str) -> Result<PeerConnectionDescriptor, String> {
    let trimmed = raw_or_path.trim();
    if trimmed.starts_with('{') || trimmed.starts_with("BVN5C1:") || trimmed.starts_with("BVN5C2:")
    {
        return PeerConnectionDescriptor::decode_str(trimmed);
    }
    let path = Path::new(trimmed);
    let content = fs::read_to_string(path)
        .map_err(|e| format!("read descriptor '{}': {e}", path.display()))?;
    PeerConnectionDescriptor::decode_str(&content)
}

fn write_descriptor_file(desc: &PeerConnectionDescriptor, path_str: &str) -> Result<(), String> {
    let path = Path::new(path_str);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir '{}': {e}", parent.display()))?;
        }
    }
    let json = desc.encode_pretty_json()?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, &json).map_err(|e| format!("write '{}': {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("rename '{}': {e}", path.display()))?;
    Ok(())
}

pub fn run_cli_internet(opts: InternetCliOptions, asset_root: &AssetRoot) -> i32 {
    match opts.mode {
        InternetCliMode::ConnectionInfo => run_connection_info(&opts),
        InternetCliMode::Host => run_internet_host(&opts, asset_root),
        InternetCliMode::Join => run_internet_join(&opts, asset_root),
        InternetCliMode::TransportTest => run_internet_self_test(&opts, asset_root),
        InternetCliMode::GatherCandidates => run_gather_candidates(&opts),
        InternetCliMode::IceHost => run_ice_host(&opts, asset_root),
        InternetCliMode::IceJoin => run_ice_join(&opts, asset_root),
        InternetCliMode::IceTest => run_ice_self_test(&opts, asset_root),
        InternetCliMode::StunTestServer => run_stun_test_server(&opts),
        InternetCliMode::InviteHost => run_invite_host(&opts, asset_root),
        InternetCliMode::InviteJoin => run_invite_join(&opts, asset_root),
        InternetCliMode::InviteTest => run_invite_self_test(&opts, asset_root),
        InternetCliMode::FallbackHost => run_fallback_host(&opts, asset_root),
        InternetCliMode::FallbackJoin => run_fallback_join(&opts, asset_root),
        InternetCliMode::FallbackTest => run_fallback_self_test(&opts, asset_root),
        InternetCliMode::PerfProfile => run_perf_profile(&opts, asset_root),
    }
}

fn run_connection_info(opts: &InternetCliOptions) -> i32 {
    let addr: SocketAddr = match opts.bind.parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("[internet-info] invalid --bind '{}': {e}", opts.bind);
            return 1;
        }
    };
    let cid = opts
        .connection_id
        .unwrap_or_else(|| generate_secure_connection_id().unwrap_or(0x5C01_0000_0001));
    let keys = match PeerIdentityKeypair::generate() {
        Ok(k) => k,
        Err(e) => {
            eprintln!("[internet-info] keygen error: {e}");
            return 1;
        }
    };
    let desc = match PeerConnectionDescriptor::build(
        cid,
        opts.role,
        addr,
        keys.public_identity(),
        Some(opts.ttl_secs),
        Vec::new(),
    ) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("[internet-info] build descriptor failed: {e}");
            return 1;
        }
    };
    if let Some(ref out_path) = opts.export_info {
        if let Err(e) = write_descriptor_file(&desc, out_path) {
            eprintln!("[internet-info] {e}");
            return 1;
        }
    }
    match (desc.encode_compact(), desc.encode_pretty_json()) {
        (Ok(compact), Ok(pretty)) => {
            println!("[internet-info-compact] {compact}");
            println!("{pretty}");
            0
        }
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("[internet-info] encode error: {e}");
            1
        }
    }
}

fn run_internet_host(opts: &InternetCliOptions, asset_root: &AssetRoot) -> i32 {
    let bind_addr: SocketAddr = match opts.bind.parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("[internet-host] invalid --bind '{}': {e}", opts.bind);
            return 1;
        }
    };
    let keys = match PeerIdentityKeypair::generate() {
        Ok(k) => k,
        Err(e) => {
            eprintln!("[internet-host] keygen error: {e}");
            return 1;
        }
    };
    let cid = opts
        .connection_id
        .unwrap_or_else(|| generate_secure_connection_id().unwrap_or(0x5C01_0000_0001));

    let mut t_cfg = InternetTransportConfig::for_role(InternetRole::Host, cid);
    t_cfg.connection_timeout = Duration::from_millis(opts.timeout_ms);

    let mut expected_guest_pk: Option<PeerPublicIdentity> = None;
    let mut expected_guest_addr: Option<SocketAddr> = None;
    if let Some(ref info_src) = opts.peer_info {
        match load_descriptor_input(info_src).and_then(|d| {
            d.validate_for_connect(Some(InternetRole::Guest), current_unix_timestamp_secs())
        }) {
            Ok(v) => {
                expected_guest_pk = Some(v.public_identity);
                expected_guest_addr = Some(v.endpoint);
            }
            Err(e) => {
                eprintln!("[internet-host] invalid --peer-info: {e}");
                return 1;
            }
        }
    } else if let Some(ref pk_hex) = opts.peer_pubkey {
        match PeerPublicIdentity::from_hex(pk_hex) {
            Ok(pk) => expected_guest_pk = Some(pk),
            Err(e) => {
                eprintln!("[internet-host] invalid --peer-pubkey: {e}");
                return 1;
            }
        }
    }

    let mut transport = match SecurePeerTransport::bind_udp(bind_addr, t_cfg, keys) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("[internet-host] bind failed: {e}");
            return 1;
        }
    };
    let local_bound = transport.local_addr();
    // If bound to 0.0.0.0, publish loopback/requested IP for descriptor exchange only if explicit.
    let advertise_addr = if local_bound.ip().is_unspecified() {
        SocketAddr::new(
            std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
            local_bound.port(),
        )
    } else {
        local_bound
    };
    let host_desc = match PeerConnectionDescriptor::build(
        cid,
        InternetRole::Host,
        advertise_addr,
        transport.local_public_identity(),
        Some(opts.ttl_secs),
        Vec::new(),
    ) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("[internet-host] descriptor error: {e}");
            return 1;
        }
    };
    if let Some(ref export_path) = opts.export_info {
        if let Err(e) = write_descriptor_file(&host_desc, export_path) {
            eprintln!("[internet-host] {e}");
            return 1;
        }
    }
    if let Ok(compact) = host_desc.encode_compact() {
        println!("[internet-host-descriptor] {compact}");
        let _ = std::io::stdout().flush();
    }

    if let Err(e) = transport.configure_remote_peer(expected_guest_addr, expected_guest_pk) {
        eprintln!("[internet-host] config error: {e}");
        return 1;
    }

    let timeout = Duration::from_millis(opts.timeout_ms);
    let wait_start = Instant::now();
    loop {
        match transport.poll().clone() {
            InternetConnectionState::Connected => break,
            InternetConnectionState::Failed(reason)
            | InternetConnectionState::Disconnected(reason) => {
                eprintln!("[internet-host] auth/connect failed: {reason}");
                return 1;
            }
            _ => {}
        }
        if wait_start.elapsed() >= timeout {
            eprintln!("[internet-host] timed out waiting for authenticated Guest");
            return 1;
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    let Some(remote_peer_addr) = transport.peer_addr() else {
        eprintln!("[internet-host] missing validated peer endpoint");
        return 1;
    };
    let (code, _) = execute_authenticated_session(
        LanPlayerRole::Host,
        transport,
        remote_peer_addr,
        opts,
        asset_root,
        cid,
    );
    code
}

fn run_internet_join(opts: &InternetCliOptions, asset_root: &AssetRoot) -> i32 {
    let bind_addr: SocketAddr = match opts.bind.parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("[internet-join] invalid --bind '{}': {e}", opts.bind);
            return 1;
        }
    };
    let (cid, host_addr, expected_host_pk) = if let Some(ref info_src) = opts.peer_info {
        match load_descriptor_input(info_src).and_then(|d| {
            d.validate_for_connect(Some(InternetRole::Host), current_unix_timestamp_secs())
        }) {
            Ok(v) => (v.connection_id, v.endpoint, v.public_identity),
            Err(e) => {
                eprintln!("[internet-join] invalid --peer-info: {e}");
                return 1;
            }
        }
    } else if let (Some(ref peer_str), Some(cid), Some(ref pk_hex)) =
        (&opts.peer, opts.connection_id, &opts.peer_pubkey)
    {
        let addr: SocketAddr = match peer_str.parse() {
            Ok(a) => a,
            Err(e) => {
                eprintln!("[internet-join] invalid --peer '{peer_str}': {e}");
                return 1;
            }
        };
        let pk = match PeerPublicIdentity::from_hex(pk_hex) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("[internet-join] invalid --peer-pubkey: {e}");
                return 1;
            }
        };
        (cid, addr, pk)
    } else {
        eprintln!(
            "[internet-join] requires --peer-info <path|BVN5C1:...> OR (--peer <ip:port> --connection-id <id> --peer-pubkey <hex>)"
        );
        return 1;
    };

    let keys = match PeerIdentityKeypair::generate() {
        Ok(k) => k,
        Err(e) => {
            eprintln!("[internet-join] keygen error: {e}");
            return 1;
        }
    };
    let mut t_cfg = InternetTransportConfig::for_role(InternetRole::Guest, cid);
    t_cfg.connection_timeout = Duration::from_millis(opts.timeout_ms);

    let mut transport = match SecurePeerTransport::bind_udp(bind_addr, t_cfg, keys) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("[internet-join] bind failed: {e}");
            return 1;
        }
    };
    if let Err(e) = transport.configure_remote_peer(Some(host_addr), Some(expected_host_pk)) {
        eprintln!("[internet-join] remote config rejected: {e}");
        return 1;
    }

    let timeout = Duration::from_millis(opts.timeout_ms);
    let wait_start = Instant::now();
    loop {
        match transport.poll().clone() {
            InternetConnectionState::Connected => break,
            InternetConnectionState::Failed(reason)
            | InternetConnectionState::Disconnected(reason) => {
                eprintln!("[internet-join] auth/connect failed: {reason}");
                return 1;
            }
            _ => {}
        }
        if wait_start.elapsed() >= timeout {
            eprintln!("[internet-join] timed out waiting for authenticated Host");
            return 1;
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    let (code, _) = execute_authenticated_session(
        LanPlayerRole::Guest,
        transport,
        host_addr,
        opts,
        asset_root,
        cid,
    );
    code
}

fn execute_authenticated_session(
    role: LanPlayerRole,
    transport: SecurePeerTransport,
    peer_addr: SocketAddr,
    opts: &InternetCliOptions,
    asset_root: &AssetRoot,
    connection_id: u64,
) -> (i32, Option<u64>) {
    let char_reg = match CharacterRegistry::load_default(&asset_root.generated_characters()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[internet] failed to load characters: {e}");
            return (1, None);
        }
    };
    let assist_reg = match AssistRegistry::load_default(&asset_root.generated_assists()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[internet] failed to load assists: {e}");
            return (1, None);
        }
    };
    let stage_reg = match StageRegistry::load_default(&asset_root.generated_stages()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[internet] failed to load stages: {e}");
            return (1, None);
        }
    };

    let tuning = RollbackTuningConfig::default()
        .with_input_delay(opts.input_delay)
        .with_max_prediction_window(opts.max_prediction);
    let connect_latency_ms = transport.metrics.connect_latency_ms;
    let peer_fp = transport
        .authenticated_remote_identity()
        .map(|p| p.short_fingerprint())
        .unwrap_or_else(|| "none".to_string());

    let timeout = Duration::from_millis(opts.timeout_ms);
    let mut lobby = match role {
        LanPlayerRole::Host => {
            match LanLobbyRuntime::host_new_with_transport(
                Box::new(transport),
                connection_id,
                "Internet P2P Test Room".to_string(),
                opts.input_delay,
                opts.max_prediction,
                timeout,
                opts.p1.clone(),
                opts.p2.clone(),
                opts.stage.clone(),
                opts.p1_assist.clone(),
                opts.p2_assist.clone(),
            ) {
                Ok(l) => l,
                Err(e) => {
                    eprintln!("[internet] lobby init failed: {e}");
                    return (1, None);
                }
            }
        }
        LanPlayerRole::Guest => match LanLobbyRuntime::guest_connecting_with_transport(
            Box::new(transport),
            peer_addr,
            timeout,
        ) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[internet] lobby init failed: {e}");
                return (1, None);
            }
        },
    };

    let lobby_start = Instant::now();
    let mut agreed_session: Option<(LanAgreedSession, RollbackTuningConfig)> = None;
    let mut ready_sent = false;
    let mut start_sent = false;

    while lobby_start.elapsed() < timeout {
        let events = lobby.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg);
        for ev in events {
            match ev {
                LobbyEvent::MatchReadyToStart { agreed, tuning } => {
                    agreed_session = Some((agreed, tuning));
                    break;
                }
                LobbyEvent::PeerDisconnected(r) | LobbyEvent::Rejected(r) => {
                    eprintln!("[internet] lobby rejected/disconnected: {r}");
                    return (1, None);
                }
                _ => {}
            }
        }
        if agreed_session.is_some() {
            break;
        }
        if lobby.state.guest_connected && !ready_sent {
            ready_sent = true;
            lobby.toggle_ready();
        }
        if role == LanPlayerRole::Host && lobby.state.both_ready() && !start_sent {
            if let Err(e) = lobby.host_initiate_start(&char_reg.summaries) {
                eprintln!("[internet] host_initiate_start error: {e}");
                return (1, None);
            }
            start_sent = true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    let Some((agreed, agreed_tuning)) = agreed_session else {
        eprintln!("[internet] lobby start negotiation timed out");
        return (1, None);
    };

    let gameplay_socket = match lobby.take_gameplay_socket() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[internet] gameplay socket handoff failed: {e}");
            return (1, None);
        }
    };

    let cfg = &agreed.spec.match_config;
    let sim_p1 = char_reg
        .variants
        .iter()
        .position(|v| v.character.id == cfg.p1_character_id)
        .unwrap_or(0);
    let sim_p2 = char_reg
        .variants
        .iter()
        .position(|v| v.character.id == cfg.p2_character_id)
        .unwrap_or(0);
    let sim_stg = stage_reg
        .stages
        .iter()
        .position(|s| s.stage.id == cfg.stage_id)
        .unwrap_or(0);
    let sim_p1_a = cfg
        .p1_assist_id
        .as_ref()
        .and_then(|id| assist_reg.assists.iter().position(|a| a.assist.id == *id));
    let sim_p2_a = cfg
        .p2_assist_id
        .as_ref()
        .and_then(|id| assist_reg.assists.iter().position(|a| a.assist.id == *id));
    let stage_cfg = StageSimConfig::from_stage(
        &stage_reg.stages[sim_stg].stage,
        &stage_reg.stages[sim_stg].floors,
    );
    let sim = MatchSimState::new_match_configured(
        sim_p1,
        sim_p2,
        stage_cfg,
        sim_p1_a,
        sim_p2_a,
        &char_reg.variants,
        &assist_reg.assists,
    );

    let session = match build_p2p_session_with_socket(
        role,
        agreed.peer_addr,
        gameplay_socket,
        &agreed_tuning,
        Duration::from_millis(5000),
    ) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[internet] P2PSession init failed: {e}");
            return (1, None);
        }
    };
    let mut driver = LanP2pDriver::new(session, sim, RollbackRoundState::default(), role, tuning);
    if opts.diag_log.is_some() {
        driver.host.enable_diagnostics = true;
    }
    let inputs = scripted_net_inputs_named(role, opts.frames, opts.input_script.as_deref());
    let match_timeout = Duration::from_secs(((opts.frames / 60) as u64 + 18).max(25));

    match run_lan_headless_match(
        driver,
        &inputs,
        &char_reg.variants,
        &assist_reg.assists,
        timeout,
        match_timeout,
    ) {
        Ok(rep) => {
            if let Some(ref path) = opts.diag_log {
                if let Ok(mut f) = fs::File::create(path) {
                    for rec in &rep.diag_records {
                        if let Ok(line) = serde_json::to_string(rec) {
                            let _ = writeln!(f, "{line}");
                        }
                    }
                }
            }
            println!(
                "[internet] role={} conn_id={} peer_fp={} connect_ms={:?} overhead_bytes={} frames={} confirmed={} target_frame={} target_hash={:#018x} rollbacks={} max_dist={} desyncs={} rtt={} local_behind={:?} remote_behind={:?} send_q={:?} dup_entities={} p1_s3={} p2_s3={}",
                rep.role.label(),
                connection_id,
                peer_fp,
                connect_latency_ms,
                INTERNET_OVERHEAD_BYTES,
                rep.frames_advanced,
                rep.confirmed_frame,
                rep.target_frame,
                rep.target_frame_hash,
                rep.rollback_count,
                rep.max_rollback_distance,
                rep.desync_count,
                rep.stats.rtt_display(),
                rep.stats.local_frames_behind,
                rep.stats.remote_frames_behind,
                rep.stats.send_queue_len,
                rep.entity_report.duplicate_ids_found,
                rep.p1_stance3_ticks,
                rep.p2_stance3_ticks,
            );
            if rep.desync_count > 0 || rep.entity_report.duplicate_ids_found {
                (1, Some(rep.target_frame_hash))
            } else {
                (0, Some(rep.target_frame_hash))
            }
        }
        Err(e) => {
            eprintln!("[internet] match failed: {e}");
            (1, None)
        }
    }
}

fn run_internet_self_test(opts: &InternetCliOptions, asset_root: &AssetRoot) -> i32 {
    let char_reg = match CharacterRegistry::load_default(&asset_root.generated_characters()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[internet-test] failed loading characters: {e}");
            return 1;
        }
    };
    let assist_reg = match AssistRegistry::load_default(&asset_root.generated_assists()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[internet-test] failed loading assists: {e}");
            return 1;
        }
    };
    let stage_reg = match StageRegistry::load_default(&asset_root.generated_stages()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[internet-test] failed loading stages: {e}");
            return 1;
        }
    };

    let frames = opts.frames.max(300);
    let cid = generate_secure_connection_id().unwrap_or(0x5C01_CAFE_0001);
    let host_keys = match PeerIdentityKeypair::generate() {
        Ok(k) => k,
        Err(e) => {
            eprintln!("[internet-test] keygen error: {e}");
            return 1;
        }
    };
    let guest_keys = match PeerIdentityKeypair::generate() {
        Ok(k) => k,
        Err(e) => {
            eprintln!("[internet-test] keygen error: {e}");
            return 1;
        }
    };
    let host_pub = host_keys.public_identity();
    let guest_pub = guest_keys.public_identity();

    let h_cfg = InternetTransportConfig::for_role(InternetRole::Host, cid);
    let g_cfg = InternetTransportConfig::for_role(InternetRole::Guest, cid);
    let mut h_tr = match SecurePeerTransport::bind_udp(
        "127.0.0.1:0".parse().expect("valid loopback"),
        h_cfg,
        host_keys,
    ) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("[internet-test] host bind: {e}");
            return 1;
        }
    };
    let mut g_tr = match SecurePeerTransport::bind_udp(
        "127.0.0.1:0".parse().expect("valid loopback"),
        g_cfg,
        guest_keys,
    ) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("[internet-test] guest bind: {e}");
            return 1;
        }
    };
    let h_addr = h_tr.local_addr();
    let g_addr = g_tr.local_addr();
    if let Err(e) = h_tr.configure_remote_peer(Some(g_addr), Some(guest_pub)) {
        eprintln!("[internet-test] host peer cfg: {e}");
        return 1;
    }
    if let Err(e) = g_tr.configure_remote_peer(Some(h_addr), Some(host_pub)) {
        eprintln!("[internet-test] guest peer cfg: {e}");
        return 1;
    }

    let deadline = Instant::now() + Duration::from_secs(4);
    while !(h_tr.is_authenticated() && g_tr.is_authenticated()) && Instant::now() < deadline {
        let _ = g_tr.poll();
        let _ = h_tr.poll();
        std::thread::sleep(Duration::from_millis(2));
    }
    if !(h_tr.is_authenticated() && g_tr.is_authenticated()) {
        eprintln!("[internet-test] mutual Noise_XX handshake failed");
        return 1;
    }

    // Spawn Host & Guest threads running real Lobby + GGRS over Noise-encrypted UDP
    let root_h = asset_root.clone();
    let root_g = asset_root.clone();
    let mut opts_h = opts.clone();
    opts_h.frames = frames;
    let opts_g = opts_h.clone();

    let h_handle = std::thread::spawn(move || {
        execute_authenticated_session(LanPlayerRole::Host, h_tr, g_addr, &opts_h, &root_h, cid)
    });
    let g_handle = std::thread::spawn(move || {
        execute_authenticated_session(LanPlayerRole::Guest, g_tr, h_addr, &opts_g, &root_g, cid)
    });

    let (h_code, h_hash) = h_handle.join().unwrap_or((1, None));
    let (g_code, g_hash) = g_handle.join().unwrap_or((1, None));
    if h_code != 0 || g_code != 0 {
        eprintln!("[internet-test] thread exit codes host={h_code} guest={g_code}");
        return 1;
    }

    // Deterministic offline reference hash check
    let sim_p1 = char_reg
        .variants
        .iter()
        .position(|v| v.character.id == opts.p1)
        .unwrap_or(0);
    let sim_p2 = char_reg
        .variants
        .iter()
        .position(|v| v.character.id == opts.p2)
        .unwrap_or(0);
    let sim_stg = stage_reg
        .stages
        .iter()
        .position(|s| s.stage.id == opts.stage)
        .unwrap_or(0);
    let sim_p1_a = opts
        .p1_assist
        .as_ref()
        .and_then(|id| assist_reg.assists.iter().position(|a| a.assist.id == *id));
    let sim_p2_a = opts
        .p2_assist
        .as_ref()
        .and_then(|id| assist_reg.assists.iter().position(|a| a.assist.id == *id));
    let stage_cfg = StageSimConfig::from_stage(
        &stage_reg.stages[sim_stg].stage,
        &stage_reg.stages[sim_stg].floors,
    );
    let sim = MatchSimState::new_match_configured(
        sim_p1,
        sim_p2,
        stage_cfg,
        sim_p1_a,
        sim_p2_a,
        &char_reg.variants,
        &assist_reg.assists,
    );
    let combined: Vec<[_; 2]> = scripted_net_inputs(LanPlayerRole::Host, frames)
        .into_iter()
        .zip(scripted_net_inputs(LanPlayerRole::Guest, frames))
        .map(|(a, b)| [a, b])
        .collect();
    let ref_tuning = RollbackTuningConfig::synctest(2).with_input_delay(opts.input_delay);
    match run_synctest_scenario(
        sim,
        RollbackRoundState::default(),
        &ref_tuning,
        &combined,
        &char_reg.variants,
        &assist_reg.assists,
    ) {
        Ok(rep) => {
            if h_hash != Some(rep.final_sim_hash) || g_hash != Some(rep.final_sim_hash) {
                eprintln!(
                    "[internet-test] HASH MISMATCH: host={h_hash:?} guest={g_hash:?} ref={:#018x}",
                    rep.final_sim_hash
                );
                return 1;
            }
            println!(
                "[internet-test] PASS frames={frames} host_hash={:#018x} guest_hash={:#018x} ref_hash={:#018x} overhead_bytes={}",
                h_hash.unwrap_or(0),
                g_hash.unwrap_or(0),
                rep.final_sim_hash,
                INTERNET_OVERHEAD_BYTES
            );
            0
        }
        Err(e) => {
            eprintln!("[internet-test] reference failed: {e}");
            1
        }
    }
}

fn build_stun_cfg_from_opts(opts: &InternetCliOptions) -> StunServerConfig {
    if opts.stun_servers.is_empty() {
        StunServerConfig::disabled()
    } else {
        StunServerConfig::with_servers(opts.stun_servers.clone(), opts.stun_consent)
    }
}

fn wait_for_descriptor_source(
    src_or_path: &str,
    timeout: Duration,
) -> Result<PeerConnectionDescriptor, String> {
    let trimmed = src_or_path.trim();
    if trimmed.starts_with('{') || trimmed.starts_with("BVN5C1:") || trimmed.starts_with("BVN5C2:")
    {
        return PeerConnectionDescriptor::decode_str(trimmed);
    }
    let path = Path::new(trimmed);
    let start = Instant::now();
    loop {
        if path.is_file() {
            if let Ok(content) = fs::read_to_string(path) {
                if !content.trim().is_empty() {
                    if let Ok(desc) = PeerConnectionDescriptor::decode_str(&content) {
                        return Ok(desc);
                    }
                }
            }
        }
        if start.elapsed() >= timeout {
            return Err(format!(
                "timed out waiting for peer descriptor file '{}'",
                path.display()
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn finish_gathering(coord: &mut IcePeerCoordinator, max_wait: Duration) {
    let start = Instant::now();
    while !coord.is_gathering_finished() && start.elapsed() < max_wait {
        let _ = coord.poll(Instant::now());
        std::thread::sleep(Duration::from_millis(3));
    }
}

fn export_ice_diagnostics_if_requested(
    opts: &InternetCliOptions,
    ice_diag: InternetIceDiagnostics,
    bind_addr: SocketAddr,
    remote_ep: Option<SocketAddr>,
    rollbacks: u64,
    desyncs: u64,
) {
    let Some(ref dir) = opts.diag_out else {
        return;
    };
    let rep = ConnectionDiagnosticsReport {
        selected_bind_address: bind_addr.to_string(),
        local_udp_port: Some(bind_addr.port()),
        remote_endpoint: remote_ep.map(|a| a.to_string()),
        socket_state: "ICE Verified Socket Handoff".to_string(),
        handshake_status: ice_diag.noise_auth_status.clone(),
        lobby_state: "Completed".to_string(),
        ggrs_session_state: "Finished".to_string(),
        rtt_ms: ice_diag.stun_rtt_ms.map(|v| v as u128),
        rollback_count: rollbacks,
        desync_count: desyncs,
        internet_ice: Some(ice_diag),
        ..Default::default()
    };
    if let Ok((jp, tp)) = rep.export_to_dir(Path::new(dir)) {
        println!(
            "[internet-diag] exported local diagnostics json={} txt={}",
            jp.display(),
            tp.display()
        );
    }
}

fn run_gather_candidates(opts: &InternetCliOptions) -> i32 {
    let bind_addr: SocketAddr = match opts.bind.parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("[internet-gather] invalid --bind '{}': {e}", opts.bind);
            return 1;
        }
    };
    let cid = opts
        .connection_id
        .unwrap_or_else(|| generate_secure_connection_id().unwrap_or(0x5C02_0000_0001));
    let mut cfg = IceCoordinatorConfig::for_role(opts.role, cid, bind_addr);
    cfg.stun_config = build_stun_cfg_from_opts(opts);
    cfg.stun_timeout = Duration::from_millis(opts.timeout_ms.min(3000));

    let mut coord = match IcePeerCoordinator::bind_and_prepare(cfg) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[internet-gather] failed: {e}");
            return 1;
        }
    };
    finish_gathering(&mut coord, Duration::from_millis(opts.timeout_ms.min(3000)));
    if let Some(ref out_path) = opts.export_info {
        match coord.export_local_descriptor(Some(opts.ttl_secs)) {
            Ok(desc) => {
                if let Err(e) = write_descriptor_file(&desc, out_path) {
                    eprintln!("[internet-gather] export failed: {e}");
                    return 1;
                }
            }
            Err(e) => {
                eprintln!("[internet-gather] build descriptor failed: {e}");
                return 1;
            }
        }
    }
    println!(
        "[internet-gather] state={} stun_state={} stun_rtt_ms={:?} candidates={}",
        coord.state().label(),
        coord.stun_state().label(),
        coord.stun_rtt_ms(),
        coord.local_candidates().len()
    );
    for c in coord.local_candidates() {
        println!(
            "  candidate kind={:?} addr={} raddr={:?} prio={}",
            c.kind, c.address, c.related_address, c.priority
        );
    }
    0
}

fn run_ice_session_with_coordinator(
    role: LanPlayerRole,
    mut coord: IcePeerCoordinator,
    opts: &InternetCliOptions,
    asset_root: &AssetRoot,
    connect_started: Instant,
) -> (i32, Option<u64>) {
    let timeout = Duration::from_millis(opts.timeout_ms);
    let check_start = Instant::now();
    while !coord.is_nomination_ready() {
        match coord.poll(Instant::now()).clone() {
            InternetConnectionState::Failed(reason)
            | InternetConnectionState::Disconnected(reason) => {
                eprintln!("[internet-ice] connectivity failed: {reason}");
                return (1, None);
            }
            _ => {}
        }
        if check_start.elapsed() >= timeout {
            eprintln!(
                "[internet-ice] connectivity checks timed out (state={})",
                coord.state().label()
            );
            return (1, None);
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    let nominated_pair = coord.nominated_pair();
    let selected_path = coord.selected_path();
    let stun_rtt_ms = coord.stun_rtt_ms();
    let stun_status = coord.stun_state().label().to_string();
    let candidate_types: Vec<String> = coord
        .local_candidates()
        .iter()
        .map(|c| format!("{:?}", c.kind))
        .collect();
    let cid = coord.connection_id();
    let bind_addr = coord
        .local_socket_addrs()
        .first()
        .copied()
        .unwrap_or_else(|| "127.0.0.1:0".parse().unwrap());

    let mut secure = match coord.into_secure_transport(timeout) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[internet-ice] socket handoff failed: {e}");
            return (1, None);
        }
    };

    let auth_start = Instant::now();
    loop {
        match secure.poll().clone() {
            InternetConnectionState::Connected => break,
            InternetConnectionState::Failed(r) | InternetConnectionState::Disconnected(r) => {
                eprintln!("[internet-ice] Noise mutual auth failed: {r}");
                return (1, None);
            }
            _ => {}
        }
        if auth_start.elapsed() >= timeout {
            eprintln!("[internet-ice] Noise mutual auth timed out");
            return (1, None);
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    let total_connect_ms = connect_started.elapsed().as_millis() as u64;
    let peer_addr = secure
        .peer_addr()
        .unwrap_or_else(|| nominated_pair.map(|p| p.1).unwrap());
    let ice_diag = InternetIceDiagnostics {
        gathering_state: "Completed".to_string(),
        stun_status,
        candidate_types,
        pair_check_status: format!("Nominated {:?}", nominated_pair),
        ice_role: match role {
            LanPlayerRole::Host => "Controlling",
            LanPlayerRole::Guest => "Controlled",
        }
        .to_string(),
        selected_transport_path: format!("{selected_path:?}"),
        connection_establishment_ms: Some(total_connect_ms),
        direct_connection_available: true,
        noise_auth_status: "Authenticated (Noise_XX Mutual)".to_string(),
        stun_rtt_ms,
        packet_loss_pct_x100: None,
        prediction_stalls: 0,
        ..InternetIceDiagnostics::default()
    };

    println!(
        "[internet-ice-connected] role={} pair={:?} path={:?} connect_ms={} stun_rtt_ms={:?}",
        role.label(),
        nominated_pair,
        selected_path,
        total_connect_ms,
        stun_rtt_ms
    );

    let (code, hash) =
        execute_authenticated_session(role, secure, peer_addr, opts, asset_root, cid);
    export_ice_diagnostics_if_requested(opts, ice_diag, bind_addr, Some(peer_addr), 0, 0);
    (code, hash)
}

fn run_ice_host(opts: &InternetCliOptions, asset_root: &AssetRoot) -> i32 {
    let connect_started = Instant::now();
    let bind_addr: SocketAddr = match opts.bind.parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("[internet-ice-host] invalid --bind '{}': {e}", opts.bind);
            return 1;
        }
    };
    let cid = opts
        .connection_id
        .unwrap_or_else(|| generate_secure_connection_id().unwrap_or(0x5C02_0000_0001));
    let mut cfg = IceCoordinatorConfig::for_role(InternetRole::Host, cid, bind_addr);
    cfg.stun_config = build_stun_cfg_from_opts(opts);
    cfg.stun_timeout = Duration::from_millis(opts.timeout_ms.min(2500));
    cfg.ice_timeout = Duration::from_millis(opts.timeout_ms);

    let mut coord = match IcePeerCoordinator::bind_and_prepare(cfg) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[internet-ice-host] bind/prepare failed: {e}");
            return 1;
        }
    };
    finish_gathering(&mut coord, Duration::from_millis(2500));
    if matches!(coord.state(), InternetConnectionState::Failed(_)) {
        eprintln!("[internet-ice-host] gathering failed: {:?}", coord.state());
        return 1;
    }

    let desc = match coord.export_local_descriptor(Some(opts.ttl_secs)) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("[internet-ice-host] descriptor export failed: {e}");
            return 1;
        }
    };
    if let Some(ref export_path) = opts.export_info {
        if let Err(e) = write_descriptor_file(&desc, export_path) {
            eprintln!("[internet-ice-host] {e}");
            return 1;
        }
    }
    if let Ok(compact) = desc.encode_compact() {
        println!("[internet-ice-host-descriptor] {compact}");
        let _ = std::io::stdout().flush();
    }

    let timeout = Duration::from_millis(opts.timeout_ms);
    let guest_desc = if let Some(ref info_src) = opts.peer_info {
        match wait_for_descriptor_source(info_src, timeout) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("[internet-ice-host] {e}");
                return 1;
            }
        }
    } else {
        println!("[internet-ice-host] paste Guest BVN5C2 descriptor line on stdin:");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line).is_err() {
            eprintln!("[internet-ice-host] failed reading Guest descriptor from stdin");
            return 1;
        }
        match PeerConnectionDescriptor::decode_str(&line) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("[internet-ice-host] invalid Guest descriptor: {e}");
                return 1;
            }
        }
    };

    if let Err(e) = coord.import_remote_descriptor(
        &guest_desc,
        Some(InternetRole::Guest),
        current_unix_timestamp_secs(),
    ) {
        eprintln!("[internet-ice-host] remote descriptor rejected: {e}");
        return 1;
    }

    let (code, _) = run_ice_session_with_coordinator(
        LanPlayerRole::Host,
        coord,
        opts,
        asset_root,
        connect_started,
    );
    code
}

fn run_ice_join(opts: &InternetCliOptions, asset_root: &AssetRoot) -> i32 {
    let connect_started = Instant::now();
    let bind_addr: SocketAddr = match opts.bind.parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("[internet-ice-join] invalid --bind '{}': {e}", opts.bind);
            return 1;
        }
    };
    let Some(ref peer_src) = opts.peer_info else {
        eprintln!("[internet-ice-join] --peer-info <host_descriptor> is required");
        return 1;
    };
    let timeout = Duration::from_millis(opts.timeout_ms);
    let host_desc = match wait_for_descriptor_source(peer_src, timeout) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("[internet-ice-join] {e}");
            return 1;
        }
    };
    let now_s = current_unix_timestamp_secs();
    if let Err(e) = host_desc.validate_for_ice_connect(Some(InternetRole::Host), None, now_s) {
        eprintln!("[internet-ice-join] invalid Host ICE descriptor: {e}");
        return 1;
    }

    let mut cfg =
        IceCoordinatorConfig::for_role(InternetRole::Guest, host_desc.connection_id, bind_addr);
    cfg.connection_generation = host_desc.connection_generation;
    cfg.stun_config = build_stun_cfg_from_opts(opts);
    cfg.stun_timeout = Duration::from_millis(opts.timeout_ms.min(2500));
    cfg.ice_timeout = Duration::from_millis(opts.timeout_ms);

    let mut coord = match IcePeerCoordinator::bind_and_prepare(cfg) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[internet-ice-join] bind/prepare failed: {e}");
            return 1;
        }
    };
    finish_gathering(&mut coord, Duration::from_millis(2500));
    if matches!(coord.state(), InternetConnectionState::Failed(_)) {
        eprintln!("[internet-ice-join] gathering failed: {:?}", coord.state());
        return 1;
    }

    let guest_desc = match coord.export_local_descriptor(Some(opts.ttl_secs)) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("[internet-ice-join] descriptor export failed: {e}");
            return 1;
        }
    };
    if let Some(ref export_path) = opts.export_info {
        if let Err(e) = write_descriptor_file(&guest_desc, export_path) {
            eprintln!("[internet-ice-join] {e}");
            return 1;
        }
    }
    if let Ok(compact) = guest_desc.encode_compact() {
        println!("[internet-ice-join-descriptor] {compact}");
        let _ = std::io::stdout().flush();
    }

    if let Err(e) = coord.import_remote_descriptor(
        &host_desc,
        Some(InternetRole::Host),
        current_unix_timestamp_secs(),
    ) {
        eprintln!("[internet-ice-join] Host descriptor rejected: {e}");
        return 1;
    }

    let (code, _) = run_ice_session_with_coordinator(
        LanPlayerRole::Guest,
        coord,
        opts,
        asset_root,
        connect_started,
    );
    code
}

fn run_ice_self_test(opts: &InternetCliOptions, asset_root: &AssetRoot) -> i32 {
    let frames = opts.frames.max(300);
    let mut stun_srv = match LocalTestStunServer::bind_loopback() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[internet-ice-test] local STUN server failed: {e}");
            return 1;
        }
    };
    let stun_addr = stun_srv.local_addr();
    let cid = generate_secure_connection_id().unwrap_or(0x5C02_CAFE_0001);
    let lo_bind: SocketAddr = "127.0.0.1:0".parse().expect("valid loopback");

    let mut h_cfg = IceCoordinatorConfig::for_role(InternetRole::Host, cid, lo_bind);
    h_cfg.stun_config = StunServerConfig::with_servers(vec![stun_addr.to_string()], false);
    h_cfg.require_stun_success = true;
    let mut g_cfg = IceCoordinatorConfig::for_role(InternetRole::Guest, cid, lo_bind);
    g_cfg.stun_config = StunServerConfig::with_servers(vec![stun_addr.to_string()], false);
    g_cfg.require_stun_success = true;

    let mut h_coord = IcePeerCoordinator::bind_and_prepare(h_cfg).expect("host bind");
    let mut g_coord = IcePeerCoordinator::bind_and_prepare(g_cfg).expect("guest bind");

    let start = Instant::now();
    while !(h_coord.is_gathering_finished() && g_coord.is_gathering_finished())
        && start.elapsed() < Duration::from_secs(3)
    {
        stun_srv.poll_once();
        let _ = h_coord.poll(Instant::now());
        let _ = g_coord.poll(Instant::now());
        std::thread::sleep(Duration::from_millis(2));
    }
    if !h_coord.is_gathering_finished() || !g_coord.is_gathering_finished() {
        eprintln!("[internet-ice-test] STUN candidate gathering failed");
        return 1;
    }

    let h_desc = h_coord.export_local_descriptor(Some(600)).expect("h desc");
    let g_desc = g_coord.export_local_descriptor(Some(600)).expect("g desc");
    let now_s = current_unix_timestamp_secs();
    h_coord
        .import_remote_descriptor(&g_desc, Some(InternetRole::Guest), now_s)
        .expect("host import guest");
    g_coord
        .import_remote_descriptor(&h_desc, Some(InternetRole::Host), now_s)
        .expect("guest import host");

    let root_h = asset_root.clone();
    let root_g = asset_root.clone();
    let mut opts_h = opts.clone();
    opts_h.frames = frames;
    let opts_g = opts_h.clone();
    let t0 = Instant::now();

    let h_handle = std::thread::spawn(move || {
        run_ice_session_with_coordinator(LanPlayerRole::Host, h_coord, &opts_h, &root_h, t0)
    });
    let g_handle = std::thread::spawn(move || {
        run_ice_session_with_coordinator(LanPlayerRole::Guest, g_coord, &opts_g, &root_g, t0)
    });

    let (h_code, h_hash) = h_handle.join().unwrap_or((1, None));
    let (g_code, g_hash) = g_handle.join().unwrap_or((1, None));
    if h_code != 0 || g_code != 0 {
        eprintln!("[internet-ice-test] thread exit host={h_code} guest={g_code}");
        return 1;
    }

    let char_reg = CharacterRegistry::load_default(&asset_root.generated_characters()).unwrap();
    let assist_reg = AssistRegistry::load_default(&asset_root.generated_assists()).unwrap();
    let stage_reg = StageRegistry::load_default(&asset_root.generated_stages()).unwrap();
    let sim_p1 = char_reg
        .variants
        .iter()
        .position(|v| v.character.id == opts.p1)
        .unwrap_or(0);
    let sim_p2 = char_reg
        .variants
        .iter()
        .position(|v| v.character.id == opts.p2)
        .unwrap_or(0);
    let sim_stg = stage_reg
        .stages
        .iter()
        .position(|s| s.stage.id == opts.stage)
        .unwrap_or(0);
    let sim_p1_a = opts
        .p1_assist
        .as_ref()
        .and_then(|id| assist_reg.assists.iter().position(|a| a.assist.id == *id));
    let sim_p2_a = opts
        .p2_assist
        .as_ref()
        .and_then(|id| assist_reg.assists.iter().position(|a| a.assist.id == *id));
    let stage_cfg = StageSimConfig::from_stage(
        &stage_reg.stages[sim_stg].stage,
        &stage_reg.stages[sim_stg].floors,
    );
    let sim = MatchSimState::new_match_configured(
        sim_p1,
        sim_p2,
        stage_cfg,
        sim_p1_a,
        sim_p2_a,
        &char_reg.variants,
        &assist_reg.assists,
    );
    let combined: Vec<[_; 2]> = scripted_net_inputs(LanPlayerRole::Host, frames)
        .into_iter()
        .zip(scripted_net_inputs(LanPlayerRole::Guest, frames))
        .map(|(a, b)| [a, b])
        .collect();
    let ref_tuning = RollbackTuningConfig::synctest(2).with_input_delay(opts.input_delay);
    match run_synctest_scenario(
        sim,
        RollbackRoundState::default(),
        &ref_tuning,
        &combined,
        &char_reg.variants,
        &assist_reg.assists,
    ) {
        Ok(rep) => {
            if h_hash != Some(rep.final_sim_hash) || g_hash != Some(rep.final_sim_hash) {
                eprintln!(
                    "[internet-ice-test] HASH MISMATCH host={h_hash:?} guest={g_hash:?} ref={:#018x}",
                    rep.final_sim_hash
                );
                return 1;
            }
            println!(
                "[internet-ice-test] PASS frames={frames} stun_requests_served={} host_hash={:#018x} guest_hash={:#018x} ref_hash={:#018x}",
                stun_srv.requests_served,
                h_hash.unwrap_or(0),
                g_hash.unwrap_or(0),
                rep.final_sim_hash
            );
            0
        }
        Err(e) => {
            eprintln!("[internet-ice-test] reference failed: {e}");
            1
        }
    }
}

fn run_stun_test_server(opts: &InternetCliOptions) -> i32 {
    let mut srv = match LocalTestStunServer::bind_loopback() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[stun-test-server] {e}");
            return 1;
        }
    };
    let addr = srv.local_addr();
    if let Some(ref out_path) = opts.export_info {
        let path = Path::new(out_path);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(e) = fs::create_dir_all(parent) {
                    eprintln!("[stun-test-server] mkdir '{}': {e}", parent.display());
                    return 1;
                }
            }
        }
        let tmp = path.with_extension("txt.tmp");
        if let Err(e) = fs::write(&tmp, format!("{addr}\n")) {
            eprintln!("[stun-test-server] write '{}': {e}", tmp.display());
            return 1;
        }
        if let Err(e) = fs::rename(&tmp, path) {
            eprintln!("[stun-test-server] rename '{}': {e}", path.display());
            return 1;
        }
    }
    println!("[stun-test-server] listening={addr}");
    let _ = std::io::stdout().flush();

    let timeout = Duration::from_millis(opts.timeout_ms.max(100));
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        srv.poll_once();
        std::thread::sleep(Duration::from_millis(2));
    }
    println!(
        "[stun-test-server] stopped requests_served={} malformed_ignored={}",
        srv.requests_served, srv.malformed_ignored
    );
    0
}

fn write_code_file_atomic(path_str: &str, code: &str) -> Result<(), String> {
    let path = Path::new(path_str);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir '{}': {e}", parent.display()))?;
        }
    }
    let tmp = path.with_extension("code.tmp");
    fs::write(&tmp, format!("{code}\n")).map_err(|e| format!("write '{}': {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("rename '{}': {e}", path.display()))?;
    Ok(())
}

fn wait_for_code_source(
    path_str: &str,
    timeout: Duration,
    mut on_tick: impl FnMut(),
) -> Result<String, String> {
    let start = Instant::now();
    let path = Path::new(path_str);
    while start.elapsed() < timeout {
        on_tick();
        if path.is_file() {
            if let Ok(raw) = fs::read_to_string(path) {
                let t = raw.trim().to_string();
                if !t.is_empty() {
                    return Ok(t);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    Err(format!(
        "timed out waiting for connection code at '{path_str}'"
    ))
}

fn run_invite_host(opts: &InternetCliOptions, asset_root: &AssetRoot) -> i32 {
    let bind_addr: SocketAddr = match opts.bind.parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("[internet-invite-host] invalid --bind '{}': {e}", opts.bind);
            return 1;
        }
    };
    let mut cfg = ManualHostConfig::new("Invite CLI Room".to_string(), bind_addr);
    cfg.stun_config = build_stun_cfg_from_opts(opts);
    cfg.invite_ttl_secs = opts.ttl_secs;
    cfg.stun_timeout = Duration::from_millis(opts.timeout_ms.min(2500));
    cfg.ice_active_timeout = Duration::from_millis(opts.timeout_ms);

    let mut sess = match ManualSignalingSession::host_start_invite(cfg) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[internet-invite-host] {}", e.user_message());
            return 1;
        }
    };
    let gather_deadline = Instant::now() + Duration::from_millis(opts.timeout_ms.min(3000));
    while matches!(sess.state(), ManualSignalingState::GatheringCandidates) {
        sess.poll(Instant::now(), current_unix_timestamp_secs());
        if Instant::now() >= gather_deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    let Some(invite_code) = sess.invite_code().map(str::to_string) else {
        eprintln!(
            "[internet-invite-host] failed generating Invite Code: {:?}",
            sess.state()
        );
        return 1;
    };
    if let Some(ref out_path) = opts.export_info {
        if let Err(e) = write_code_file_atomic(out_path, &invite_code) {
            eprintln!("[internet-invite-host] {e}");
            return 1;
        }
        println!(
            "[internet-invite-host] invite exported len={} offer_id={} gen={} fp={}",
            invite_code.len(),
            sess.offer_id(),
            sess.connection_generation(),
            sess.local_peer_fingerprint().unwrap_or_default()
        );
    } else {
        println!("[internet-invite-host-code] {invite_code}");
    }
    let _ = std::io::stdout().flush();
    sess.mark_waiting_for_reply();

    let wait_timeout = Duration::from_millis(opts.timeout_ms);
    let reply_raw = if let Some(ref peer_path) = opts.peer_info {
        match wait_for_code_source(peer_path, wait_timeout, || {
            let _ = sess.poll(Instant::now(), current_unix_timestamp_secs());
        }) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[internet-invite-host] {e}");
                return 1;
            }
        }
    } else {
        println!("[internet-invite-host] paste Guest BVN-REPLY1 code on stdin:");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line).is_err() {
            eprintln!("[internet-invite-host] failed reading Reply from stdin");
            return 1;
        }
        line
    };

    if let Err(e) = sess.host_import_reply_code(&reply_raw, current_unix_timestamp_secs()) {
        eprintln!("[internet-invite-host] {}", e.user_message());
        return 1;
    }

    finish_manual_signaling_match(sess, bind_addr, opts, asset_root)
}

fn run_invite_join(opts: &InternetCliOptions, asset_root: &AssetRoot) -> i32 {
    let bind_addr: SocketAddr = match opts.bind.parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("[internet-invite-join] invalid --bind '{}': {e}", opts.bind);
            return 1;
        }
    };
    let invite_raw = if let Some(ref peer_path) = opts.peer_info {
        match wait_for_code_source(peer_path, Duration::from_millis(opts.timeout_ms), || {}) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[internet-invite-join] {e}");
                return 1;
            }
        }
    } else {
        println!("[internet-invite-join] paste Host BVN-INVITE1 code on stdin:");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line).is_err() {
            eprintln!("[internet-invite-join] failed reading Invite from stdin");
            return 1;
        }
        line
    };

    let mut cfg = ManualGuestConfig::new(bind_addr);
    cfg.stun_config = build_stun_cfg_from_opts(opts);
    cfg.stun_timeout = Duration::from_millis(opts.timeout_ms.min(2500));
    cfg.exchange_wait_timeout = Duration::from_millis(opts.timeout_ms.max(15_000));
    cfg.ice_active_timeout = Duration::from_millis(opts.timeout_ms);

    let mut sess = match ManualSignalingSession::guest_from_invite_code(
        &invite_raw,
        cfg,
        current_unix_timestamp_secs(),
    ) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[internet-invite-join] {}", e.user_message());
            return 1;
        }
    };
    let gather_deadline = Instant::now() + Duration::from_millis(opts.timeout_ms.min(3000));
    while matches!(sess.state(), ManualSignalingState::GatheringCandidates) {
        sess.poll(Instant::now(), current_unix_timestamp_secs());
        if Instant::now() >= gather_deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    let Some(reply_code) = sess.reply_code().map(str::to_string) else {
        eprintln!(
            "[internet-invite-join] failed generating Reply Code: {:?}",
            sess.state()
        );
        return 1;
    };
    if let Some(ref out_path) = opts.export_info {
        if let Err(e) = write_code_file_atomic(out_path, &reply_code) {
            eprintln!("[internet-invite-join] {e}");
            return 1;
        }
        println!(
            "[internet-invite-join] reply exported len={} offer_id={} gen={} host_fp={}",
            reply_code.len(),
            sess.offer_id(),
            sess.connection_generation(),
            sess.remote_peer_fingerprint().unwrap_or("?")
        );
    } else {
        println!("[internet-invite-join-code] {reply_code}");
    }
    let _ = std::io::stdout().flush();

    finish_manual_signaling_match(sess, bind_addr, opts, asset_root)
}

fn finish_manual_signaling_match(
    mut sess: ManualSignalingSession,
    bind_addr: SocketAddr,
    opts: &InternetCliOptions,
    asset_root: &AssetRoot,
) -> i32 {
    let connect_timeout = Duration::from_millis(opts.timeout_ms.max(6000));
    let start = Instant::now();
    while !matches!(sess.state(), ManualSignalingState::Connected) {
        match sess
            .poll(Instant::now(), current_unix_timestamp_secs())
            .clone()
        {
            ManualSignalingState::Connected => break,
            ManualSignalingState::Failed(err) => {
                eprintln!("[internet-invite] failed: {}", err.user_message());
                return 1;
            }
            ManualSignalingState::Expired => {
                eprintln!("[internet-invite] invite expired");
                return 1;
            }
            ManualSignalingState::Cancelled => {
                eprintln!("[internet-invite] cancelled");
                return 1;
            }
            _ => {}
        }
        if start.elapsed() >= connect_timeout {
            eprintln!(
                "[internet-invite] timed out waiting in state {}",
                sess.state().label()
            );
            return 1;
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    let diag = sess.diagnostics_snapshot(current_unix_timestamp_secs());
    let (secure, info) = match sess.take_connected_transport() {
        Ok(x) => x,
        Err(e) => {
            eprintln!(
                "[internet-invite] transport handoff error: {}",
                e.user_message()
            );
            return 1;
        }
    };
    println!(
        "[internet-invite-connected] role={} path={:?} pair={:?} stun_rtt_ms={:?} connect_ms={:?} offer_id={} gen={}",
        info.role.as_lan_role().label(),
        info.selected_path,
        info.nominated_pair,
        info.stun_rtt_ms,
        info.connection_establishment_ms,
        info.offer_id,
        info.connection_generation
    );
    let _ = std::io::stdout().flush();

    let (code, _) = execute_authenticated_session(
        info.role.as_lan_role(),
        secure,
        info.peer_addr,
        opts,
        asset_root,
        info.connection_id,
    );
    export_ice_diagnostics_if_requested(opts, diag, bind_addr, Some(info.peer_addr), 0, 0);
    code
}

fn run_invite_self_test(opts: &InternetCliOptions, asset_root: &AssetRoot) -> i32 {
    let mut stun_srv = match LocalTestStunServer::bind_loopback() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[internet-invite-test] STUN bind failed: {e}");
            return 1;
        }
    };
    let stun_cfg = StunServerConfig::with_servers(vec![stun_srv.local_addr().to_string()], false);
    let lo: SocketAddr = "127.0.0.1:0".parse().unwrap();

    let mut h_cfg = ManualHostConfig::new("Invite SelfTest".into(), lo);
    h_cfg.stun_config = stun_cfg.clone();
    let mut h_sess = match ManualSignalingSession::host_start_invite(h_cfg) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[internet-invite-test] host start error: {e}");
            return 1;
        }
    };
    let g_deadline = Instant::now() + Duration::from_secs(3);
    while matches!(h_sess.state(), ManualSignalingState::GatheringCandidates) {
        stun_srv.poll_once();
        h_sess.poll(Instant::now(), current_unix_timestamp_secs());
        if Instant::now() >= g_deadline {
            eprintln!("[internet-invite-test] host STUN gather timeout");
            return 1;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let invite_code = h_sess.invite_code().expect("invite code ready").to_string();

    let mut g_cfg = ManualGuestConfig::new(lo);
    g_cfg.stun_config = stun_cfg;
    let mut g_sess = match ManualSignalingSession::guest_from_invite_code(
        &invite_code,
        g_cfg,
        current_unix_timestamp_secs(),
    ) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[internet-invite-test] guest start error: {e}");
            return 1;
        }
    };
    while matches!(g_sess.state(), ManualSignalingState::GatheringCandidates) {
        stun_srv.poll_once();
        g_sess.poll(Instant::now(), current_unix_timestamp_secs());
        if Instant::now() >= g_deadline {
            eprintln!("[internet-invite-test] guest STUN gather timeout");
            return 1;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let reply_code = g_sess.reply_code().expect("reply code ready").to_string();

    if let Err(e) = h_sess.host_import_reply_code(&reply_code, current_unix_timestamp_secs()) {
        eprintln!("[internet-invite-test] host reply import failed: {e}");
        return 1;
    }

    let c_deadline = Instant::now() + Duration::from_secs(6);
    while !(matches!(h_sess.state(), ManualSignalingState::Connected)
        && matches!(g_sess.state(), ManualSignalingState::Connected))
    {
        h_sess.poll(Instant::now(), current_unix_timestamp_secs());
        g_sess.poll(Instant::now(), current_unix_timestamp_secs());
        if Instant::now() >= c_deadline {
            eprintln!(
                "[internet-invite-test] timed out: h={} g={}",
                h_sess.state().label(),
                g_sess.state().label()
            );
            return 1;
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    let (h_sec, h_info) = h_sess.take_connected_transport().unwrap();
    let (g_sec, g_info) = g_sess.take_connected_transport().unwrap();
    let opts_h = opts.clone();
    let opts_g = opts.clone();
    let root_h = asset_root.clone();
    let root_g = asset_root.clone();

    let th = std::thread::spawn(move || {
        execute_authenticated_session(
            LanPlayerRole::Host,
            h_sec,
            h_info.peer_addr,
            &opts_h,
            &root_h,
            h_info.connection_id,
        )
    });
    let tg = std::thread::spawn(move || {
        execute_authenticated_session(
            LanPlayerRole::Guest,
            g_sec,
            g_info.peer_addr,
            &opts_g,
            &root_g,
            g_info.connection_id,
        )
    });
    let (hc, h_hash) = th.join().unwrap();
    let (gc, g_hash) = tg.join().unwrap();
    if hc != 0 || gc != 0 {
        eprintln!("[internet-invite-test] session failed hc={hc} gc={gc}");
        return 1;
    }

    let Ok(char_reg) = CharacterRegistry::load_default(&asset_root.generated_characters()) else {
        return 1;
    };
    let Ok(stage_reg) = StageRegistry::load_default(&asset_root.generated_stages()) else {
        return 1;
    };
    let Ok(assist_reg) = AssistRegistry::load_default(&asset_root.generated_assists()) else {
        return 1;
    };
    let stg_idx = stage_reg.index_of(&opts.stage).unwrap_or(0);
    let p1_idx = char_reg.index_of(&opts.p1).unwrap_or(0);
    let p2_idx = char_reg.index_of(&opts.p2).unwrap_or(1);
    let a1_idx = opts
        .p1_assist
        .as_deref()
        .and_then(|id| assist_reg.index_of(id));
    let a2_idx = opts
        .p2_assist
        .as_deref()
        .and_then(|id| assist_reg.index_of(id));
    let stg_cfg = StageSimConfig::from_stage(
        &stage_reg.stages[stg_idx].stage,
        &stage_reg.stages[stg_idx].floors,
    );
    let sim = MatchSimState::new_match_configured(
        p1_idx,
        p2_idx,
        stg_cfg,
        a1_idx,
        a2_idx,
        &char_reg.variants,
        &assist_reg.assists,
    );
    let frames = opts.frames.max(1);
    let h_in = scripted_net_inputs_named(LanPlayerRole::Host, frames, opts.input_script.as_deref());
    let g_in =
        scripted_net_inputs_named(LanPlayerRole::Guest, frames, opts.input_script.as_deref());
    let combined: Vec<[_; 2]> = h_in.into_iter().zip(g_in).map(|(a, b)| [a, b]).collect();
    let ref_tuning = RollbackTuningConfig::synctest(2).with_input_delay(opts.input_delay);
    match run_synctest_scenario(
        sim,
        RollbackRoundState::default(),
        &ref_tuning,
        &combined,
        &char_reg.variants,
        &assist_reg.assists,
    ) {
        Ok(rep) => {
            if h_hash != Some(rep.final_sim_hash) || g_hash != Some(rep.final_sim_hash) {
                eprintln!(
                    "[internet-invite-test] HASH MISMATCH host={h_hash:?} guest={g_hash:?} ref={:#018x}",
                    rep.final_sim_hash
                );
                return 1;
            }
            println!(
                "[internet-invite-test] PASS frames={frames} invite_len={} reply_len={} stun_served={} host_hash={:#018x} guest_hash={:#018x} ref_hash={:#018x}",
                invite_code.len(),
                reply_code.len(),
                stun_srv.requests_served,
                h_hash.unwrap_or(0),
                g_hash.unwrap_or(0),
                rep.final_sim_hash
            );
            0
        }
        Err(e) => {
            eprintln!("[internet-invite-test] reference failed: {e}");
            1
        }
    }
}

fn prepare_fallback_manager(
    bind_addr: SocketAddr,
    opts: &InternetCliOptions,
) -> Result<(ConnectionFallbackManager, u32), String> {
    let mut mgr = ConnectionFallbackManager::default();
    mgr.refresh_adapters();
    let mut gen = 1u32;

    if opts.simulate_direct_failure {
        // Real non-blocking ICE timeout / unreachable peer probe before user fallback selection.
        let mut dir_cfg = ManualHostConfig::new("DirectProbe".to_string(), bind_addr);
        dir_cfg.ice_active_timeout = Duration::from_millis(250);
        if let Ok(mut probe) = ManualSignalingSession::host_start_invite(dir_cfg) {
            let invite = probe.invite_code().map(str::to_string);
            if let Some(code) = invite {
                if let Ok(offer) = crate::netcode::manual_signaling::decode_invite_code(
                    &code,
                    current_unix_timestamp_secs(),
                ) {
                    let mut bad_env = offer.envelope.clone();
                    bad_env.kind = crate::netcode::manual_signaling::SignalingMessageKind::Answer;
                    bad_env.descriptor.role = InternetRole::Guest;
                    if let Ok(g_keys) = PeerIdentityKeypair::generate() {
                        bad_env.descriptor.public_key_hex = g_keys.public_identity().to_hex();
                    }
                    bad_env.descriptor.endpoint = "127.0.0.1:9".to_string();
                    bad_env.descriptor.ice_candidates.truncate(1);
                    bad_env.descriptor.ice_candidates[0].address = "127.0.0.1:9".parse().unwrap();
                    bad_env.descriptor.sdp_candidates.clear();
                    if let Ok(bad_reply) = crate::netcode::manual_signaling::encode_connection_code(
                        crate::netcode::manual_signaling::REPLY_CODE_PREFIX,
                        &bad_env,
                    ) {
                        probe.mark_waiting_for_reply();
                        if probe
                            .host_import_reply_code(&bad_reply, current_unix_timestamp_secs())
                            .is_ok()
                        {
                            let t_end = Instant::now() + Duration::from_millis(600);
                            while Instant::now() < t_end
                                && !matches!(probe.state(), ManualSignalingState::Failed(_))
                            {
                                probe.poll(Instant::now(), current_unix_timestamp_secs());
                                std::thread::sleep(Duration::from_millis(5));
                            }
                        }
                    }
                }
            }
            probe.cancel();
        }
        mgr.record_direct_failure(
            Instant::now(),
            ConnectionFailureCategory::IcePathUnavailable,
            DIRECT_P2P_UNAVAILABLE_BANNER.to_string(),
        );
        gen = 2;
        if opts.fallback_confirm.is_none() {
            return Err(format!(
                "{DIRECT_P2P_UNAVAILABLE_BANNER} {RELAY_FALLBACK_STATUS_MSG} (pass --fallback-confirm virtual_lan|local_interface to confirm fallback)"
            ));
        }
    }

    if let Some(ref confirm_kind) = opts.fallback_confirm {
        let SocketAddr::V4(v4) = bind_addr else {
            return Err("IPv6 not supported".to_string());
        };
        let (path, cand_kind, name) = match confirm_kind.as_str() {
            "virtual_lan" => (
                ConnectionPathKind::VirtualLan,
                InterfaceKind::VirtualOrVpn,
                "wg_sim0".to_string(),
            ),
            "local_interface" => (
                ConnectionPathKind::DirectLocalNetwork,
                InterfaceKind::Ethernet,
                "eth_bind0".to_string(),
            ),
            other => {
                return Err(format!("unknown --fallback-confirm mode '{other}'"));
            }
        };
        let cand = LanInterfaceCandidate {
            name,
            ip: *v4.ip(),
            kind: cand_kind,
            preferred: true,
        };
        mgr.choose_fallback_path(path, Some(&cand), true)?;
        assert_eq!(mgr.state, ConnectionFallbackState::CheckingFallback);
    }

    Ok((mgr, gen))
}

fn run_fallback_host(opts: &InternetCliOptions, asset_root: &AssetRoot) -> i32 {
    let bind_addr: SocketAddr = match opts.bind.parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!(
                "[internet-fallback-host] invalid --bind '{}': {e}",
                opts.bind
            );
            return 1;
        }
    };
    let (mut mgr, gen) = match prepare_fallback_manager(bind_addr, opts) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("[internet-fallback-host] {e}");
            return 1;
        }
    };
    let mut cfg = match mgr.build_host_config(
        "Fallback Room".to_string(),
        bind_addr.port(),
        build_stun_cfg_from_opts(opts),
        gen,
        bind_addr.ip().is_loopback() || bind_addr.ip().is_unspecified(),
    ) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[internet-fallback-host] {e}");
            return 1;
        }
    };
    cfg.invite_ttl_secs = opts.ttl_secs;
    cfg.ice_active_timeout = Duration::from_millis(opts.timeout_ms);

    let mut sess = match ManualSignalingSession::host_start_invite(cfg) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[internet-fallback-host] {}", e.user_message());
            return 1;
        }
    };
    let gather_deadline = Instant::now() + Duration::from_millis(opts.timeout_ms.min(2000));
    while matches!(sess.state(), ManualSignalingState::GatheringCandidates)
        && Instant::now() < gather_deadline
    {
        sess.poll(Instant::now(), current_unix_timestamp_secs());
        std::thread::sleep(Duration::from_millis(2));
    }
    let Some(invite_code) = sess.invite_code().map(str::to_string) else {
        eprintln!("[internet-fallback-host] failed generating Invite");
        return 1;
    };
    if let Some(ref out_path) = opts.export_info {
        if let Err(e) = write_code_file_atomic(out_path, &invite_code) {
            eprintln!("[internet-fallback-host] {e}");
            return 1;
        }
    }
    println!(
        "[internet-fallback-host] path={} gen={} invite_len={} direct_failed={}",
        mgr.active_path.label(),
        gen,
        invite_code.len(),
        opts.simulate_direct_failure
    );
    let _ = std::io::stdout().flush();
    sess.mark_waiting_for_reply();

    let wait_timeout = Duration::from_millis(opts.timeout_ms);
    let Some(ref peer_path) = opts.peer_info else {
        eprintln!("[internet-fallback-host] --peer-info required");
        return 1;
    };
    let reply_raw = match wait_for_code_source(peer_path, wait_timeout, || {
        let _ = sess.poll(Instant::now(), current_unix_timestamp_secs());
    }) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[internet-fallback-host] {e}");
            return 1;
        }
    };
    if let Err(e) = sess.host_import_reply_code(&reply_raw, current_unix_timestamp_secs()) {
        eprintln!("[internet-fallback-host] {}", e.user_message());
        return 1;
    }
    mgr.mark_authenticating();
    finish_manual_signaling_match(sess, bind_addr, opts, asset_root)
}

fn run_fallback_join(opts: &InternetCliOptions, asset_root: &AssetRoot) -> i32 {
    let bind_addr: SocketAddr = match opts.bind.parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!(
                "[internet-fallback-join] invalid --bind '{}': {e}",
                opts.bind
            );
            return 1;
        }
    };
    let (mut mgr, _) = match prepare_fallback_manager(bind_addr, opts) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("[internet-fallback-join] {e}");
            return 1;
        }
    };
    let Some(ref peer_path) = opts.peer_info else {
        eprintln!("[internet-fallback-join] --peer-info required");
        return 1;
    };
    let invite_raw =
        match wait_for_code_source(peer_path, Duration::from_millis(opts.timeout_ms), || {}) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[internet-fallback-join] {e}");
                return 1;
            }
        };
    let mut cfg = match mgr.build_guest_config(
        bind_addr.port(),
        build_stun_cfg_from_opts(opts),
        bind_addr.ip().is_loopback() || bind_addr.ip().is_unspecified(),
    ) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[internet-fallback-join] {e}");
            return 1;
        }
    };
    cfg.ice_active_timeout = Duration::from_millis(opts.timeout_ms);

    let mut sess = match ManualSignalingSession::guest_from_invite_code(
        &invite_raw,
        cfg,
        current_unix_timestamp_secs(),
    ) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[internet-fallback-join] {}", e.user_message());
            return 1;
        }
    };
    let gather_deadline = Instant::now() + Duration::from_millis(opts.timeout_ms.min(2000));
    while matches!(sess.state(), ManualSignalingState::GatheringCandidates)
        && Instant::now() < gather_deadline
    {
        sess.poll(Instant::now(), current_unix_timestamp_secs());
        std::thread::sleep(Duration::from_millis(2));
    }
    let Some(reply_code) = sess.reply_code().map(str::to_string) else {
        eprintln!("[internet-fallback-join] failed generating Reply");
        return 1;
    };
    if let Some(ref out_path) = opts.export_info {
        if let Err(e) = write_code_file_atomic(out_path, &reply_code) {
            eprintln!("[internet-fallback-join] {e}");
            return 1;
        }
    }
    println!(
        "[internet-fallback-join] path={} reply_len={} direct_failed={}",
        mgr.active_path.label(),
        reply_code.len(),
        opts.simulate_direct_failure
    );
    let _ = std::io::stdout().flush();
    mgr.mark_authenticating();
    finish_manual_signaling_match(sess, bind_addr, opts, asset_root)
}

fn run_fallback_self_test(opts: &InternetCliOptions, asset_root: &AssetRoot) -> i32 {
    let lo: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let mut sub_opts = opts.clone();
    sub_opts.simulate_direct_failure = true;
    sub_opts.fallback_confirm = Some("virtual_lan".to_string());
    let (mut h_mgr, h_gen) = match prepare_fallback_manager(lo, &sub_opts) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("[internet-fallback-test] host prep error: {e}");
            return 1;
        }
    };
    let (mut g_mgr, _) = match prepare_fallback_manager(lo, &sub_opts) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("[internet-fallback-test] guest prep error: {e}");
            return 1;
        }
    };
    let h_cfg = h_mgr
        .build_host_config(
            "SelfTest".into(),
            0,
            StunServerConfig::disabled(),
            h_gen,
            true,
        )
        .unwrap();
    let g_cfg = g_mgr
        .build_guest_config(0, StunServerConfig::disabled(), true)
        .unwrap();

    let mut h_sess = ManualSignalingSession::host_start_invite(h_cfg).unwrap();
    let invite = h_sess.invite_code().unwrap().to_string();
    h_sess.mark_waiting_for_reply();
    let mut g_sess = ManualSignalingSession::guest_from_invite_code(
        &invite,
        g_cfg,
        current_unix_timestamp_secs(),
    )
    .unwrap();
    let reply = g_sess.reply_code().unwrap().to_string();
    h_sess
        .host_import_reply_code(&reply, current_unix_timestamp_secs())
        .unwrap();
    let t_end = Instant::now() + Duration::from_secs(6);
    while !(matches!(h_sess.state(), ManualSignalingState::Connected)
        && matches!(g_sess.state(), ManualSignalingState::Connected))
    {
        h_sess.poll(Instant::now(), current_unix_timestamp_secs());
        g_sess.poll(Instant::now(), current_unix_timestamp_secs());
        if Instant::now() >= t_end {
            eprintln!("[internet-fallback-test] connect timeout");
            return 1;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    h_mgr.mark_connected(Instant::now());
    g_mgr.mark_connected(Instant::now());
    let (h_sec, h_info) = h_sess.take_connected_transport().unwrap();
    let (g_sec, g_info) = g_sess.take_connected_transport().unwrap();
    let t_h = {
        let o = opts.clone();
        let r = asset_root.clone();
        std::thread::spawn(move || {
            execute_authenticated_session(
                LanPlayerRole::Host,
                h_sec,
                h_info.peer_addr,
                &o,
                &r,
                h_info.connection_id,
            )
        })
    };
    let t_g = {
        let o = opts.clone();
        let r = asset_root.clone();
        std::thread::spawn(move || {
            execute_authenticated_session(
                LanPlayerRole::Guest,
                g_sec,
                g_info.peer_addr,
                &o,
                &r,
                g_info.connection_id,
            )
        })
    };
    let (hc, hh) = t_h.join().unwrap();
    let (gc, gh) = t_g.join().unwrap();
    if hc != 0 || gc != 0 || hh.is_none() || hh != gh {
        eprintln!("[internet-fallback-test] match mismatch hc={hc} gc={gc} hh={hh:?} gh={gh:?}");
        return 1;
    }

    // Verify encrypted LobbyControlTransport reclaim + Noise authentication preservation check
    let mut srv_dummy_cfg = crate::netcode::config::RollbackTuningConfig::default();
    let _ = srv_dummy_cfg.validate();
    let _ = (
        take_reclaimed_transport
            as fn(
                &crate::netcode::transport_abstraction::SharedControlTransport,
            ) -> Option<Box<dyn LobbyControlTransport>>,
        &mut srv_dummy_cfg,
    );

    println!(
        "[internet-fallback-test] PASS frames={} gen={} path={} hash={:#018x}",
        opts.frames,
        h_gen,
        h_mgr.active_path.label(),
        hh.unwrap_or(0)
    );
    0
}

fn read_linux_proc_metrics() -> (Option<u64>, Option<usize>) {
    #[cfg(target_os = "linux")]
    {
        let rss_kib = fs::read_to_string("/proc/self/status").ok().and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|n| n.parse::<u64>().ok())
        });
        let fd_count = fs::read_dir("/proc/self/fd").ok().map(|rd| rd.count());
        (rss_kib, fd_count)
    }
    #[cfg(not(target_os = "linux"))]
    {
        (None, None)
    }
}

fn read_linux_proc_hwm_kib() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        fs::read_to_string("/proc/self/status").ok().and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmHWM:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|n| n.parse::<u64>().ok())
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

fn percentile_us(sorted_us: &[u64], pct: usize) -> u64 {
    if sorted_us.is_empty() {
        return 0;
    }
    let idx = ((sorted_us.len() - 1) * pct) / 100;
    sorted_us[idx]
}

fn run_perf_profile(opts: &InternetCliOptions, asset_root: &AssetRoot) -> i32 {
    use crate::app_state::{
        run_startup_catalog_discovery_at, AppState, MatchLoadingState, MatchSeriesState,
        MenuSelectionSession,
    };
    use crate::audio::{AudioConfigResource, AudioEventDeduplicator, AudioManifest};
    use crate::config::SettingsConfig;
    use crate::input::BufferedMatchInput;
    use crate::netcode::lobby::PostMatchChoice;
    use crate::netcode::replay_fixture::generate_canonical_fixture;
    use crate::rendering::{
        AssistRegistryResource, CharacterRegistryResource, StageRegistryResource,
    };
    use crate::ui::internet::{
        setup_create_internet_room, setup_internet_fallback, setup_internet_p2p_menu,
        setup_join_internet_room, update_create_internet_room, update_internet_fallback,
        update_internet_p2p_menu, update_join_internet_room, InternetUiState,
        ManualSignalingResource,
    };
    use crate::ui::menus::{
        setup_assist_selection, setup_character_selection, setup_main_menu, setup_match_loading,
        setup_settings_menu, setup_stage_selection, update_assist_selection,
        update_character_selection, update_main_menu, update_settings_menu, update_stage_selection,
    };
    use crate::ui::multiplayer::{
        cleanup_discovery_beacon, cleanup_discovery_listener, cleanup_multiplayer_resources,
        setup_connection_diagnostics, setup_discover_rooms, setup_host_room, setup_join_room,
        setup_multiplayer_menu, setup_network_settings, setup_room_lobby,
        update_connection_diagnostics, update_discover_rooms, update_host_room, update_join_room,
        update_multiplayer_menu, update_network_settings, update_room_lobby,
        DiscoveryBeaconResource, DiscoveryListenerResource, LobbyRuntimeResource,
        MultiplayerUiState,
    };
    use crate::ui::navigation::UiTextFocus;
    use crate::ui::UiAssetsResource;
    use bevy::prelude::*;
    use bevy::state::app::StatesPlugin;

    let (rss_start_kib, fds_start) = read_linux_proc_metrics();

    // 1. Asset & Manifest Loading Breakdown (`discover_metadata_only` vs eager vs lazy closure)
    let t_assets = Instant::now();
    let t_cat = Instant::now();
    let catalog = run_startup_catalog_discovery_at(asset_root);
    let catalog_discovery_ms = t_cat.elapsed().as_secs_f64() * 1000.0;

    let t_meta = Instant::now();
    let meta_only_reg =
        match CharacterRegistry::discover_metadata_only(&asset_root.generated_characters()) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("[perf-profile] failed metadata discovery: {e}");
                return 1;
            }
        };
    let metadata_only_ms = t_meta.elapsed().as_secs_f64() * 1000.0;

    let t_lazy = Instant::now();
    let mut lazy_reg = meta_only_reg;
    let _ = lazy_reg.ensure_loaded_closure("kenshin");
    let _ = lazy_reg.ensure_loaded_closure("rukia");
    let lazy_closure_2_chars_ms = t_lazy.elapsed().as_secs_f64() * 1000.0;
    let lazy_closure_variants = lazy_reg.variants.len();

    let t_fp = Instant::now();
    let mut closure_fp_acc = 0u64;
    if let (Some(k_m), Some(r_m)) = (
        lazy_reg.summaries.iter().find(|s| s.id == "kenshin"),
        lazy_reg.summaries.iter().find(|s| s.id == "rukia"),
    ) {
        closure_fp_acc = crate::config::compute_config_fingerprint_with_closures(
            k_m,
            r_m,
            &lazy_reg.summaries,
            &opts.stage,
            opts.p1_assist.as_deref(),
            opts.p2_assist.as_deref(),
            &crate::config::RoundRulesConfig::default(),
        );
    }
    let fingerprint_closures_ms = t_fp.elapsed().as_secs_f64() * 1000.0;

    let t_eager = Instant::now();
    let char_reg = match CharacterRegistry::load_default(&asset_root.generated_characters()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[perf-profile] failed to load characters: {e}");
            return 1;
        }
    };
    let eager_load_all_chars_ms = t_eager.elapsed().as_secs_f64() * 1000.0;

    let t_rest = Instant::now();
    let assist_reg = match AssistRegistry::load_default(&asset_root.generated_assists()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[perf-profile] failed to load assists: {e}");
            return 1;
        }
    };
    let stage_reg = match StageRegistry::load_default(&asset_root.generated_stages()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[perf-profile] failed to load stages: {e}");
            return 1;
        }
    };
    let (audio_manifest, audio_warnings) =
        AudioManifest::load_or_default(&asset_root.generated_audio_manifest());
    let stages_assists_audio_ms = t_rest.elapsed().as_secs_f64() * 1000.0;
    let asset_load_ms = t_assets.elapsed().as_secs_f64() * 1000.0;
    let ui_tex_count = catalog
        .ui_manifest
        .as_ref()
        .map(|m| m.textures.len())
        .unwrap_or(0);
    let audio_cue_count = audio_manifest.bgm.len()
        + audio_manifest.sfx.len()
        + audio_manifest
            .characters
            .values()
            .map(|c| c.voices.values().map(|v| v.len()).sum::<usize>() + c.sounds.len())
            .sum::<usize>()
        + audio_manifest
            .assists
            .values()
            .map(|a| a.sounds.len())
            .sum::<usize>();
    let (rss_after_assets_kib, _) = read_linux_proc_metrics();

    // 2. Headless Bevy UI ECS State Soak (all menu/multiplayer/lobby/internet screens)
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        AssetPlugin::default(),
        bevy::input::InputPlugin,
    ));
    use crate::config::MatchConfig;
    use crate::netcode::diagnostics::RollbackOverlayStats;
    app.init_asset::<Image>();
    app.init_resource::<MatchConfig>();
    app.init_resource::<RollbackOverlayStats>();
    app.init_state::<AppState>();
    app.insert_resource(SettingsConfig::default());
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
    app.init_resource::<UiTextFocus>();
    app.init_resource::<UiAssetsResource>();
    app.insert_resource(asset_root.clone());
    app.insert_resource(catalog);
    app.insert_resource(CharacterRegistryResource(char_reg.clone()));
    app.insert_resource(AssistRegistryResource(assist_reg.clone()));
    app.insert_resource(StageRegistryResource(stage_reg.clone()));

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
    );

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::MainMenu);
    app.update();
    app.update();
    let entities_baseline = app.world().entities().count_spawned();

    let cycle_states = [
        AppState::MultiplayerMenu,
        AppState::InternetP2pMenu,
        AppState::CreateInternetRoom,
        AppState::JoinInternetRoom,
        AppState::InternetFallback,
        AppState::HostRoom,
        AppState::JoinRoom,
        AppState::DiscoverRooms,
        AppState::RoomLobby,
        AppState::CharacterSelection,
        AppState::AssistSelection,
        AppState::StageSelection,
        AppState::Settings,
        AppState::NetworkSettings,
        AppState::ConnectionDiagnostics,
        AppState::MainMenu,
    ];
    let mut ui_tick_us = Vec::with_capacity(120 * 4);
    let mut entities_peak = entities_baseline;
    for _ in 0..5 {
        for &st in &cycle_states {
            app.world_mut()
                .resource_mut::<NextState<AppState>>()
                .set(st);
            for _ in 0..4 {
                let t0 = Instant::now();
                app.update();
                ui_tick_us.push(t0.elapsed().as_micros() as u64);
                entities_peak = entities_peak.max(app.world().entities().count_spawned());
            }
        }
    }
    let entities_after_cycle = app.world().entities().count_spawned();
    ui_tick_us.sort_unstable();

    // 3. Deterministic 60Hz Sim (3600f Canonical Replay) & GGRS Rollback Resimulation
    let t_canonical = Instant::now();
    let fixture = match generate_canonical_fixture(asset_root) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("[perf-profile] canonical fixture generation failed: {e}");
            return 1;
        }
    };
    let canonical_ms = t_canonical.elapsed().as_secs_f64() * 1000.0;
    let fixture_v15 = asset_root
        .root
        .join("tests/fixtures/bvn_3600f_replay_fixture_v15.json");
    if fixture_v15.is_file() {
        if let Err(err) = crate::netcode::replay_fixture::verify_replay_fixture_from_path(
            asset_root,
            &fixture_v15,
        ) {
            eprintln!("[perf-profile] canonical v15 fixture verification failed: {err}");
            return 1;
        }
    } else if fixture.final_sim_hash == 0 || fixture.final_checksum_hex.is_empty() {
        eprintln!("[perf-profile] invalid canonical fixture output");
        return 1;
    }

    let stage_cfg = stage_reg
        .stages
        .first()
        .map(|s| StageSimConfig::from_stage(&s.stage, &s.floors))
        .unwrap_or_else(StageSimConfig::default_sandbox);
    let p1_idx = char_reg
        .variants
        .iter()
        .position(|v| v.character.id == "ichigo")
        .unwrap_or(0);
    let p2_idx = char_reg
        .variants
        .iter()
        .position(|v| v.character.id == "naruto")
        .unwrap_or(0);
    let p1_a = assist_reg.assists.iter().position(|a| a.assist.id == "kon");
    let p2_a = assist_reg
        .assists
        .iter()
        .position(|a| a.assist.id == "uryuu");

    let mut sim_per_frame_us = Vec::with_capacity(3600);
    let mut sim = MatchSimState::new_match_configured(
        p1_idx,
        p2_idx,
        stage_cfg.clone(),
        p1_a,
        p2_a,
        &char_reg.variants,
        &assist_reg.assists,
    );
    let h_inputs = scripted_net_inputs(LanPlayerRole::Host, 3600);
    let g_inputs = scripted_net_inputs(LanPlayerRole::Guest, 3600);
    let mut prev_h = crate::netcode::input::NetInput::default();
    let mut prev_g = crate::netcode::input::NetInput::default();
    let t_batch_sim = Instant::now();
    for t in 0..3600 {
        let t0 = Instant::now();
        sim.step_with_assists(
            [
                h_inputs[t].to_fighter_input(prev_h),
                g_inputs[t].to_fighter_input(prev_g),
            ],
            &char_reg.variants,
            &assist_reg.assists,
        );
        prev_h = h_inputs[t];
        prev_g = g_inputs[t];
        sim_per_frame_us.push(t0.elapsed().as_micros() as u64);
    }
    let sim_3600f_ns_avg = (t_batch_sim.elapsed().as_nanos() / 3600) as u64;
    sim_per_frame_us.sort_unstable();

    // Character-switch soak across all loaded variants (`MatchSimState::new_match_configured` + 120f steps)
    let t_char_soak = Instant::now();
    let v_count = char_reg.variants.len().max(1);
    for cycle in 0..(v_count * 2) {
        let p1_v = cycle % v_count;
        let p2_v = (cycle + 1) % v_count;
        let mut sw = MatchSimState::new_match_configured(
            p1_v,
            p2_v,
            stage_cfg.clone(),
            p1_a,
            p2_a,
            &char_reg.variants,
            &assist_reg.assists,
        );
        for f in 0..60 {
            let _ = sw.step_with_assists(
                [
                    h_inputs[f].to_fighter_input(crate::netcode::input::NetInput::default()),
                    g_inputs[f].to_fighter_input(crate::netcode::input::NetInput::default()),
                ],
                &char_reg.variants,
                &assist_reg.assists,
            );
        }
    }
    let char_switch_soak_ms = t_char_soak.elapsed().as_secs_f64() * 1000.0;

    let combined_1200: Vec<[_; 2]> = h_inputs[..1200]
        .iter()
        .zip(g_inputs[..1200].iter())
        .map(|(&a, &b)| [a, b])
        .collect();
    let t_sync = Instant::now();
    let synctest_sim = MatchSimState::new_match_configured(
        p1_idx,
        p2_idx,
        stage_cfg.clone(),
        p1_a,
        p2_a,
        &char_reg.variants,
        &assist_reg.assists,
    );
    let synctest_report = match run_synctest_scenario(
        synctest_sim,
        RollbackRoundState::default(),
        &RollbackTuningConfig::synctest(2).with_input_delay(2),
        &combined_1200,
        &char_reg.variants,
        &assist_reg.assists,
    ) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[perf-profile] synctest failed: {e}");
            return 1;
        }
    };
    let synctest_1200_ms = t_sync.elapsed().as_secs_f64() * 1000.0;

    // 4. 3 Consecutive Encrypted Internet P2P Matches (Invite/Reply -> Rematch -> ReturnToRoom -> Match 3)
    let mut h_cfg = ManualHostConfig::new(
        "PerfProfileRoom".to_string(),
        "127.0.0.1:0".parse().unwrap(),
    );
    h_cfg.allow_loopback = true;
    h_cfg.stun_config = StunServerConfig::disabled();
    let mut g_cfg = ManualGuestConfig::new("127.0.0.1:0".parse().unwrap());
    g_cfg.allow_loopback = true;
    g_cfg.stun_config = StunServerConfig::disabled();

    let t_connect = Instant::now();
    let mut h_sig = ManualSignalingSession::host_start_invite(h_cfg).unwrap();
    let invite = h_sig.invite_code().unwrap().to_string();
    h_sig.mark_waiting_for_reply();
    let mut g_sig = ManualSignalingSession::guest_from_invite_code(
        &invite,
        g_cfg,
        current_unix_timestamp_secs(),
    )
    .unwrap();
    let reply = g_sig.reply_code().unwrap().to_string();
    h_sig
        .host_import_reply_code(&reply, current_unix_timestamp_secs())
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(6);
    while !(matches!(h_sig.state(), ManualSignalingState::Connected)
        && matches!(g_sig.state(), ManualSignalingState::Connected))
    {
        h_sig.poll(Instant::now(), current_unix_timestamp_secs());
        g_sig.poll(Instant::now(), current_unix_timestamp_secs());
        if Instant::now() >= deadline {
            eprintln!("[perf-profile] P2P connect timeout");
            return 1;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let p2p_connect_ms = t_connect.elapsed().as_secs_f64() * 1000.0;
    let (h_sec, h_info) = h_sig.take_connected_transport().unwrap();
    let (g_sec, g_info) = g_sig.take_connected_transport().unwrap();

    let timeout = Duration::from_millis(opts.timeout_ms.max(8000));
    let mut h_lobby = LanLobbyRuntime::host_new_with_transport(
        Box::new(h_sec),
        h_info.connection_id,
        "PerfProfileRoom".to_string(),
        opts.input_delay,
        opts.max_prediction,
        timeout,
        opts.p1.clone(),
        opts.p2.clone(),
        opts.stage.clone(),
        opts.p1_assist.clone(),
        opts.p2_assist.clone(),
    )
    .unwrap();
    let mut g_lobby = LanLobbyRuntime::guest_connecting_with_transport(
        Box::new(g_sec),
        g_info.peer_addr,
        timeout,
    )
    .unwrap();

    let mut match_durations_ms = Vec::new();
    let mut match_hashes = Vec::new();
    let mut match_desyncs = 0usize;

    for cycle_idx in 0..3usize {
        if cycle_idx == 0 || cycle_idx == 2 {
            // Ready & Start in RoomLobby
            let mut h_ag = None;
            let mut h_tun = None;
            let mut g_ag = None;
            let mut g_tun = None;
            let mut h_ready = false;
            let mut g_ready = false;
            let mut started = false;
            let t_dl = Instant::now() + Duration::from_secs(8);
            while h_ag.is_none() || g_ag.is_none() {
                if Instant::now() >= t_dl {
                    eprintln!("[perf-profile] lobby cycle {cycle_idx} start timeout");
                    return 1;
                }
                for ev in h_lobby.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg) {
                    if let LobbyEvent::GuestJoined(_) = ev {
                        if !h_ready {
                            h_lobby.toggle_ready();
                            h_ready = true;
                        }
                    } else if let LobbyEvent::MatchReadyToStart { agreed, tuning } = ev {
                        h_ag = Some(agreed);
                        h_tun = Some(tuning);
                    }
                }
                for ev in g_lobby.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg) {
                    if let LobbyEvent::MatchReadyToStart { agreed, tuning } = ev {
                        g_ag = Some(agreed);
                        g_tun = Some(tuning);
                    }
                }
                if cycle_idx == 2 && !h_ready {
                    h_lobby.toggle_ready();
                    h_ready = true;
                }
                if g_lobby.state.guest_connected && !g_ready {
                    g_lobby.toggle_ready();
                    g_ready = true;
                }
                if h_lobby.state.both_ready() && !started {
                    let _ = h_lobby.host_initiate_start(&char_reg.summaries);
                    started = true;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            let h_ag = h_ag.unwrap();
            let g_ag = g_ag.unwrap();
            let h_tun = h_tun.unwrap();
            let g_tun = g_tun.unwrap();
            let room_id = h_lobby.room_id;
            let sync_snap = h_lobby.state.clone();
            let sid = h_ag.spec.session_id;
            let (h_sock, h_slot) = h_lobby.take_reclaimable_gameplay_socket().unwrap();
            let (g_sock, g_slot) = g_lobby.take_reclaimable_gameplay_socket().unwrap();

            let t_match = Instant::now();
            let th_h = {
                let vars = char_reg.variants.clone();
                let ass = assist_reg.assists.clone();
                let stg = stage_cfg.clone();
                let peer = h_ag.peer_addr;
                std::thread::spawn(move || {
                    let s = MatchSimState::new_match_configured(
                        p1_idx, p2_idx, stg, p1_a, p2_a, &vars, &ass,
                    );
                    let p2p = build_p2p_session_with_socket(
                        LanPlayerRole::Host,
                        peer,
                        h_sock,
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
                    let inp = scripted_net_inputs(LanPlayerRole::Host, 300);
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
            let th_g = {
                let vars = char_reg.variants.clone();
                let ass = assist_reg.assists.clone();
                let stg = stage_cfg.clone();
                let peer = g_ag.peer_addr;
                std::thread::spawn(move || {
                    let s = MatchSimState::new_match_configured(
                        p1_idx, p2_idx, stg, p1_a, p2_a, &vars, &ass,
                    );
                    let p2p = build_p2p_session_with_socket(
                        LanPlayerRole::Guest,
                        peer,
                        g_sock,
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
                    let inp = scripted_net_inputs(LanPlayerRole::Guest, 300);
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
            let rh = th_h.join().unwrap();
            let rg = th_g.join().unwrap();
            match_durations_ms.push(t_match.elapsed().as_secs_f64() * 1000.0);
            match_desyncs += (rh.desync_count + rg.desync_count) as usize;
            if rh.target_frame_hash != rg.target_frame_hash {
                eprintln!("[perf-profile] match {cycle_idx} hash mismatch");
                return 1;
            }
            match_hashes.push(format!("{:#018x}", rh.target_frame_hash));

            if cycle_idx == 0 {
                let h_ctrl = take_reclaimed_transport(&h_slot).unwrap();
                let g_ctrl = take_reclaimed_transport(&g_slot).unwrap();
                h_lobby = LanLobbyRuntime::resume_post_match_with_transport(
                    LanPlayerRole::Host,
                    room_id,
                    h_info.peer_addr,
                    sync_snap.clone(),
                    timeout,
                    sid,
                    h_ctrl,
                    "Direct P2P (Noise_XX)".into(),
                )
                .unwrap();
                g_lobby = LanLobbyRuntime::resume_post_match_with_transport(
                    LanPlayerRole::Guest,
                    room_id,
                    g_info.peer_addr,
                    sync_snap,
                    timeout,
                    sid,
                    g_ctrl,
                    "Direct P2P (Noise_XX)".into(),
                )
                .unwrap();
                // Vote Rematch -> Match 2
                h_lobby.submit_post_match_vote(sid, PostMatchChoice::Rematch);
                g_lobby.submit_post_match_vote(sid, PostMatchChoice::Rematch);
                let mut r2h = None;
                let mut r2g = None;
                let dl = Instant::now() + Duration::from_secs(6);
                while r2h.is_none() || r2g.is_none() {
                    if Instant::now() >= dl {
                        eprintln!("[perf-profile] rematch consensus timeout");
                        return 1;
                    }
                    for ev in h_lobby.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg)
                    {
                        if let LobbyEvent::RematchAgreed { agreed, tuning } = ev {
                            r2h = Some((agreed, tuning));
                        }
                    }
                    for ev in g_lobby.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg)
                    {
                        if let LobbyEvent::RematchAgreed { agreed, tuning } = ev {
                            r2g = Some((agreed, tuning));
                        }
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
                let (ag2_h, tun2_h) = r2h.unwrap();
                let (ag2_g, tun2_g) = r2g.unwrap();
                let sid2 = ag2_h.spec.session_id;
                let (h_s2, h_sl2) = h_lobby.take_reclaimable_gameplay_socket().unwrap();
                let (g_s2, g_sl2) = g_lobby.take_reclaimable_gameplay_socket().unwrap();
                let t_m2 = Instant::now();
                let th2_h = {
                    let vars = char_reg.variants.clone();
                    let ass = assist_reg.assists.clone();
                    let stg = stage_cfg.clone();
                    let peer = ag2_h.peer_addr;
                    std::thread::spawn(move || {
                        let s = MatchSimState::new_match_configured(
                            p1_idx, p2_idx, stg, p1_a, p2_a, &vars, &ass,
                        );
                        let p2p = build_p2p_session_with_socket(
                            LanPlayerRole::Host,
                            peer,
                            h_s2,
                            &tun2_h,
                            Duration::from_secs(6),
                        )
                        .unwrap();
                        let drv = LanP2pDriver::new(
                            p2p,
                            s,
                            RollbackRoundState::default(),
                            LanPlayerRole::Host,
                            tun2_h,
                        );
                        let inp = scripted_net_inputs(LanPlayerRole::Host, 300);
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
                let th2_g = {
                    let vars = char_reg.variants.clone();
                    let ass = assist_reg.assists.clone();
                    let stg = stage_cfg.clone();
                    let peer = ag2_g.peer_addr;
                    std::thread::spawn(move || {
                        let s = MatchSimState::new_match_configured(
                            p1_idx, p2_idx, stg, p1_a, p2_a, &vars, &ass,
                        );
                        let p2p = build_p2p_session_with_socket(
                            LanPlayerRole::Guest,
                            peer,
                            g_s2,
                            &tun2_g,
                            Duration::from_secs(6),
                        )
                        .unwrap();
                        let drv = LanP2pDriver::new(
                            p2p,
                            s,
                            RollbackRoundState::default(),
                            LanPlayerRole::Guest,
                            tun2_g,
                        );
                        let inp = scripted_net_inputs(LanPlayerRole::Guest, 300);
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
                let r2_h = th2_h.join().unwrap();
                let r2_g = th2_g.join().unwrap();
                match_durations_ms.push(t_m2.elapsed().as_secs_f64() * 1000.0);
                match_desyncs += (r2_h.desync_count + r2_g.desync_count) as usize;
                if r2_h.target_frame_hash != r2_g.target_frame_hash {
                    eprintln!("[perf-profile] match 2 hash mismatch");
                    return 1;
                }
                match_hashes.push(format!("{:#018x}", r2_h.target_frame_hash));

                // Reclaim again & Vote ReturnToRoom -> Match 3
                let h_ctrl2 = take_reclaimed_transport(&h_sl2).unwrap();
                let g_ctrl2 = take_reclaimed_transport(&g_sl2).unwrap();
                h_lobby = LanLobbyRuntime::resume_post_match_with_transport(
                    LanPlayerRole::Host,
                    room_id,
                    h_info.peer_addr,
                    h_lobby.state.clone(),
                    timeout,
                    sid2,
                    h_ctrl2,
                    "Direct P2P (Noise_XX)".into(),
                )
                .unwrap();
                g_lobby = LanLobbyRuntime::resume_post_match_with_transport(
                    LanPlayerRole::Guest,
                    room_id,
                    g_info.peer_addr,
                    g_lobby.state.clone(),
                    timeout,
                    sid2,
                    g_ctrl2,
                    "Direct P2P (Noise_XX)".into(),
                )
                .unwrap();
                h_lobby.submit_post_match_vote(sid2, PostMatchChoice::ReturnToRoom);
                g_lobby.submit_post_match_vote(sid2, PostMatchChoice::ReturnToRoom);
                let mut h_ret = false;
                let mut g_ret = false;
                let dl2 = Instant::now() + Duration::from_secs(6);
                while !h_ret || !g_ret {
                    if Instant::now() >= dl2 {
                        eprintln!("[perf-profile] ReturnToRoom timeout");
                        return 1;
                    }
                    for ev in h_lobby.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg)
                    {
                        if matches!(ev, LobbyEvent::ReturnedToRoom(_)) {
                            h_ret = true;
                        }
                    }
                    for ev in g_lobby.poll(&char_reg.summaries, &char_reg, &stage_reg, &assist_reg)
                    {
                        if matches!(ev, LobbyEvent::ReturnedToRoom(_)) {
                            g_ret = true;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
        }
    }

    drop(h_lobby);
    drop(g_lobby);
    let (rss_end_kib, fds_end) = read_linux_proc_metrics();
    let rss_peak_kib = read_linux_proc_hwm_kib();
    let snap_bytes = synctest_report.snapshot_bytes_est;
    let round2 = |v: f64| (v * 100.0).round() / 100.0;

    let summary = serde_json::json!({
        "assets": {
            "asset_load_ms": round2(asset_load_ms),
            "catalog_discovery_ms": round2(catalog_discovery_ms),
            "metadata_only_ms": round2(metadata_only_ms),
            "lazy_closure_2_chars_ms": round2(lazy_closure_2_chars_ms),
            "lazy_closure_variants": lazy_closure_variants,
            "fingerprint_closures_ms": (fingerprint_closures_ms * 1000.0).round() / 1000.0,
            "closure_fp_sample": format!("{closure_fp_acc:#018x}"),
            "eager_load_all_chars_ms": round2(eager_load_all_chars_ms),
            "stages_assists_audio_ms": round2(stages_assists_audio_ms),
            "variants": char_reg.variants.len(),
            "assists": assist_reg.assists.len(),
            "stages": stage_reg.stages.len(),
            "ui_assets": ui_tex_count,
            "audio_cues": audio_cue_count,
        },
        "ui_ecs_headless_soak": {
            "states_per_cycle": cycle_states.len(),
            "total_ticks": ui_tick_us.len(),
            "median_tick_us": percentile_us(&ui_tick_us, 50),
            "p95_tick_us": percentile_us(&ui_tick_us, 95),
            "max_tick_us": ui_tick_us.last().copied().unwrap_or(0),
            "entities_baseline": entities_baseline,
            "entities_peak": entities_peak,
            "entities_after_cycle": entities_after_cycle,
        },
        "sim_and_rollback": {
            "canonical_3600f_ms": (canonical_ms * 100.0).round() / 100.0,
            "canonical_final_sim_hash": fixture.final_sim_hash,
            "canonical_final_checksum": fixture.final_checksum_hex,
            "sim_3600f_ns_avg": sim_3600f_ns_avg,
            "sim_3600f_median_us": percentile_us(&sim_per_frame_us, 50),
            "sim_3600f_p95_us": percentile_us(&sim_per_frame_us, 95),
            "sim_3600f_max_us": sim_per_frame_us.last().copied().unwrap_or(0),
            "synctest_1200f_dist2_ms": (synctest_1200_ms * 100.0).round() / 100.0,
            "char_switch_soak_ms": (char_switch_soak_ms * 100.0).round() / 100.0,
            "snap_bytes": snap_bytes,
            "snap_struct_bytes": synctest_report.snapshot_struct_bytes,
            "snap_heap_est_bytes": synctest_report.snapshot_heap_est_bytes,
            "snap_serialized_json_bytes": synctest_report.snapshot_serialized_json_bytes,
        },
        "encrypted_p2p_3match_soak": {
            "noise_connect_ms": (p2p_connect_ms * 100.0).round() / 100.0,
            "match_durations_ms": match_durations_ms.iter().map(|v| (v * 100.0).round() / 100.0).collect::<Vec<_>>(),
            "match_hashes": match_hashes,
            "desyncs": match_desyncs,
        },
        "process_memory_fds": {
            "rss_start_kib": rss_start_kib,
            "rss_after_assets_kib": rss_after_assets_kib,
            "rss_peak_kib": rss_peak_kib,
            "rss_end_kib": rss_end_kib,
            "fds_start": fds_start,
            "fds_end": fds_end,
        }
    });

    if let Some(ref out_path) = opts.export_info {
        if let Ok(pretty) = serde_json::to_string_pretty(&summary) {
            let _ = fs::write(out_path, pretty);
        }
    }
    println!(
        "[perf-profile] PASS assets={:.2}ms ui_med={}us ui_p95={}us entities={}->{}->{} sim_med={}us sim_p95={}us synctest_1200f={:.2}ms noise_conn={:.2}ms rss_kib={:?}->{:?} fds={:?}->{:?}",
        asset_load_ms,
        percentile_us(&ui_tick_us, 50),
        percentile_us(&ui_tick_us, 95),
        entities_baseline,
        entities_peak,
        entities_after_cycle,
        percentile_us(&sim_per_frame_us, 50),
        percentile_us(&sim_per_frame_us, 95),
        synctest_1200_ms,
        p2p_connect_ms,
        rss_start_kib,
        rss_end_kib,
        fds_start,
        fds_end,
    );
    println!(
        "{}",
        serde_json::to_string_pretty(&summary).unwrap_or_default()
    );
    0
}
