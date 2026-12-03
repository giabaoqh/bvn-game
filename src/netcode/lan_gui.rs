//! Bevy ECS resources and helpers for graphical LAN gameplay (Phase 5B-2).

use crate::app_state::{AppState, MatchLoadingState, MatchSeriesState, MenuSelectionSession};
use crate::audio::{play_ui_sfx, AudioConfigResource, AudioHandlesResource};
use crate::config::{GameModeKind, MatchConfig, SettingsConfig};
use crate::netcode::config::RollbackTuningConfig;
use crate::netcode::connection_fallback::{ConnectionFailureCategory, ConnectionRecoveryTracker};
use crate::netcode::diagnostics::{DesyncDiagnosticReport, RollbackOverlayStats};
use crate::netcode::handshake::{
    GuestHandshakeMachine, HostHandshakeMachine, LanAgreedSession, LanHandshakeSpec,
};
use crate::netcode::input::{
    NetInput, BTN_ASSIST, BTN_ATTACK, BTN_BISHA, BTN_DASH, BTN_DOWN, BTN_JUMP, BTN_LEFT, BTN_RIGHT,
    BTN_SKILL, BTN_UP, BTN_WANKAI,
};
use crate::netcode::lan_session::{
    build_lan_p2p_session, build_p2p_session_with_socket, LanP2pDriver, LanPlayerRole,
};
use crate::netcode::rollback::RollbackRoundState;
use crate::netcode::transport_abstraction::{
    LobbyControlTransport, PeerEndpoint, SharedControlTransport,
};
use crate::netcode::udp_transport::LanUdpSocket;
use crate::rendering::{
    AssistRegistryResource, AssistSpriteMarker, CharacterRegistryResource, FighterSlotMarker,
    MatchRuntimeState, NestedSpriteMarker, ProjectileSpriteMarker, StageLayerMarker,
    StageRegistryResource,
};
use crate::ui::cleanup_battle_hud;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use ggrs::SessionState;
use std::net::SocketAddr;
use std::time::Duration;

/// Startup configuration when launched in graphical LAN mode (`--lan-host --gui` / `--lan-join --gui`).
#[derive(Resource, Clone, Debug)]
pub struct LanGuiModeConfig {
    pub role: LanPlayerRole,
    pub bind_addr: String,
    pub peer_addr: Option<SocketAddr>,
    pub tuning: RollbackTuningConfig,
    pub timeout: Duration,
    pub p1: String,
    pub p2: String,
    pub stage: String,
    pub p1_assist: Option<String>,
    pub p2_assist: Option<String>,
}

/// Active non-blocking handshake state during `AppState::LanConnecting` and `AppState::MatchLoading`.
#[derive(Resource)]
pub struct LanHandshakeRuntime {
    pub role: LanPlayerRole,
    pub socket: Option<LanUdpSocket>,
    pub custom_control: Option<Box<dyn LobbyControlTransport>>,
    pub is_encrypted: bool,
    pub transport_label: String,
    pub host_machine: Option<HostHandshakeMachine>,
    pub guest_machine: Option<GuestHandshakeMachine>,
    pub agreed: Option<LanAgreedSession>,
    pub status_text: String,
    pub tuning: RollbackTuningConfig,
    pub timeout: Duration,
}

/// Holds reclaimed `SharedControlTransport` across `InMatch -> MatchResult` so an active
/// encrypted `SecurePeerTransport` can safely power encrypted Rematch/ReturnToRoom without losing
/// Noise_XX authentication, reusing nonces, or downgrading to plaintext LAN UDP.
#[derive(Resource, Default)]
pub struct ReclaimedInternetTransport(pub Option<SharedControlTransport>);

/// Active GGRS `P2PSession` + `RollbackGameHost` resource driving `InMatch` in LAN / Internet P2P mode.
#[derive(Resource)]
pub struct LanSessionRuntime {
    pub driver: LanP2pDriver,
    pub agreed: LanAgreedSession,
    pub is_encrypted: bool,
    pub transport_label: String,
    pub shared_control: Option<SharedControlTransport>,
    pub recovery: ConnectionRecoveryTracker,
    pub latest_local_input: NetInput,
    pub local_pause_menu_open: bool,
    pub disconnect_reason: Option<String>,
    pub desync_report: Option<DesyncDiagnosticReport>,
    pub match_result_sfx_played: bool,
    pub last_confirmed_round_announced: u8,
}

impl LanSessionRuntime {
    pub fn new(driver: LanP2pDriver, agreed: LanAgreedSession) -> Self {
        let mut recovery = ConnectionRecoveryTracker::default();
        recovery.mark_connected(std::time::Instant::now());
        Self {
            driver,
            agreed,
            is_encrypted: false,
            transport_label: "LAN Direct".to_string(),
            shared_control: None,
            recovery,
            latest_local_input: NetInput::default(),
            local_pause_menu_open: false,
            disconnect_reason: None,
            desync_report: None,
            match_result_sfx_played: false,
            last_confirmed_round_announced: 1,
        }
    }

    pub fn with_transport_info(mut self, is_encrypted: bool, transport_label: String) -> Self {
        self.is_encrypted = is_encrypted;
        self.transport_label = transport_label;
        self
    }

    pub fn with_shared_control(mut self, shared: Option<SharedControlTransport>) -> Self {
        self.shared_control = shared;
        self
    }

    pub fn match_config(&self) -> &MatchConfig {
        &self.agreed.spec.match_config
    }
}

/// Sample local keyboard state into a held-only `NetInput` bitmask using P1's local
/// bindings on both Host and Guest (so each player uses `A/D/W/S/J/K/L/U/I/O` on their own PC).
///
/// Returns `NetInput::default()` when the window is unfocused or the local pause overlay is open.
pub fn sample_local_lan_net_input(
    keys: &ButtonInput<KeyCode>,
    settings: &SettingsConfig,
    window_focused: bool,
    local_overlay_open: bool,
) -> NetInput {
    if !window_focused || local_overlay_open {
        return NetInput::default();
    }
    let b = &settings.p1_bindings;
    let mut bits = 0u16;
    if keys.pressed(b.left) {
        bits |= BTN_LEFT;
    }
    if keys.pressed(b.right) {
        bits |= BTN_RIGHT;
    }
    if keys.pressed(b.up) {
        bits |= BTN_UP;
    }
    if keys.pressed(b.down) {
        bits |= BTN_DOWN;
    }
    if keys.pressed(b.jump) {
        bits |= BTN_JUMP;
    }
    if keys.pressed(b.dash) {
        bits |= BTN_DASH;
    }
    if keys.pressed(b.attack) {
        bits |= BTN_ATTACK;
    }
    if keys.pressed(b.skill) {
        bits |= BTN_SKILL;
    }
    if keys.pressed(b.bisha) {
        bits |= BTN_BISHA;
    }
    if keys.pressed(b.assist) {
        bits |= BTN_ASSIST;
    }
    if keys.pressed(b.attack) && keys.pressed(b.jump) {
        bits |= BTN_WANKAI;
    }
    NetInput::from_bits(bits)
}

/// Sync `RollbackOverlayStats` from `LanP2pDriver` using real GGRS telemetry (`N/A` if not ready).
pub fn sync_overlay_from_lan_driver(stats: &mut RollbackOverlayStats, driver: &LanP2pDriver) {
    stats.update_from_host(
        &driver.host,
        driver.tuning.input_delay,
        driver.tuning.max_prediction_window,
    );
    stats.mode_label = format!("LAN {}", driver.role.label());
    stats.local_handle = Some(driver.role.local_handle());
    stats.session_state = if driver.disconnected {
        "Disconnected".to_string()
    } else if driver.network_interrupted {
        "Interrupted".to_string()
    } else {
        driver.stats.session_state.clone()
    };
    stats.max_prediction_window = driver.tuning.max_prediction_window;
    stats.ping_display = driver.stats.rtt_display();
    stats.local_frames_behind = driver.stats.local_frames_behind;
    stats.remote_frames_behind = driver.stats.remote_frames_behind;
    stats.send_queue_len = driver.stats.send_queue_len;
    stats.desync_count = driver.desync_reports.len() as u64;
    stats.current_frame = driver.stats.local_frame;
    stats.confirmed_frame = driver.stats.confirmed_frame;
    stats.predicted_frames = driver.stats.predicted_frames;
}

/// Disconnect or error reason shown in `AppState::LanDisconnected`.
#[derive(Resource, Clone, Debug)]
pub struct LanDisconnectReason(pub String);

#[derive(Component)]
pub struct LanConnectingUiMarker;

#[derive(Component)]
pub struct LanConnectingStatusText;

#[derive(Component)]
pub struct LanStatusBannerText;

#[derive(Component)]
pub struct LanDisconnectedUiMarker;

pub fn setup_lan_connecting(
    mut commands: Commands,
    cfg: Option<Res<LanGuiModeConfig>>,
    stage_reg: Option<Res<StageRegistryResource>>,
    assist_reg: Option<Res<AssistRegistryResource>>,
    asset_catalog: Option<Res<crate::app_state::AssetCatalogResource>>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    let Some(cfg) = cfg else {
        next_state.set(AppState::MainMenu);
        return;
    };

    let socket = match LanUdpSocket::bind_str(&cfg.bind_addr) {
        Ok(s) => s,
        Err(e) => {
            commands.insert_resource(LanDisconnectReason(format!("UDP bind failed: {e}")));
            next_state.set(AppState::LanDisconnected);
            return;
        }
    };

    let (host_machine, guest_machine, status_text) = match cfg.role {
        LanPlayerRole::Host => {
            let (Some(stage_reg), Some(assist_reg), Some(catalog)) = (
                stage_reg.as_ref(),
                assist_reg.as_ref(),
                asset_catalog.as_ref(),
            ) else {
                commands.insert_resource(LanDisconnectReason(
                    "Asset catalog not ready for LAN Host".to_string(),
                ));
                next_state.set(AppState::LanDisconnected);
                return;
            };
            let mut match_cfg = MatchConfig {
                mode: GameModeKind::LocalMultiplayer,
                p1_character_id: cfg.p1.clone(),
                p2_character_id: cfg.p2.clone(),
                p1_assist_id: cfg.p1_assist.clone(),
                p2_assist_id: cfg.p2_assist.clone(),
                stage_id: cfg.stage.clone(),
                ..MatchConfig::default()
            };
            let validated = match match_cfg.validate_against_catalog(
                &catalog.char_summaries,
                &stage_reg.0,
                &assist_reg.0,
            ) {
                Ok(v) => v,
                Err(e) => {
                    commands.insert_resource(LanDisconnectReason(format!(
                        "Invalid LAN Host MatchConfig: {e}"
                    )));
                    next_state.set(AppState::LanDisconnected);
                    return;
                }
            };
            match_cfg.asset_fingerprint = validated.expected_fingerprint;
            let session_id = 0x5B02_0000_0000_0001_u64;
            let spec = LanHandshakeSpec::new(
                match_cfg,
                &cfg.tuning,
                validated.expected_fingerprint,
                session_id,
            );
            let txt = format!(
                "LAN Host ({}) listening on {}\nWaiting for Guest handshake... (Esc to cancel)",
                cfg.p1,
                socket.local_addr()
            );
            (
                Some(HostHandshakeMachine::new(spec, cfg.timeout)),
                None,
                txt,
            )
        }
        LanPlayerRole::Guest => {
            let Some(peer_addr) = cfg.peer_addr else {
                commands.insert_resource(LanDisconnectReason(
                    "LAN Guest requires --peer <ip:port>".to_string(),
                ));
                next_state.set(AppState::LanDisconnected);
                return;
            };
            let txt = format!(
                "LAN Guest bound to {}\nConnecting to Host {}... (Esc to cancel)",
                socket.local_addr(),
                peer_addr
            );
            (
                None,
                Some(GuestHandshakeMachine::new(peer_addr, 0, cfg.timeout)),
                txt,
            )
        }
    };

    commands.insert_resource(LanHandshakeRuntime {
        role: cfg.role,
        socket: Some(socket),
        custom_control: None,
        is_encrypted: false,
        transport_label: "LAN Direct".to_string(),
        host_machine,
        guest_machine,
        agreed: None,
        status_text: status_text.clone(),
        tuning: cfg.tuning.clone(),
        timeout: cfg.timeout,
    });

    commands
        .spawn((
            DespawnOnExit(AppState::LanConnecting),
            LanConnectingUiMarker,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.06, 0.10, 0.96)),
        ))
        .with_children(|root| {
            root.spawn((
                LanConnectingStatusText,
                Text::new(status_text),
                TextFont {
                    font_size: FontSize::Px(24.0),
                    ..default()
                },
                TextColor(Color::srgb(0.92, 0.94, 0.98)),
            ));
        });
}

#[allow(clippy::too_many_arguments)]
pub fn update_lan_connecting(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut hs: Option<ResMut<LanHandshakeRuntime>>,
    stage_reg: Option<Res<StageRegistryResource>>,
    assist_reg: Option<Res<AssistRegistryResource>>,
    catalog: Option<Res<crate::app_state::AssetCatalogResource>>,
    mut session: ResMut<MenuSelectionSession>,
    mut loading: ResMut<MatchLoadingState>,
    mut next_state: ResMut<NextState<AppState>>,
    mut text_q: Query<&mut Text, With<LanConnectingStatusText>>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        commands.remove_resource::<LanHandshakeRuntime>();
        commands.remove_resource::<LanGuiModeConfig>();
        next_state.set(AppState::MainMenu);
        return;
    }
    let Some(ref mut hs_res) = hs else {
        return;
    };
    let hs = &mut **hs_res;
    let Some(ref mut socket) = hs.socket else {
        return;
    };

    let poll_res = if let Some(ref mut host_m) = hs.host_machine {
        for mut t in &mut text_q {
            **t = format!("{}\nElapsed: {:.1}s", hs.status_text, host_m.elapsed_secs());
        }
        host_m.poll_step(socket)
    } else if let Some(ref mut guest_m) = hs.guest_machine {
        let (Some(stage_reg), Some(assist_reg), Some(catalog)) =
            (stage_reg.as_ref(), assist_reg.as_ref(), catalog.as_ref())
        else {
            return;
        };
        let temp_chars =
            crate::character::CharacterRegistry::from_summaries(catalog.char_summaries.clone());
        for mut t in &mut text_q {
            **t = format!(
                "{}\nElapsed: {:.1}s",
                hs.status_text,
                guest_m.elapsed_secs()
            );
        }
        guest_m.poll_step(socket, &temp_chars, &stage_reg.0, &assist_reg.0)
    } else {
        return;
    };

    match poll_res {
        Ok(Some(agreed)) => {
            session.pending_match_config = agreed.spec.match_config.clone();
            if let Err(e) = loading
                .prepare_for_config(&agreed.spec.match_config, &catalog.unwrap().char_summaries)
            {
                commands.insert_resource(LanDisconnectReason(format!(
                    "MatchConfig validation failed: {e}"
                )));
                commands.remove_resource::<LanHandshakeRuntime>();
                next_state.set(AppState::LanDisconnected);
                return;
            }
            hs.agreed = Some(agreed);
            next_state.set(AppState::MatchLoading);
        }
        Ok(None) => {}
        Err(e) => {
            commands.insert_resource(LanDisconnectReason(format!("LAN handshake error: {e}")));
            commands.remove_resource::<LanHandshakeRuntime>();
            next_state.set(AppState::LanDisconnected);
        }
    }
}

/// Keep socket active during `AppState::MatchLoading` so:
/// 1) Early incoming `PKT_KIND_GGRS` packets from a faster peer are buffered rather than dropped.
/// 2) Host replies idempotently to any retried `StartMatchAck` if the first confirm was dropped.
pub fn poll_lan_loading_keepalive(
    mut hs: Option<ResMut<LanHandshakeRuntime>>,
    room_meta: Option<Res<crate::ui::multiplayer::LanActiveRoomMeta>>,
) {
    let Some(ref mut hs) = hs else {
        return;
    };
    let role = hs.role;
    let expected_sid = hs.agreed.as_ref().map(|a| a.session_id).unwrap_or(0);
    let room_id = room_meta.map(|m| m.room_id).unwrap_or(0);
    let handle_raw = |src: SocketAddr, raw: &[u8]| -> Option<Vec<u8>> {
        if role != LanPlayerRole::Host {
            return None;
        }
        let Ok(env) = bincode::deserialize::<crate::netcode::lobby::LobbyEnvelope>(raw) else {
            return None;
        };
        let crate::netcode::lobby::LobbyMessage::StartMatchAck { session_id } = env.message else {
            return None;
        };
        if session_id != expected_sid {
            return None;
        }
        let reply = crate::netcode::lobby::LobbyEnvelope {
            lobby_protocol_version: crate::netcode::lobby::LOBBY_PROTOCOL_VERSION,
            build_compat: crate::netcode::handshake::BUILD_COMPAT_ID.to_string(),
            sim_version: crate::simulation::MATCH_STATE_VERSION,
            input_protocol_version: crate::netcode::handshake::INPUT_PROTOCOL_VERSION,
            room_id,
            seq: env.seq.saturating_add(1),
            ack_seq: env.seq,
            revision: env.revision,
            message: crate::netcode::lobby::LobbyMessage::StartMatchAck { session_id },
        };
        let _ = src;
        bincode::serialize(&reply).ok()
    };

    if let Some(ref mut sock) = hs.socket {
        for (src, _pkt_sid, raw) in sock.poll_lobby_packets() {
            if let Some(payload) = handle_raw(src, &raw) {
                let _ = sock.send_framed(
                    crate::netcode::udp_transport::PKT_KIND_LOBBY,
                    room_id,
                    &payload,
                    src,
                );
            }
        }
    } else if let Some(ref mut custom) = hs.custom_control {
        for (ep, _pkt_sid, raw) in
            custom.poll_control(crate::netcode::udp_transport::PKT_KIND_LOBBY)
        {
            if let Some(src) = ep.socket_addr() {
                if let Some(payload) = handle_raw(src, &raw) {
                    let _ = custom.send_control(
                        crate::netcode::udp_transport::PKT_KIND_LOBBY,
                        room_id,
                        &payload,
                        &PeerEndpoint::UdpIpv4(src),
                    );
                }
            }
        }
    }
}

/// Runs `OnEnter(AppState::InMatch)` when `LanHandshakeRuntime` is present to start `P2PSession`.
pub fn setup_lan_in_match(
    mut commands: Commands,
    mut hs: Option<ResMut<LanHandshakeRuntime>>,
    runtime: Option<Res<MatchRuntimeState>>,
    match_cfg: Option<Res<MatchConfig>>,
    mut rollback_stats: ResMut<RollbackOverlayStats>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    let Some(ref mut hs) = hs else {
        return;
    };
    let is_encrypted = hs.is_encrypted;
    let transport_label = hs.transport_label.clone();
    let plain_sock = hs.socket.take();
    let custom_ctrl = hs.custom_control.take();
    let (Some(agreed), Some(runtime)) = (hs.agreed.take(), runtime.as_ref()) else {
        commands.insert_resource(LanDisconnectReason(
            "Missing network transport or agreed config on match entry".to_string(),
        ));
        commands.remove_resource::<LanHandshakeRuntime>();
        next_state.set(AppState::LanDisconnected);
        return;
    };

    let rules = match_cfg
        .as_ref()
        .map(|c| c.round_rules)
        .unwrap_or_default();
    let round_state = RollbackRoundState {
        round_number: 1,
        p1_wins: 0,
        p2_wins: 0,
        wins_to_win: rules.wins_to_win,
        match_winner: None,
        round_recorded: false,
        round_over_hold_ticks: 0,
        round_time_secs: rules.round_time_secs,
        hp_scale_pct: rules.hp_scale_pct,
    };

    let mut shared_control_slot: Option<SharedControlTransport> = None;
    let session_res = if let Some(socket) = plain_sock {
        build_lan_p2p_session(
            hs.role,
            agreed.peer_addr,
            socket,
            &hs.tuning,
            Duration::from_millis(6000),
        )
    } else if let Some(ctrl) = custom_ctrl {
        let res = if is_encrypted {
            let (boxed, shared) =
                crate::netcode::transport_abstraction::wrap_reclaimable_control_transport(ctrl);
            shared_control_slot = Some(shared);
            Ok(boxed)
        } else {
            ctrl.into_gameplay_socket()
        };
        match res {
            Ok(boxed) => build_p2p_session_with_socket(
                hs.role,
                agreed.peer_addr,
                boxed,
                &hs.tuning,
                Duration::from_millis(8000),
            ),
            Err(e) => Err(format!("gameplay socket handoff failed: {e}")),
        }
    } else {
        Err("Missing LAN/Internet transport socket on match entry".to_string())
    };

    let session = match session_res {
        Ok(s) => s,
        Err(e) => {
            commands.insert_resource(LanDisconnectReason(format!(
                "Failed to start GGRS P2PSession: {e}"
            )));
            commands.remove_resource::<LanHandshakeRuntime>();
            next_state.set(AppState::LanDisconnected);
            return;
        }
    };

    let driver = LanP2pDriver::new(
        session,
        runtime.sim.clone(),
        round_state,
        hs.role,
        hs.tuning.clone(),
    );
    sync_overlay_from_lan_driver(&mut rollback_stats, &driver);
    commands.remove_resource::<ReclaimedInternetTransport>();
    commands.insert_resource(
        LanSessionRuntime::new(driver, agreed)
            .with_transport_info(is_encrypted, transport_label)
            .with_shared_control(shared_control_slot),
    );
    commands.remove_resource::<LanHandshakeRuntime>();

    let sync_banner = if is_encrypted {
        "Synchronizing with encrypted P2P peer (Noise_XX + ICE)..."
    } else {
        "Synchronizing with LAN peer..."
    };
    commands
        .spawn((
            DespawnOnExit(AppState::InMatch),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(82.0),
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|wrap| {
            wrap.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.06, 0.12, 0.82)),
            ))
            .with_children(|box_| {
                box_.spawn((
                    LanStatusBannerText,
                    Text::new(sync_banner),
                    TextFont {
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.90, 0.35)),
                ));
            });
        });
}

#[derive(SystemParam)]
pub struct LanFixedParams<'w, 's> {
    pub commands: Commands<'w, 's>,
    pub keys: Res<'w, ButtonInput<KeyCode>>,
    pub settings: Res<'w, SettingsConfig>,
    pub registry: Option<Res<'w, CharacterRegistryResource>>,
    pub assist_reg: Option<Res<'w, AssistRegistryResource>>,
    pub audio_cfg: Res<'w, AudioConfigResource>,
    pub audio_handles: Option<Res<'w, AudioHandlesResource>>,
    pub rollback_stats: ResMut<'w, RollbackOverlayStats>,
    pub next_state: ResMut<'w, NextState<AppState>>,
}

/// Single simulation authority for LAN matches in `FixedUpdate` (60 Hz).
/// Local `step_fixed_simulation` is disabled whenever `LanSessionRuntime` exists.
pub fn step_lan_fixed_simulation(
    mut lan_rt: ResMut<LanSessionRuntime>,
    mut runtime: Option<ResMut<MatchRuntimeState>>,
    mut series: ResMut<MatchSeriesState>,
    window: Single<&Window>,
    mut p: LanFixedParams,
) {
    let local_input = sample_local_lan_net_input(
        &p.keys,
        &p.settings,
        window.focused,
        lan_rt.local_pause_menu_open,
    );
    lan_rt.latest_local_input = local_input;

    lan_rt.driver.poll_network_and_events();
    let now = std::time::Instant::now();
    if lan_rt.driver.network_interrupted {
        lan_rt.recovery.on_interrupted(now);
    } else if lan_rt.recovery.active_interruption_started.is_some() {
        lan_rt.recovery.on_resumed(now);
    }
    lan_rt.recovery.prediction_stalls = lan_rt.driver.prediction_threshold_hits;
    lan_rt.recovery.refresh_duration(now);

    if let Some(report) = lan_rt.driver.desync_reports.first() {
        let summary = report.format_summary();
        eprintln!("[lan-desync] {summary}");
        if let Some(slot) = lan_rt.shared_control.take() {
            if let Ok(mut g) = slot.lock() {
                *g = None;
            }
        }
        p.commands.insert_resource(LanDisconnectReason(format!(
            "Deterministic desync detected!\n{summary}"
        )));
        p.next_state.set(AppState::LanDisconnected);
        return;
    }
    if lan_rt.driver.disconnected {
        let mut peer_graceful = false;
        if let Some(slot) = lan_rt.shared_control.take() {
            if let Ok(mut g) = slot.lock() {
                if let Some(ref ctrl) = *g {
                    peer_graceful = ctrl.peer_exited_gracefully();
                }
                // Release sockets and cryptographic keys immediately upon permanent failure
                *g = None;
            }
        }
        let cat = if peer_graceful {
            ConnectionFailureCategory::PeerApplicationExit
        } else {
            ConnectionFailureCategory::PermanentDisconnect
        };
        let msg = match (lan_rt.is_encrypted, cat) {
            (true, ConnectionFailureCategory::PeerApplicationExit) => {
                "Peer exited encrypted Internet P2P session gracefully. Session keys cleared."
                    .to_string()
            }
            (true, _) => {
                "Encrypted Internet P2P connection lost (PermanentDisconnect). Session keys cleared; return to Internet P2P Menu or Fallback to reconnect."
                    .to_string()
            }
            (false, _) => "Peer disconnected from LAN match.".to_string(),
        };
        lan_rt.recovery.on_permanent_failure(now, cat, msg.clone());
        p.commands.insert_resource(LanDisconnectReason(msg));
        p.next_state.set(AppState::LanDisconnected);
        return;
    }

    if lan_rt.driver.session.current_state() != SessionState::Running {
        sync_overlay_from_lan_driver(&mut p.rollback_stats, &lan_rt.driver);
        return;
    }

    let (Some(registry), Some(assist_reg)) = (p.registry.as_ref(), p.assist_reg.as_ref()) else {
        return;
    };

    if let Err(e) =
        lan_rt
            .driver
            .try_advance_frame(local_input, &registry.0.variants, &assist_reg.0.assists)
    {
        p.commands
            .insert_resource(LanDisconnectReason(format!("GGRS session error: {e}")));
        p.next_state.set(AppState::LanDisconnected);
        return;
    }

    // Reconcile presentation state from the final post-rollback snapshot ONLY (never intermediate frames).
    if let Some(ref mut runtime) = runtime {
        let audible = std::mem::take(&mut lan_rt.driver.last_audible_events);
        runtime.sim = lan_rt.driver.host.snapshot.sim.clone();
        runtime.sim.tick_audio_events = audible;
        runtime.paused = false;
        series.update_combos_from_sim(&runtime.sim);
    }

    // Confirmed-only round & match progression
    let out = lan_rt.driver.confirmed_outcome.clone();
    series.round_number = out.confirmed_round_number.max(1);
    series.p1_wins = out.confirmed_p1_wins;
    series.p2_wins = out.confirmed_p2_wins;
    series.match_winner = out.confirmed_match_winner.map(|w| w as usize);

    if series.round_number > lan_rt.last_confirmed_round_announced {
        lan_rt.last_confirmed_round_announced = series.round_number;
        play_ui_sfx(
            &mut p.commands,
            &p.audio_cfg,
            p.audio_handles.as_deref(),
            "ko",
        );
    }

    if out.confirmed_match_winner.is_some() && !lan_rt.match_result_sfx_played {
        lan_rt.match_result_sfx_played = true;
        play_ui_sfx(
            &mut p.commands,
            &p.audio_cfg,
            p.audio_handles.as_deref(),
            "ko",
        );
        play_ui_sfx(
            &mut p.commands,
            &p.audio_cfg,
            p.audio_handles.as_deref(),
            "gameover",
        );
        if lan_rt.is_encrypted {
            let reclaimed = lan_rt.shared_control.take();
            p.commands
                .insert_resource(ReclaimedInternetTransport(reclaimed));
        }
        p.commands.remove_resource::<LanSessionRuntime>();
        p.next_state.set(AppState::MatchResult);
    }

    sync_overlay_from_lan_driver(&mut p.rollback_stats, &lan_rt.driver);
    if !p.settings.network.show_network_overlay {
        p.rollback_stats.active = false;
    }
}

pub fn update_lan_status_and_pause_overlay(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut lan_rt: ResMut<LanSessionRuntime>,
    mut next_state: ResMut<NextState<AppState>>,
    mut banner_q: Query<&mut Text, With<LanStatusBannerText>>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        lan_rt.local_pause_menu_open = !lan_rt.local_pause_menu_open;
    }
    if lan_rt.local_pause_menu_open && keys.just_pressed(KeyCode::KeyQ) {
        if let Some(slot) = lan_rt.shared_control.take() {
            if let Ok(mut g) = slot.lock() {
                if let Some(ref mut ctrl) = *g {
                    ctrl.send_disconnect_notice("peer exited match");
                }
                *g = None;
            }
        }
        commands.remove_resource::<ReclaimedInternetTransport>();
        commands.remove_resource::<LanSessionRuntime>();
        commands.remove_resource::<LanGuiModeConfig>();
        next_state.set(AppState::MainMenu);
        return;
    }

    let tag = if lan_rt.is_encrypted { "P2P" } else { "LAN" };
    let msg = if lan_rt.local_pause_menu_open {
        format!(
            "[{tag} {}] Local Overlay: Esc = Resume | Q = Leave Match (Remote continues)",
            lan_rt.driver.role.label()
        )
    } else if lan_rt.driver.session.current_state() != SessionState::Running {
        format!(
            "[{tag} {} | {}] Synchronizing with peer {}...",
            lan_rt.driver.role.label(),
            lan_rt.transport_label,
            lan_rt.agreed.peer_addr
        )
    } else if lan_rt.driver.network_interrupted {
        format!(
            "[{tag} {}] Connection Interrupted — waiting for peer...",
            lan_rt.driver.role.label()
        )
    } else {
        String::new()
    };

    for mut t in &mut banner_q {
        **t = msg.clone();
    }
}

pub type MatchWorldFilter = Or<(
    With<FighterSlotMarker>,
    With<StageLayerMarker>,
    With<ProjectileSpriteMarker>,
    With<AssistSpriteMarker>,
    With<NestedSpriteMarker>,
)>;

pub fn setup_lan_disconnected(
    mut commands: Commands,
    reason: Option<Res<LanDisconnectReason>>,
    mut rollback_stats: ResMut<RollbackOverlayStats>,
    hud_q: Query<Entity, With<crate::ui::BattleHudRoot>>,
    world_q: Query<Entity, MatchWorldFilter>,
) {
    commands.remove_resource::<LanSessionRuntime>();
    commands.remove_resource::<LanHandshakeRuntime>();
    commands.remove_resource::<ReclaimedInternetTransport>();
    commands.remove_resource::<MatchRuntimeState>();
    rollback_stats.active = false;
    cleanup_battle_hud(commands.reborrow(), hud_q);
    for e in &world_q {
        commands.entity(e).despawn();
    }

    let msg = reason
        .map(|r| r.0.clone())
        .unwrap_or_else(|| "LAN connection closed.".to_string());
    commands
        .spawn((
            DespawnOnExit(AppState::LanDisconnected),
            LanDisconnectedUiMarker,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.08, 0.04, 0.05, 0.96)),
        ))
        .with_children(|root| {
            root.spawn((
                Text::new(format!(
                    "LAN Match Ended\n\n{msg}\n\nPress Enter or Esc to return to Main Menu"
                )),
                TextFont {
                    font_size: FontSize::Px(24.0),
                    ..default()
                },
                TextColor(Color::srgb(0.98, 0.85, 0.85)),
            ));
        });
}

pub fn update_lan_disconnected(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    if keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::Escape)
    {
        commands.remove_resource::<LanDisconnectReason>();
        commands.remove_resource::<LanGuiModeConfig>();
        next_state.set(AppState::MainMenu);
    }
}

pub fn cleanup_lan_on_main_menu(
    mut commands: Commands,
    mut rollback_stats: ResMut<RollbackOverlayStats>,
) {
    commands.remove_resource::<LanSessionRuntime>();
    commands.remove_resource::<LanHandshakeRuntime>();
    commands.remove_resource::<ReclaimedInternetTransport>();
    commands.remove_resource::<LanDisconnectReason>();
    commands.remove_resource::<LanGuiModeConfig>();
    rollback_stats.active = false;
}
