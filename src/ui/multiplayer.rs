//! Native LAN Multiplayer UI Screens:
//! - `AppState::MultiplayerMenu`
//! - `AppState::HostRoom`
//! - `AppState::JoinRoom`
//! - `AppState::RoomLobby`
//! - `AppState::DiscoverRooms`
//! - `AppState::NetworkSettings`

use crate::app_state::{AppState, AssetCatalogResource, MatchLoadingState, MenuSelectionSession};
use crate::audio::{play_ui_sfx, AudioConfigResource, AudioHandlesResource};
use crate::config::{NetworkSettingsConfig, SettingsConfig, DEFAULT_LAN_PORT};
use crate::netcode::config::RollbackTuningConfig;
use crate::netcode::diagnostics::RollbackOverlayStats;
use crate::netcode::discovery::{
    LanDiscoveryBeacon, LanDiscoveryListener, LanDiscoveryPacket, DISCOVERY_ROOM_TTL,
};
use crate::netcode::handshake::LanAgreedSession;
use crate::netcode::lan_gui::{
    LanDisconnectReason, LanHandshakeRuntime, LanSessionRuntime, ReclaimedInternetTransport,
};
use crate::netcode::lan_session::LanPlayerRole;
use crate::netcode::lobby::{
    GuestAssistChoice, GuestPickChoice, LanLobbyRuntime, LobbyEvent, LobbyPhase, LobbySyncState,
    PostMatchChoice,
};
use crate::netcode::net_diag::{
    detect_adapter_warnings, enumerate_local_ipv4_interfaces, select_preferred_lan_ip,
    ConnectionDiagnosticsReport, DiagnosticPacketCounters, InvalidPacketCounters,
    LanInterfaceCandidate,
};
use crate::netcode::transport_abstraction::take_reclaimed_transport;
use crate::netcode::udp_transport::LanUdpSocket;
use crate::rendering::{AssistRegistryResource, CharacterRegistryResource, StageRegistryResource};
use crate::ui::components::{
    spawn_panel_card, spawn_section_header, spawn_title_banner, spawn_tooltip_footer,
    ActionButtonKind,
};
use crate::ui::navigation::{
    apply_button_style, hover_newly_entered, step_wrap, was_pressed, MenuButtonRole, UiTextFocus,
};
use crate::ui::theme::{
    format_network_quality_summary, ACCENT_BORDER_BLUE, ACCENT_CRIMSON, ACCENT_CYAN, ACCENT_GOLD,
    ACCENT_GREEN, BG_PANEL, BG_SCREEN, FONT_BODY, FONT_SMALL, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::ui::{sanitize_ui_name, screen_root_bundle, UiAssetsResource};
use bevy::ecs::system::SystemParam;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;
use std::net::{Ipv4Addr, SocketAddr};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

// ---------- Pure Networking, IP, Bind, Validation & Clipboard Helpers ----------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BindMode {
    #[default]
    AllInterfaces,
    LocalhostOnly,
}

impl BindMode {
    pub fn bind_ip_str(self) -> &'static str {
        match self {
            Self::AllInterfaces => "0.0.0.0",
            Self::LocalhostOnly => "127.0.0.1",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AllInterfaces => "0.0.0.0 (LAN All Interfaces - Recommended)",
            Self::LocalhostOnly => "127.0.0.1 (Same-PC Loopback Only)",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::AllInterfaces => Self::LocalhostOnly,
            Self::LocalhostOnly => Self::AllInterfaces,
        }
    }
}

/// Detect the machine's preferred physical non-loopback LAN IPv4 address (Ethernet > Wi-Fi > LAN,
/// deprioritizing VPN/virtual adapters). Fails gracefully (`None`) when offline or loopback-only.
pub fn detect_local_lan_ipv4() -> Option<Ipv4Addr> {
    let list = enumerate_local_ipv4_interfaces();
    select_preferred_lan_ip(&list)
}

/// Format a clear, unambiguous connection hint distinguishing Bind IP, LAN IP, and Loopback IP.
pub fn format_connect_hint(
    bind_mode: BindMode,
    detected_lan: Option<Ipv4Addr>,
    port: u16,
) -> (String, String) {
    let bind_addr = format!("{}:{port}", bind_mode.bind_ip_str());
    match bind_mode {
        BindMode::LocalhostOnly => (
            bind_addr,
            format!("Same-PC loopback only — Guest must join 127.0.0.1:{port}"),
        ),
        BindMode::AllInterfaces => match detected_lan {
            Some(lan_ip) => (
                format!("{lan_ip}:{port}"),
                format!("Share {lan_ip}:{port} with LAN Guest (or 127.0.0.1:{port} on same PC)"),
            ),
            None => (
                format!("127.0.0.1:{port}"),
                format!(
                    "No non-loopback LAN interface detected; use 127.0.0.1:{port} for same-PC test"
                ),
            ),
        },
    }
}

/// Parse pasted `"192.168.1.42:7000"` or `"192.168.1.42"` strings cleanly into `(ip, Option<port>)`.
pub fn parse_ipv4_port_paste(raw: &str) -> Option<(String, Option<String>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((ip_part, port_part)) = trimmed.rsplit_once(':') {
        let ip_clean = ip_part.trim();
        let port_clean = port_part.trim();
        if ip_clean.parse::<Ipv4Addr>().is_ok()
            && !port_clean.is_empty()
            && port_clean.parse::<u16>().is_ok()
        {
            return Some((ip_clean.to_string(), Some(port_clean.to_string())));
        }
        return None;
    }
    if trimmed.parse::<Ipv4Addr>().is_ok() {
        return Some((trimmed.to_string(), None));
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedHostForm {
    pub room_name: String,
    pub bind_addr: String,
    pub port: u16,
    pub input_delay: usize,
    pub max_prediction_window: usize,
}

pub fn validate_host_room_form(
    room_name: &str,
    port_str: &str,
    bind_mode: BindMode,
    input_delay: usize,
    max_prediction_window: usize,
) -> Result<ValidatedHostForm, String> {
    let name = room_name.trim();
    if name.is_empty() {
        return Err("Room name cannot be empty.".to_string());
    }
    if name.len() > 28 {
        return Err("Room name must be 28 characters or fewer.".to_string());
    }
    let port: u16 = port_str.trim().parse().map_err(|_| {
        format!(
            "Invalid Host listen port '{}'. Enter 1024-65535.",
            port_str.trim()
        )
    })?;
    if port < 1024 {
        return Err(format!(
            "Listen port {port} is privileged; choose 1024-65535."
        ));
    }
    if input_delay > 6 {
        return Err(format!("Input delay {input_delay} exceeds 0-6 frames."));
    }
    if !(2..=12).contains(&max_prediction_window) {
        return Err(format!(
            "Max prediction window {max_prediction_window} must be 2-12 frames."
        ));
    }
    Ok(ValidatedHostForm {
        room_name: name.to_string(),
        bind_addr: format!("{}:{port}", bind_mode.bind_ip_str()),
        port,
        input_delay,
        max_prediction_window,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedJoinForm {
    pub host_addr: SocketAddr,
    pub bind_addr: String,
}

pub fn validate_join_room_form(
    host_ip_str: &str,
    host_port_str: &str,
    local_bind_port_str: &str,
) -> Result<ValidatedJoinForm, String> {
    let ip: Ipv4Addr = host_ip_str.trim().parse().map_err(|_| {
        format!(
            "Invalid Host IPv4 '{}'. Example: 192.168.1.42 or 127.0.0.1",
            host_ip_str.trim()
        )
    })?;
    if ip.is_unspecified() {
        return Err(
            "0.0.0.0 is a server bind address, not a destination IP. Use 127.0.0.1 (same PC) or the Host's LAN IP."
                .to_string(),
        );
    }
    let port: u16 = host_port_str.trim().parse().map_err(|_| {
        format!(
            "Invalid Host port '{}'. Enter 1024-65535.",
            host_port_str.trim()
        )
    })?;
    if port == 0 {
        return Err("Host port cannot be 0.".to_string());
    }
    let local_port_trim = local_bind_port_str.trim();
    let local_port: u16 = if local_port_trim.is_empty() {
        0
    } else {
        local_port_trim.parse().map_err(|_| {
            format!("Invalid Local Bind Port '{local_port_trim}'. Enter 0 (auto) or 1024-65535.")
        })?
    };
    if local_port != 0 && local_port < 1024 {
        return Err("Local bind port must be 0 (auto) or 1024-65535.".to_string());
    }
    Ok(ValidatedJoinForm {
        host_addr: SocketAddr::from((ip, port)),
        bind_addr: format!("0.0.0.0:{local_port}"),
    })
}

static IN_APP_CLIPBOARD: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn read_clipboard_text() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        for (bin, args) in [
            ("wl-paste", &["--no-newline"][..]),
            ("xclip", &["-selection", "clipboard", "-o"][..]),
            ("xsel", &["--clipboard", "--output"][..]),
        ] {
            if let Ok(out) = Command::new(bin).args(args).output() {
                if out.status.success() {
                    return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
                }
            }
        }
        if let Ok(guard) = IN_APP_CLIPBOARD.lock() {
            if let Some(ref s) = *guard {
                return Ok(s.clone());
            }
        }
        Err(
            "Clipboard paste unavailable (install wl-clipboard or xclip, or type IP directly)"
                .to_string(),
        )
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(out) = Command::new("powershell")
            .args(["-NoProfile", "-Command", "Get-Clipboard"])
            .output()
        {
            if out.status.success() {
                return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
            }
        }
        if let Ok(guard) = IN_APP_CLIPBOARD.lock() {
            if let Some(ref s) = *guard {
                return Ok(s.clone());
            }
        }
        Err("Failed to read Windows clipboard".to_string())
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        if let Ok(guard) = IN_APP_CLIPBOARD.lock() {
            if let Some(ref s) = *guard {
                return Ok(s.clone());
            }
        }
        Err("Clipboard read unsupported on this platform".to_string())
    }
}

pub fn write_clipboard_text(text: &str) -> Result<(), String> {
    if let Ok(mut guard) = IN_APP_CLIPBOARD.lock() {
        *guard = Some(text.to_string());
    }
    #[cfg(target_os = "linux")]
    {
        for (bin, args) in [
            ("wl-copy", &[][..]),
            ("xclip", &["-selection", "clipboard"][..]),
            ("xsel", &["--clipboard", "--input"][..]),
        ] {
            if let Ok(mut child) = Command::new(bin).args(args).stdin(Stdio::piped()).spawn() {
                use std::io::Write;
                if let Some(ref mut stdin) = child.stdin {
                    let _ = stdin.write_all(text.as_bytes());
                }
                if child.wait().is_ok_and(|s| s.success()) {
                    return Ok(());
                }
            }
        }
        Err(format!(
            "Saved to in-app clipboard (OS clipboard tool unavailable; share manually: {text})"
        ))
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(mut child) = Command::new("cmd")
            .args(["/C", "clip"])
            .stdin(Stdio::piped())
            .spawn()
        {
            use std::io::Write;
            if let Some(ref mut stdin) = child.stdin {
                let _ = stdin.write_all(text.as_bytes());
            }
            if child.wait().is_ok_and(|s| s.success()) {
                return Ok(());
            }
        }
        Err(format!("Saved to in-app clipboard; copy manually: {text}"))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err(format!("Saved to in-app clipboard; copy manually: {text}"))
    }
}

fn allocate_room_id() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x4256_4E35);
    let pid = std::process::id() as u64;
    let mixed = nanos ^ pid.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    if mixed == 0 {
        0x4256_4E35_0000_0001
    } else {
        mixed
    }
}

/// Deterministic keyboard typing helper for text inputs (`room_name`, `ip`, `port`).
pub fn apply_keys_to_field(
    keys: &ButtonInput<KeyCode>,
    buf: &mut String,
    max_len: usize,
    digits_and_dot_only: bool,
    digits_only: bool,
) -> bool {
    let mut changed = false;
    if keys.just_pressed(KeyCode::Backspace) && !buf.is_empty() {
        buf.pop();
        changed = true;
    }
    if buf.len() >= max_len {
        return changed;
    }
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);

    let digit_map = [
        (KeyCode::Digit0, '0'),
        (KeyCode::Numpad0, '0'),
        (KeyCode::Digit1, '1'),
        (KeyCode::Numpad1, '1'),
        (KeyCode::Digit2, '2'),
        (KeyCode::Numpad2, '2'),
        (KeyCode::Digit3, '3'),
        (KeyCode::Numpad3, '3'),
        (KeyCode::Digit4, '4'),
        (KeyCode::Numpad4, '4'),
        (KeyCode::Digit5, '5'),
        (KeyCode::Numpad5, '5'),
        (KeyCode::Digit6, '6'),
        (KeyCode::Numpad6, '6'),
        (KeyCode::Digit7, '7'),
        (KeyCode::Numpad7, '7'),
        (KeyCode::Digit8, '8'),
        (KeyCode::Numpad8, '8'),
        (KeyCode::Digit9, '9'),
        (KeyCode::Numpad9, '9'),
    ];
    for (kc, ch) in digit_map {
        if keys.just_pressed(kc) && buf.len() < max_len {
            buf.push(ch);
            changed = true;
        }
    }
    if digits_only {
        return changed;
    }
    if (keys.just_pressed(KeyCode::Period) || keys.just_pressed(KeyCode::NumpadDecimal))
        && buf.len() < max_len
    {
        buf.push('.');
        changed = true;
    }
    if digits_and_dot_only {
        return changed;
    }

    if keys.just_pressed(KeyCode::Space) && buf.len() < max_len {
        buf.push(' ');
        changed = true;
    }
    if keys.just_pressed(KeyCode::Minus) && buf.len() < max_len {
        buf.push(if shift { '_' } else { '-' });
        changed = true;
    }
    let alpha_map = [
        (KeyCode::KeyA, 'a'),
        (KeyCode::KeyB, 'b'),
        (KeyCode::KeyC, 'c'),
        (KeyCode::KeyD, 'd'),
        (KeyCode::KeyE, 'e'),
        (KeyCode::KeyF, 'f'),
        (KeyCode::KeyG, 'g'),
        (KeyCode::KeyH, 'h'),
        (KeyCode::KeyI, 'i'),
        (KeyCode::KeyJ, 'j'),
        (KeyCode::KeyK, 'k'),
        (KeyCode::KeyL, 'l'),
        (KeyCode::KeyM, 'm'),
        (KeyCode::KeyN, 'n'),
        (KeyCode::KeyO, 'o'),
        (KeyCode::KeyP, 'p'),
        (KeyCode::KeyQ, 'q'),
        (KeyCode::KeyR, 'r'),
        (KeyCode::KeyS, 's'),
        (KeyCode::KeyT, 't'),
        (KeyCode::KeyU, 'u'),
        (KeyCode::KeyV, 'v'),
        (KeyCode::KeyW, 'w'),
        (KeyCode::KeyX, 'x'),
        (KeyCode::KeyY, 'y'),
        (KeyCode::KeyZ, 'z'),
    ];
    for (kc, lo) in alpha_map {
        if keys.just_pressed(kc) && buf.len() < max_len {
            buf.push(if shift { lo.to_ascii_uppercase() } else { lo });
            changed = true;
        }
    }
    changed
}

// ---------- Persistent Multiplayer Form & Metadata Resources ----------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HostFieldFocus {
    #[default]
    RoomName,
    Port,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JoinFieldFocus {
    #[default]
    HostIp,
    HostPort,
    LocalBindPort,
}

#[derive(Resource, Clone, Debug)]
pub struct MultiplayerUiState {
    pub menu_index: usize,
    // Host Room form
    pub room_name: String,
    pub host_port: String,
    pub bind_mode: BindMode,
    pub advertise_discovery: bool,
    pub host_input_delay: usize,
    pub host_max_prediction: usize,
    pub host_focus: HostFieldFocus,
    pub detected_lan_ip: Option<Ipv4Addr>,
    pub detected_interfaces: Vec<LanInterfaceCandidate>,
    pub adapter_warnings: Vec<String>,
    pub host_status: Option<(String, bool)>,
    // Join Room form
    pub join_ip: String,
    pub join_port: String,
    pub local_bind_port: String,
    pub join_focus: JoinFieldFocus,
    pub join_status: Option<(String, bool)>,
    // Discovery / Settings / Diagnostics UI cursors
    pub network_settings_row: usize,
    pub network_settings_status: Option<(String, bool)>,
    pub return_from_net_settings: AppState,
    pub return_from_diagnostics: AppState,
    pub diag_export_status: Option<String>,
    // Post-match banner
    pub post_match_status: Option<String>,
}

impl Default for MultiplayerUiState {
    fn default() -> Self {
        let ifaces = enumerate_local_ipv4_interfaces();
        let pref = select_preferred_lan_ip(&ifaces);
        let warns = detect_adapter_warnings(&ifaces);
        Self {
            menu_index: 0,
            room_name: "BVN LAN Room".to_string(),
            host_port: DEFAULT_LAN_PORT.to_string(),
            bind_mode: BindMode::AllInterfaces,
            advertise_discovery: true,
            host_input_delay: 2,
            host_max_prediction: 8,
            host_focus: HostFieldFocus::RoomName,
            detected_lan_ip: pref,
            detected_interfaces: ifaces,
            adapter_warnings: warns,
            host_status: None,
            join_ip: "127.0.0.1".to_string(),
            join_port: DEFAULT_LAN_PORT.to_string(),
            local_bind_port: "0".to_string(),
            join_focus: JoinFieldFocus::HostIp,
            join_status: None,
            network_settings_row: 0,
            network_settings_status: None,
            return_from_net_settings: AppState::MultiplayerMenu,
            return_from_diagnostics: AppState::MultiplayerMenu,
            diag_export_status: None,
            post_match_status: None,
        }
    }
}

impl MultiplayerUiState {
    pub fn refresh_interfaces(&mut self) {
        let ifaces = enumerate_local_ipv4_interfaces();
        self.detected_lan_ip = select_preferred_lan_ip(&ifaces);
        self.adapter_warnings = detect_adapter_warnings(&ifaces);
        self.detected_interfaces = ifaces;
    }

    pub fn sync_defaults_from_settings(&mut self, settings: &SettingsConfig) {
        self.refresh_interfaces();
        self.host_port = settings.network.default_lan_port.to_string();
        self.join_port = settings.network.default_lan_port.to_string();
        self.host_input_delay = settings.network.input_delay;
        self.host_max_prediction = settings.network.max_prediction_window;
    }
}

/// Preserved room metadata across `MatchLoading` and `InMatch` so `MatchResult` can
/// reconstruct `LanLobbyRuntime` for mutual Rematch or Return-to-Room without losing room state.
#[derive(Resource, Clone, Debug)]
pub struct LanActiveRoomMeta {
    pub role: LanPlayerRole,
    pub room_id: u64,
    pub local_socket_addr: SocketAddr,
    pub peer_addr: SocketAddr,
    pub sync_state: LobbySyncState,
    pub advertise_discovery: bool,
    pub connection_timeout: Duration,
    pub active_session_id: u64,
    pub is_encrypted: bool,
    pub transport_label: String,
}

#[derive(Resource, Default)]
pub struct LobbyRuntimeResource(pub Option<LanLobbyRuntime>);

#[derive(Resource, Default)]
pub struct DiscoveryBeaconResource(pub Option<LanDiscoveryBeacon>);

#[derive(Resource, Default)]
pub struct DiscoveryListenerResource {
    pub listener: Option<LanDiscoveryListener>,
    pub bind_error: Option<String>,
    pub listed_room_ids: Vec<u64>,
}

#[derive(SystemParam)]
pub struct RoomLobbyNetExtras<'w> {
    pub settings: Res<'w, SettingsConfig>,
    pub beacon: ResMut<'w, DiscoveryBeaconResource>,
    pub session: ResMut<'w, MenuSelectionSession>,
    pub loading: ResMut<'w, MatchLoadingState>,
}

// ---------- Shared SystemParam Helpers ----------

#[derive(SystemParam)]
pub struct AudioFeedbackParam<'w> {
    pub audio_cfg: Res<'w, AudioConfigResource>,
    pub audio_handles: Option<Res<'w, AudioHandlesResource>>,
}

#[derive(SystemParam)]
pub struct RegistriesSnapshotParam<'w> {
    pub catalog: Option<Res<'w, AssetCatalogResource>>,
    pub chars: Option<Res<'w, CharacterRegistryResource>>,
    pub stages: Option<Res<'w, StageRegistryResource>>,
    pub assists: Option<Res<'w, AssistRegistryResource>>,
}

// ---------- 1. Multiplayer Menu ----------

#[derive(Component)]
pub struct MultiplayerMenuBtn {
    pub index: usize,
    pub disabled: bool,
}

const MULTIPLAYER_MENU_ITEMS: [(&str, &str, bool); 9] = [
    ("HOST LAN ROOM", "Create a 2-player LAN room on UDP", false),
    (
        "JOIN LAN ROOM",
        "Connect directly via Host IPv4 & Port",
        false,
    ),
    (
        "DISCOVER LAN ROOMS",
        "Scan local subnet via UDP broadcast",
        false,
    ),
    (
        "CREATE INTERNET ROOM",
        "Create Invite Code + Noise_XX + ICE (Experimental)",
        false,
    ),
    (
        "JOIN INTERNET ROOM",
        "Paste friend's Invite & send Reply Code (Experimental)",
        false,
    ),
    (
        "INTERNET P2P HUB",
        "Overview & controls for zero-server Internet P2P",
        false,
    ),
    (
        "NETWORK SETTINGS",
        "Ports, Input Delay, Prediction Window, Overlay & STUN",
        false,
    ),
    (
        "CONNECTION DIAGNOSTICS",
        "Interfaces, RTT, Packet Counters & Export Report",
        false,
    ),
    ("BACK TO MAIN MENU", "Return to Title Screen", false),
];

pub fn setup_multiplayer_menu(
    mut commands: Commands,
    mut mp_ui: ResMut<MultiplayerUiState>,
    settings: Res<SettingsConfig>,
    mut text_focus: Option<ResMut<UiTextFocus>>,
) {
    if let Some(ref mut tf) = text_focus {
        tf.active = false;
    }
    mp_ui.menu_index = 0;
    mp_ui.sync_defaults_from_settings(&settings);

    commands
        .spawn((
            screen_root_bundle(AppState::MultiplayerMenu),
            BackgroundColor(BG_SCREEN),
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(6.0),
                ..default()
            })
            .with_children(|col| {
                let lan_label = match mp_ui.detected_lan_ip {
                    Some(ip) => format!("Detected Local LAN IPv4: {ip} | Zero-cost Direct UDP"),
                    None => {
                        "Local IPv4: Loopback only (127.0.0.1 for same-PC dual-window test)".into()
                    }
                };
                spawn_title_banner(
                    col,
                    "ONLINE MULTIPLAYER (ZERO-COST P2P & GGRS)",
                    Some(&lan_label),
                );

                spawn_panel_card(col, 580.0, ACCENT_BORDER_BLUE, 10.0, 4.0).with_children(|card| {
                    let spawn_group_btn =
                        |p: &mut ChildSpawnerCommands, idx: usize, primary: bool| {
                            let (title, sub, disabled) = MULTIPLAYER_MENU_ITEMS[idx];
                            let kind = if disabled {
                                ActionButtonKind::Disabled
                            } else if primary {
                                ActionButtonKind::Primary
                            } else {
                                ActionButtonKind::Standard
                            };
                            p.spawn((
                                Button,
                                Hovered::default(),
                                MultiplayerMenuBtn {
                                    index: idx,
                                    disabled,
                                },
                                Node {
                                    width: Val::Percent(100.0),
                                    padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                                    border: UiRect::all(Val::Px(1.5)),
                                    flex_direction: FlexDirection::Row,
                                    justify_content: JustifyContent::SpaceBetween,
                                    align_items: AlignItems::Center,
                                    ..default()
                                },
                                BackgroundColor(if matches!(kind, ActionButtonKind::Disabled) {
                                    Color::srgba(0.13, 0.14, 0.18, 0.72)
                                } else {
                                    Color::srgba(0.09, 0.15, 0.30, 0.92)
                                }),
                                BorderColor::all(ACCENT_BORDER_BLUE),
                            ))
                            .with_children(|b| {
                                b.spawn((
                                    Text::new(title),
                                    TextFont {
                                        font_size: FontSize::Px(FONT_BODY),
                                        ..default()
                                    },
                                    TextColor(TEXT_PRIMARY),
                                ));
                                b.spawn((
                                    Text::new(sub),
                                    TextFont {
                                        font_size: FontSize::Px(10.5),
                                        ..default()
                                    },
                                    TextColor(TEXT_SECONDARY),
                                ));
                            });
                        };

                    spawn_section_header(card, "LAN MULTIPLAYER (LOCAL NETWORK)");
                    for idx in 0..3 {
                        spawn_group_btn(card, idx, idx == 0);
                    }
                    spawn_section_header(
                        card,
                        "INTERNET MULTIPLAYER (EXPERIMENTAL — INVITE / REPLY)",
                    );
                    for idx in 3..6 {
                        spawn_group_btn(card, idx, idx == 3);
                    }
                    spawn_section_header(card, "SUPPORT");
                    for idx in 6..9 {
                        spawn_group_btn(card, idx, false);
                    }
                });

                spawn_tooltip_footer(
                    col,
                    "W/S or Up/Down: Select | Enter / Click: Open | Esc: Main Menu",
                );
            });
        });
}

#[allow(clippy::type_complexity)]
pub fn update_multiplayer_menu(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut mp_ui: ResMut<MultiplayerUiState>,
    audio: AudioFeedbackParam,
    mut next_state: ResMut<NextState<AppState>>,
    mut btn_q: Query<(
        Ref<Hovered>,
        Option<Ref<Pressed>>,
        &MultiplayerMenuBtn,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        play_ui_sfx(
            &mut commands,
            &audio.audio_cfg,
            audio.audio_handles.as_deref(),
            "menu_select",
        );
        next_state.set(AppState::MainMenu);
        return;
    }

    let total = MULTIPLAYER_MENU_ITEMS.len();
    if keys.just_pressed(KeyCode::KeyW) || keys.just_pressed(KeyCode::ArrowUp) {
        mp_ui.menu_index = step_wrap(mp_ui.menu_index, total, -1);
        play_ui_sfx(
            &mut commands,
            &audio.audio_cfg,
            audio.audio_handles.as_deref(),
            "menu_select",
        );
    } else if keys.just_pressed(KeyCode::KeyS) || keys.just_pressed(KeyCode::ArrowDown) {
        mp_ui.menu_index = step_wrap(mp_ui.menu_index, total, 1);
        play_ui_sfx(
            &mut commands,
            &audio.audio_cfg,
            audio.audio_handles.as_deref(),
            "menu_select",
        );
    }

    let mut activate = if keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::KeyJ)
        || keys.just_pressed(KeyCode::Space)
    {
        Some(mp_ui.menu_index)
    } else {
        None
    };

    for (hovered, pressed, btn, mut bg, mut border) in &mut btn_q {
        let is_hovered = hovered.get();
        if was_pressed(pressed) {
            mp_ui.menu_index = btn.index;
            activate = Some(btn.index);
        } else if hover_newly_entered(hovered) && !btn.disabled && mp_ui.menu_index != btn.index {
            mp_ui.menu_index = btn.index;
            play_ui_sfx(
                &mut commands,
                &audio.audio_cfg,
                audio.audio_handles.as_deref(),
                "menu_select",
            );
        }
        let sel = mp_ui.menu_index == btn.index;
        let role = if btn.disabled {
            MenuButtonRole::Disabled
        } else if btn.index == 0 || btn.index == 3 {
            MenuButtonRole::Primary
        } else {
            MenuButtonRole::Standard
        };
        apply_button_style(&mut bg, &mut border, role, sel, is_hovered);
    }

    if let Some(idx) = activate {
        match idx {
            0 => {
                play_ui_sfx(
                    &mut commands,
                    &audio.audio_cfg,
                    audio.audio_handles.as_deref(),
                    "menu_enter",
                );
                next_state.set(AppState::HostRoom);
            }
            1 => {
                play_ui_sfx(
                    &mut commands,
                    &audio.audio_cfg,
                    audio.audio_handles.as_deref(),
                    "menu_enter",
                );
                next_state.set(AppState::JoinRoom);
            }
            2 => {
                play_ui_sfx(
                    &mut commands,
                    &audio.audio_cfg,
                    audio.audio_handles.as_deref(),
                    "menu_enter",
                );
                next_state.set(AppState::DiscoverRooms);
            }
            3 => {
                play_ui_sfx(
                    &mut commands,
                    &audio.audio_cfg,
                    audio.audio_handles.as_deref(),
                    "menu_enter",
                );
                next_state.set(AppState::CreateInternetRoom);
            }
            4 => {
                play_ui_sfx(
                    &mut commands,
                    &audio.audio_cfg,
                    audio.audio_handles.as_deref(),
                    "menu_enter",
                );
                next_state.set(AppState::JoinInternetRoom);
            }
            5 => {
                play_ui_sfx(
                    &mut commands,
                    &audio.audio_cfg,
                    audio.audio_handles.as_deref(),
                    "menu_enter",
                );
                next_state.set(AppState::InternetP2pMenu);
            }
            6 => {
                play_ui_sfx(
                    &mut commands,
                    &audio.audio_cfg,
                    audio.audio_handles.as_deref(),
                    "menu_enter",
                );
                mp_ui.return_from_net_settings = AppState::MultiplayerMenu;
                next_state.set(AppState::NetworkSettings);
            }
            7 => {
                play_ui_sfx(
                    &mut commands,
                    &audio.audio_cfg,
                    audio.audio_handles.as_deref(),
                    "menu_enter",
                );
                mp_ui.return_from_diagnostics = AppState::MultiplayerMenu;
                next_state.set(AppState::ConnectionDiagnostics);
            }
            8 => {
                play_ui_sfx(
                    &mut commands,
                    &audio.audio_cfg,
                    audio.audio_handles.as_deref(),
                    "menu_select",
                );
                next_state.set(AppState::MainMenu);
            }
            _ => {}
        }
    }
}

// ---------- 2. Host LAN Room Screen ----------

#[derive(Component)]
pub struct HostBtn(pub usize);

#[derive(Component)]
pub struct HostSummaryText;

#[derive(Component)]
pub struct HostStatusText;

pub fn setup_host_room(
    mut commands: Commands,
    mut mp_ui: ResMut<MultiplayerUiState>,
    settings: Res<SettingsConfig>,
    mut text_focus: Option<ResMut<UiTextFocus>>,
) {
    if let Some(ref mut tf) = text_focus {
        tf.active = true;
    }
    mp_ui.refresh_interfaces();
    mp_ui.host_port = settings.network.default_lan_port.to_string();
    mp_ui.host_input_delay = settings.network.input_delay;
    mp_ui.host_max_prediction = settings.network.max_prediction_window;
    mp_ui.host_status = None;

    commands
        .spawn((
            screen_root_bundle(AppState::HostRoom),
            BackgroundColor(BG_SCREEN),
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(6.0),
                ..default()
            })
            .with_children(|col| {
                col.spawn((
                    Text::new("HOST LAN ROOM"),
                    TextFont {
                        font_size: FontSize::Px(21.0),
                        ..default()
                    },
                    TextColor(ACCENT_GOLD),
                ));

                spawn_panel_card(col, 660.0, ACCENT_BORDER_BLUE, 12.0, 5.0).with_children(|card| {
                    card.spawn((
                        HostSummaryText,
                        Text::new("Loading host room parameters..."),
                        TextFont {
                            font_size: FontSize::Px(12.5),
                            ..default()
                        },
                        TextColor(TEXT_PRIMARY),
                    ));

                    let actions = [
                        (0usize, "FOCUS: ROOM NAME (Type letters/digits/space)"),
                        (1, "FOCUS: LISTEN PORT (Type port 1024-65535)"),
                        (2, "TOGGLE BIND ADDRESS (0.0.0.0 vs 127.0.0.1)"),
                        (3, "CYCLE INPUT DELAY (0 / 2 / 4 frames)"),
                        (4, "CYCLE MAX PREDICTION WINDOW (4 / 6 / 8)"),
                        (5, "TOGGLE LAN DISCOVERY ADVERTISE (ON / OFF)"),
                        (6, "COPY SHARE ADDRESS TO CLIPBOARD"),
                        (9, "REFRESH LOCAL NETWORK INTERFACES"),
                        (7, "CREATE ROOM & WAIT FOR GUEST"),
                        (8, "BACK"),
                    ];
                    for (id, label) in actions {
                        card.spawn((
                            Button,
                            Hovered::default(),
                            HostBtn(id),
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                ..default()
                            },
                            BackgroundColor(if id == 7 {
                                Color::srgba(0.16, 0.45, 0.18, 0.94)
                            } else {
                                Color::srgba(0.09, 0.15, 0.29, 0.90)
                            }),
                            BorderColor::all(ACCENT_BORDER_BLUE),
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(label),
                                TextFont {
                                    font_size: FontSize::Px(12.5),
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));
                        });
                    }

                    card.spawn((
                        HostStatusText,
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(12.0),
                            ..default()
                        },
                        TextColor(ACCENT_GOLD),
                    ));
                });
            });
        });
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update_host_room(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut mp_ui: ResMut<MultiplayerUiState>,
    settings: Res<SettingsConfig>,
    audio: AudioFeedbackParam,
    regs: RegistriesSnapshotParam,
    mut lobby_res: ResMut<LobbyRuntimeResource>,
    mut text_focus: Option<ResMut<UiTextFocus>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut btn_q: Query<(
        Ref<Hovered>,
        Option<Ref<Pressed>>,
        &HostBtn,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut summary_q: Query<&mut Text, (With<HostSummaryText>, Without<HostStatusText>)>,
    mut status_q: Query<&mut Text, (With<HostStatusText>, Without<HostSummaryText>)>,
) {
    if let Some(ref mut tf) = text_focus {
        tf.active = true;
    }
    if keys.just_pressed(KeyCode::Escape) {
        if let Some(ref mut tf) = text_focus {
            tf.active = false;
        }
        next_state.set(AppState::MultiplayerMenu);
        return;
    }

    // Typing into focused Host field
    match mp_ui.host_focus {
        HostFieldFocus::RoomName => {
            apply_keys_to_field(&keys, &mut mp_ui.room_name, 28, false, false);
        }
        HostFieldFocus::Port => {
            apply_keys_to_field(&keys, &mut mp_ui.host_port, 5, false, true);
        }
    }
    if keys.just_pressed(KeyCode::Tab) {
        mp_ui.host_focus = match mp_ui.host_focus {
            HostFieldFocus::RoomName => HostFieldFocus::Port,
            HostFieldFocus::Port => HostFieldFocus::RoomName,
        };
    }

    let mut clicked: Option<usize> = None;
    if keys.just_pressed(KeyCode::Enter) {
        clicked = Some(7);
    }
    for (hovered, pressed, btn, mut bg, mut border) in &mut btn_q {
        if pressed.as_ref().is_some_and(Ref::is_added) {
            clicked = Some(btn.0);
        }
        let focused = (btn.0 == 0 && mp_ui.host_focus == HostFieldFocus::RoomName)
            || (btn.0 == 1 && mp_ui.host_focus == HostFieldFocus::Port);
        *bg = BackgroundColor(if btn.0 == 7 {
            if hovered.get() {
                Color::srgba(0.24, 0.62, 0.26, 0.98)
            } else {
                Color::srgba(0.15, 0.45, 0.18, 0.94)
            }
        } else if focused {
            Color::srgba(0.72, 0.38, 0.08, 0.95)
        } else if hovered.get() {
            Color::srgba(0.18, 0.30, 0.52, 0.95)
        } else {
            Color::srgba(0.09, 0.15, 0.29, 0.90)
        });
        *border = BorderColor::all(if focused || hovered.get() {
            Color::srgb(1.0, 0.85, 0.25)
        } else {
            Color::srgb(0.28, 0.50, 0.85)
        });
    }

    if let Some(action) = clicked {
        match action {
            0 => mp_ui.host_focus = HostFieldFocus::RoomName,
            1 => mp_ui.host_focus = HostFieldFocus::Port,
            2 => {
                mp_ui.bind_mode = mp_ui.bind_mode.toggle();
                mp_ui.host_status = None;
            }
            3 => {
                mp_ui.host_input_delay = match mp_ui.host_input_delay {
                    0 => 2,
                    2 => 4,
                    _ => 0,
                };
            }
            4 => {
                mp_ui.host_max_prediction = match mp_ui.host_max_prediction {
                    4 => 6,
                    6 => 8,
                    _ => 4,
                };
            }
            5 => mp_ui.advertise_discovery = !mp_ui.advertise_discovery,
            6 => {
                let port_num = mp_ui.host_port.parse::<u16>().unwrap_or(DEFAULT_LAN_PORT);
                let (share_addr, _) =
                    format_connect_hint(mp_ui.bind_mode, mp_ui.detected_lan_ip, port_num);
                match write_clipboard_text(&share_addr) {
                    Ok(()) => {
                        mp_ui.host_status =
                            Some((format!("Copied share address: {share_addr}"), false));
                    }
                    Err(msg) => {
                        mp_ui.host_status = Some((msg, false));
                    }
                }
            }
            7 => {
                match validate_host_room_form(
                    &mp_ui.room_name,
                    &mp_ui.host_port,
                    mp_ui.bind_mode,
                    mp_ui.host_input_delay,
                    mp_ui.host_max_prediction,
                ) {
                    Ok(form) => match LanUdpSocket::bind_str(&form.bind_addr) {
                        Ok(sock) => {
                            play_ui_sfx(
                                &mut commands,
                                &audio.audio_cfg,
                                audio.audio_handles.as_deref(),
                                "menu_confirm",
                            );
                            let p1_def = regs
                                .chars
                                .as_ref()
                                .and_then(|c| {
                                    c.0.variants
                                        .iter()
                                        .find(|v| v.character.id == "ichigo")
                                        .or_else(|| c.0.variants.first())
                                        .map(|v| v.character.id.clone())
                                })
                                .unwrap_or_else(|| "ichigo".to_string());
                            let p2_def = regs
                                .chars
                                .as_ref()
                                .and_then(|c| {
                                    c.0.variants
                                        .iter()
                                        .find(|v| v.character.id == "naruto")
                                        .or_else(|| c.0.variants.last())
                                        .map(|v| v.character.id.clone())
                                })
                                .unwrap_or_else(|| "naruto".to_string());
                            let st_def = regs
                                .stages
                                .as_ref()
                                .and_then(|s| s.0.stages.first().map(|x| x.stage.id.clone()))
                                .unwrap_or_else(|| "shuangji".to_string());
                            let a1_def = regs
                                .assists
                                .as_ref()
                                .and_then(|a| a.0.assists.first().map(|x| x.assist.id.clone()));
                            let a2_def = regs.assists.as_ref().and_then(|a| {
                                a.0.assists
                                    .get(1)
                                    .or(a.0.assists.first())
                                    .map(|x| x.assist.id.clone())
                            });

                            let timeout =
                                Duration::from_millis(settings.network.connection_timeout_ms);
                            lobby_res.0 = Some(LanLobbyRuntime::host_new(
                                sock,
                                allocate_room_id(),
                                form.room_name,
                                form.input_delay,
                                form.max_prediction_window,
                                mp_ui.advertise_discovery,
                                timeout,
                                p1_def,
                                p2_def,
                                st_def,
                                a1_def,
                                a2_def,
                            ));
                            mp_ui.host_status = None;
                            next_state.set(AppState::RoomLobby);
                            return;
                        }
                        Err(e) => {
                            mp_ui.host_status =
                                Some((format!("Failed to bind UDP {}: {e}", form.bind_addr), true));
                        }
                    },
                    Err(e) => {
                        mp_ui.host_status = Some((e, true));
                    }
                }
            }
            8 => {
                next_state.set(AppState::MultiplayerMenu);
                return;
            }
            9 => {
                mp_ui.refresh_interfaces();
                mp_ui.host_status =
                    Some(("Refreshed local IPv4 network interfaces.".into(), false));
            }
            _ => {}
        }
    }

    let port_num = mp_ui.host_port.parse::<u16>().unwrap_or(DEFAULT_LAN_PORT);
    let (share_addr, hint) = format_connect_hint(mp_ui.bind_mode, mp_ui.detected_lan_ip, port_num);
    let lan_disp = mp_ui
        .detected_lan_ip
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "None (Loopback only)".to_string());
    let all_ifaces: Vec<String> = mp_ui
        .detected_interfaces
        .iter()
        .take(5)
        .map(|c| format!("{}[{}]={}", c.name, c.kind.label(), c.ip))
        .collect();
    let warn_line = mp_ui
        .adapter_warnings
        .first()
        .map(|w| format!("\nWarning: {w}"))
        .unwrap_or_default();
    let focus_name = if mp_ui.host_focus == HostFieldFocus::RoomName {
        "<EDITING>"
    } else {
        ""
    };
    let focus_port = if mp_ui.host_focus == HostFieldFocus::Port {
        "<EDITING>"
    } else {
        ""
    };

    for mut t in &mut summary_q {
        **t = format!(
            "Room Name: [{}] {focus_name}\nListen Port: [{}] {focus_port}  |  Bind Mode: {}\nPreferred LAN IPv4: {}  |  Share Address: {}\nAdapters: {}{}\nNote: {} (Allow UDP {port_num} on LAN firewall; disable Wi-Fi client isolation if blocked)\nInput Delay: {} frames  |  Max Prediction: {} frames  |  LAN Advertise: {}",
            mp_ui.room_name,
            mp_ui.host_port,
            mp_ui.bind_mode.label(),
            lan_disp,
            share_addr,
            all_ifaces.join(" | "),
            warn_line,
            hint,
            mp_ui.host_input_delay,
            mp_ui.host_max_prediction,
            if mp_ui.advertise_discovery { "ON" } else { "OFF" },
        );
    }

    for mut t in &mut status_q {
        **t = mp_ui
            .host_status
            .as_ref()
            .map(|(m, _)| m.clone())
            .unwrap_or_default();
    }
}

// ---------- 3. Join LAN Room Screen ----------

#[derive(Component)]
pub struct JoinBtn(pub usize);

#[derive(Component)]
pub struct JoinSummaryText;

#[derive(Component)]
pub struct JoinStatusText;

pub fn setup_join_room(
    mut commands: Commands,
    mut mp_ui: ResMut<MultiplayerUiState>,
    settings: Res<SettingsConfig>,
    mut lobby_res: ResMut<LobbyRuntimeResource>,
    mut text_focus: Option<ResMut<UiTextFocus>>,
) {
    if let Some(ref mut tf) = text_focus {
        tf.active = true;
    }
    // Drop any leftover closed socket
    lobby_res.0 = None;
    mp_ui.join_port = settings.network.default_lan_port.to_string();
    mp_ui.join_status = None;

    commands
        .spawn((
            screen_root_bundle(AppState::JoinRoom),
            BackgroundColor(BG_SCREEN),
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                padding: UiRect::all(Val::Px(14.0)),
                row_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|col| {
                col.spawn((
                    Text::new("JOIN LAN ROOM"),
                    TextFont {
                        font_size: FontSize::Px(21.0),
                        ..default()
                    },
                    TextColor(ACCENT_GOLD),
                ));

                spawn_panel_card(col, 660.0, ACCENT_BORDER_BLUE, 12.0, 6.0).with_children(|card| {
                    card.spawn((
                        JoinSummaryText,
                        Text::new("Configure target Host IPv4 and Port..."),
                        TextFont {
                            font_size: FontSize::Px(13.0),
                            ..default()
                        },
                        TextColor(TEXT_PRIMARY),
                    ));

                    let actions = [
                        (
                            0usize,
                            "FOCUS: HOST IPv4 (Type e.g. 192.168.1.42 or 127.0.0.1)",
                        ),
                        (1, "FOCUS: HOST PORT (Type e.g. 7000)"),
                        (2, "FOCUS: LOCAL BIND PORT (0 = Auto Ephemeral Port)"),
                        (3, "PASTE IP[:PORT] FROM CLIPBOARD (or Ctrl+V)"),
                        (4, "FILL SAME-PC LOCALHOST (127.0.0.1)"),
                        (5, "CONNECT / CANCEL CONNECTION"),
                        (6, "BACK"),
                    ];
                    for (id, label) in actions {
                        card.spawn((
                            Button,
                            Hovered::default(),
                            JoinBtn(id),
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                ..default()
                            },
                            BackgroundColor(if id == 5 {
                                Color::srgba(0.16, 0.45, 0.18, 0.94)
                            } else {
                                Color::srgba(0.09, 0.15, 0.29, 0.90)
                            }),
                            BorderColor::all(ACCENT_BORDER_BLUE),
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(label),
                                TextFont {
                                    font_size: FontSize::Px(13.0),
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));
                        });
                    }

                    card.spawn((
                        JoinStatusText,
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(12.5),
                            ..default()
                        },
                        TextColor(ACCENT_GOLD),
                    ));
                });
            });
        });
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update_join_room(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut mp_ui: ResMut<MultiplayerUiState>,
    settings: Res<SettingsConfig>,
    audio: AudioFeedbackParam,
    regs: RegistriesSnapshotParam,
    mut lobby_res: ResMut<LobbyRuntimeResource>,
    mut text_focus: Option<ResMut<UiTextFocus>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut btn_q: Query<(
        Ref<Hovered>,
        Option<Ref<Pressed>>,
        &JoinBtn,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut summary_q: Query<&mut Text, (With<JoinSummaryText>, Without<JoinStatusText>)>,
    mut status_q: Query<&mut Text, (With<JoinStatusText>, Without<JoinSummaryText>)>,
) {
    let is_connecting = lobby_res
        .0
        .as_ref()
        .is_some_and(|l| matches!(l.phase, LobbyPhase::ConnectingJoin));
    if let Some(ref mut tf) = text_focus {
        tf.active = !is_connecting;
    }

    if keys.just_pressed(KeyCode::Escape) {
        if is_connecting {
            lobby_res.0 = None;
            mp_ui.join_status = Some(("Connection cancelled.".to_string(), false));
        } else {
            if let Some(ref mut tf) = text_focus {
                tf.active = false;
            }
            lobby_res.0 = None;
            next_state.set(AppState::MultiplayerMenu);
        }
        return;
    }

    // Poll active outgoing join connection!
    if is_connecting {
        if let (Some(ref mut lobby), Some(cat), Some(cr), Some(sr), Some(ar)) = (
            lobby_res.0.as_mut(),
            regs.catalog.as_ref(),
            regs.chars.as_ref(),
            regs.stages.as_ref(),
            regs.assists.as_ref(),
        ) {
            for ev in lobby.poll(&cat.char_summaries, &cr.0, &sr.0, &ar.0) {
                match ev {
                    LobbyEvent::GuestJoined(_) => {
                        play_ui_sfx(
                            &mut commands,
                            &audio.audio_cfg,
                            audio.audio_handles.as_deref(),
                            "menu_confirm",
                        );
                        next_state.set(AppState::RoomLobby);
                        return;
                    }
                    LobbyEvent::Rejected(reason) | LobbyEvent::PeerDisconnected(reason) => {
                        mp_ui.join_status = Some((reason, true));
                        lobby_res.0 = None;
                        break;
                    }
                    _ => {}
                }
            }
        }
    } else {
        // Ctrl+V clipboard paste shortcut
        let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
        if ctrl && keys.just_pressed(KeyCode::KeyV) {
            match read_clipboard_text() {
                Ok(raw) => match parse_ipv4_port_paste(&raw) {
                    Some((ip, opt_port)) => {
                        mp_ui.join_ip = ip;
                        if let Some(p) = opt_port {
                            mp_ui.join_port = p;
                        }
                        mp_ui.join_status =
                            Some(("Pasted endpoint from clipboard.".to_string(), false));
                    }
                    None => {
                        mp_ui.join_status = Some((
                            format!("Clipboard text '{raw}' is not a valid IPv4 or IPv4:Port"),
                            true,
                        ));
                    }
                },
                Err(e) => mp_ui.join_status = Some((e, true)),
            }
        } else {
            match mp_ui.join_focus {
                JoinFieldFocus::HostIp => {
                    apply_keys_to_field(&keys, &mut mp_ui.join_ip, 15, true, false);
                }
                JoinFieldFocus::HostPort => {
                    apply_keys_to_field(&keys, &mut mp_ui.join_port, 5, false, true);
                }
                JoinFieldFocus::LocalBindPort => {
                    apply_keys_to_field(&keys, &mut mp_ui.local_bind_port, 5, false, true);
                }
            }
        }

        if keys.just_pressed(KeyCode::Tab) {
            mp_ui.join_focus = match mp_ui.join_focus {
                JoinFieldFocus::HostIp => JoinFieldFocus::HostPort,
                JoinFieldFocus::HostPort => JoinFieldFocus::LocalBindPort,
                JoinFieldFocus::LocalBindPort => JoinFieldFocus::HostIp,
            };
        }
    }

    let mut clicked = if keys.just_pressed(KeyCode::Enter) {
        Some(5)
    } else {
        None
    };

    for (hovered, pressed, btn, mut bg, mut border) in &mut btn_q {
        if pressed.as_ref().is_some_and(Ref::is_added) {
            clicked = Some(btn.0);
        }
        let focused = (btn.0 == 0 && mp_ui.join_focus == JoinFieldFocus::HostIp)
            || (btn.0 == 1 && mp_ui.join_focus == JoinFieldFocus::HostPort)
            || (btn.0 == 2 && mp_ui.join_focus == JoinFieldFocus::LocalBindPort);
        *bg = BackgroundColor(if btn.0 == 5 {
            if is_connecting {
                Color::srgba(0.62, 0.16, 0.16, 0.95)
            } else if hovered.get() {
                Color::srgba(0.24, 0.62, 0.26, 0.98)
            } else {
                Color::srgba(0.15, 0.45, 0.18, 0.94)
            }
        } else if focused {
            Color::srgba(0.72, 0.38, 0.08, 0.95)
        } else if hovered.get() {
            Color::srgba(0.18, 0.30, 0.52, 0.95)
        } else {
            Color::srgba(0.09, 0.15, 0.29, 0.90)
        });
        *border = BorderColor::all(if focused || hovered.get() {
            Color::srgb(1.0, 0.85, 0.25)
        } else {
            Color::srgb(0.28, 0.50, 0.85)
        });
    }

    if let Some(action) = clicked {
        match action {
            0 if !is_connecting => mp_ui.join_focus = JoinFieldFocus::HostIp,
            1 if !is_connecting => mp_ui.join_focus = JoinFieldFocus::HostPort,
            2 if !is_connecting => mp_ui.join_focus = JoinFieldFocus::LocalBindPort,
            3 if !is_connecting => match read_clipboard_text() {
                Ok(raw) => match parse_ipv4_port_paste(&raw) {
                    Some((ip, opt_port)) => {
                        mp_ui.join_ip = ip;
                        if let Some(p) = opt_port {
                            mp_ui.join_port = p;
                        }
                        mp_ui.join_status =
                            Some(("Pasted IP/port from clipboard.".to_string(), false));
                    }
                    None => {
                        mp_ui.join_status = Some((
                            format!("Clipboard text '{raw}' is not valid IPv4 or IPv4:Port"),
                            true,
                        ));
                    }
                },
                Err(e) => mp_ui.join_status = Some((e, true)),
            },
            4 if !is_connecting => {
                mp_ui.join_ip = "127.0.0.1".to_string();
                mp_ui.join_status =
                    Some(("Target IP set to 127.0.0.1 (same-PC test).".into(), false));
            }
            5 => {
                if is_connecting {
                    lobby_res.0 = None;
                    mp_ui.join_status = Some(("Connection cancelled by user.".to_string(), false));
                } else {
                    match validate_join_room_form(
                        &mp_ui.join_ip,
                        &mp_ui.join_port,
                        &mp_ui.local_bind_port,
                    ) {
                        Ok(form) => match LanUdpSocket::bind_str(&form.bind_addr) {
                            Ok(sock) => {
                                let timeout =
                                    Duration::from_millis(settings.network.connection_timeout_ms);
                                lobby_res.0 = Some(LanLobbyRuntime::guest_connecting(
                                    sock,
                                    form.host_addr,
                                    timeout,
                                ));
                                mp_ui.join_status = Some((
                                    format!(
                                        "Connecting to Host {} (timeout {:.0}s) — click again or Esc to cancel...",
                                        form.host_addr,
                                        timeout.as_secs_f32()
                                    ),
                                    false,
                                ));
                            }
                            Err(e) => {
                                mp_ui.join_status = Some((
                                    format!("Failed to bind local UDP {}: {e}", form.bind_addr),
                                    true,
                                ));
                            }
                        },
                        Err(e) => mp_ui.join_status = Some((e, true)),
                    }
                }
            }
            6 => {
                lobby_res.0 = None;
                next_state.set(AppState::MultiplayerMenu);
                return;
            }
            _ => {}
        }
    }

    let f_ip = if mp_ui.join_focus == JoinFieldFocus::HostIp {
        "<EDITING>"
    } else {
        ""
    };
    let f_port = if mp_ui.join_focus == JoinFieldFocus::HostPort {
        "<EDITING>"
    } else {
        ""
    };
    let f_local = if mp_ui.join_focus == JoinFieldFocus::LocalBindPort {
        "<EDITING>"
    } else {
        ""
    };

    for mut t in &mut summary_q {
        **t = format!(
            "Target Host IPv4: [{}] {f_ip}\nTarget Host Port: [{}] {f_port}\nLocal UDP Bind Port: [{}] {f_local} (0 = OS auto port)\nDetected Local LAN IPv4: {}",
            mp_ui.join_ip,
            mp_ui.join_port,
            mp_ui.local_bind_port,
            mp_ui
                .detected_lan_ip
                .map(|ip| ip.to_string())
                .unwrap_or_else(|| "None".to_string()),
        );
    }

    for mut t in &mut status_q {
        if let Some(ref lobby) = lobby_res.0 {
            if matches!(lobby.phase, LobbyPhase::ConnectingJoin) {
                **t = format!(
                    "{} ({:.1}s elapsed)",
                    lobby.status_banner,
                    lobby.elapsed_since_created().as_secs_f32()
                );
                continue;
            }
        }
        **t = mp_ui
            .join_status
            .as_ref()
            .map(|(m, _)| m.clone())
            .unwrap_or_default();
    }
}

// ---------- 4. Room Lobby Screen (Synchronized Selection, Ready System, Start Handshake) ----------

#[derive(Component)]
pub struct LobbyHeaderText;

#[derive(Component)]
pub struct LobbyP1CardText;

#[derive(Component)]
pub struct LobbyP2CardText;

#[derive(Component)]
pub struct LobbyStageRulesText;

#[derive(Component)]
pub struct LobbyBannerText;

#[derive(Component)]
pub struct LobbyPortraitImg(pub usize);

#[derive(Component)]
pub struct LobbyStageThumbImg;

#[derive(Component)]
pub struct LobbyNetQualityText;

#[derive(Component)]
pub struct LobbyReadyPill(pub usize);

#[derive(Component)]
pub struct LobbyBtn {
    pub id: usize,
    pub disabled: bool,
}

#[derive(Resource, Default)]
pub struct LobbyUiRenderCache {
    pub last_p1_id: String,
    pub last_p2_id: String,
    pub last_stage_id: String,
    pub guest_random_nonce: u64,
}

fn cycle_character_id(
    summaries: &[crate::character::CharacterMetadataSummary],
    current_id: &str,
    delta: isize,
) -> String {
    if summaries.is_empty() {
        return current_id.to_string();
    }
    let idx = summaries
        .iter()
        .position(|s| s.id == current_id)
        .unwrap_or(0);
    let len = summaries.len() as isize;
    let next = ((idx as isize + delta).rem_euclid(len)) as usize;
    summaries[next].id.clone()
}

fn cycle_assist_id(
    assists: &crate::assist::AssistRegistry,
    current_id: Option<&str>,
) -> Option<String> {
    if assists.assists.is_empty() {
        return None;
    }
    match current_id {
        None => Some(assists.assists[0].assist.id.clone()),
        Some(cid) => {
            let pos = assists
                .assists
                .iter()
                .position(|a| a.assist.id == cid)
                .unwrap_or(0);
            if pos + 1 >= assists.assists.len() {
                None
            } else {
                Some(assists.assists[pos + 1].assist.id.clone())
            }
        }
    }
}

fn cycle_stage_selection(
    stages: &crate::stage::StageRegistry,
    current_id: &str,
    currently_random: bool,
) -> (String, bool) {
    if stages.stages.is_empty() {
        return (current_id.to_string(), false);
    }
    if currently_random {
        return (stages.stages[0].stage.id.clone(), false);
    }
    let pos = stages
        .stages
        .iter()
        .position(|s| s.stage.id == current_id)
        .unwrap_or(0);
    if pos + 1 >= stages.stages.len() {
        (stages.stages[0].stage.id.clone(), true)
    } else {
        (stages.stages[pos + 1].stage.id.clone(), false)
    }
}

fn spawn_lobby_action_btn(
    parent: &mut ChildSpawnerCommands,
    id: usize,
    label: &str,
    disabled: bool,
) {
    parent
        .spawn((
            Button,
            Hovered::default(),
            LobbyBtn { id, disabled },
            Node {
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                border: UiRect::all(Val::Px(2.0)),
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(if disabled {
                Color::srgba(0.14, 0.14, 0.18, 0.72)
            } else {
                Color::srgba(0.09, 0.15, 0.30, 0.92)
            }),
            BorderColor::all(Color::srgb(0.28, 0.50, 0.85)),
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(if disabled {
                    Color::srgb(0.55, 0.55, 0.62)
                } else {
                    Color::WHITE
                }),
            ));
        });
}

pub fn setup_room_lobby(
    mut commands: Commands,
    lobby_res: Res<LobbyRuntimeResource>,
    mp_ui: Res<MultiplayerUiState>,
    mut text_focus: Option<ResMut<UiTextFocus>>,
) {
    if let Some(ref mut tf) = text_focus {
        tf.active = false;
    }
    commands.insert_resource(LobbyUiRenderCache {
        last_p1_id: String::new(),
        last_p2_id: String::new(),
        last_stage_id: String::new(),
        guest_random_nonce: 0x5A17_0001,
    });

    let Some(lobby) = lobby_res.0.as_ref() else {
        commands
            .spawn((
                screen_root_bundle(AppState::RoomLobby),
                BackgroundColor(BG_SCREEN),
            ))
            .with_children(|root| {
                root.spawn((
                    Text::new("No active room. Press Esc to return."),
                    TextFont {
                        font_size: FontSize::Px(20.0),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
            });
        return;
    };

    let is_host = lobby.role == LanPlayerRole::Host;
    let is_encrypted = lobby.is_encrypted_transport();
    let transport_label = lobby.transport_label.clone();
    let role_badge = if is_host {
        "ROLE: HOST (PLAYER 1)"
    } else {
        "ROLE: GUEST (PLAYER 2)"
    };
    let port_num = lobby
        .socket_local_addr()
        .map(|a| a.port())
        .unwrap_or(DEFAULT_LAN_PORT);
    let (share_addr, _) = format_connect_hint(mp_ui.bind_mode, mp_ui.detected_lan_ip, port_num);

    commands
        .spawn((
            screen_root_bundle(AppState::RoomLobby),
            BackgroundColor(BG_SCREEN),
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|col| {
                // Header strip: Room Name + Role + Connection Type + Live Network Quality Indicator
                col.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(3.0),
                        ..default()
                    },
                    BackgroundColor(BG_PANEL),
                    BorderColor::all(ACCENT_GOLD),
                ))
                .with_children(|hdr| {
                    hdr.spawn(Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|top_row| {
                        top_row.spawn((
                            LobbyHeaderText,
                            Text::new(if is_encrypted {
                                format!("ROOM: {}  |  {role_badge}  |  {transport_label}", lobby.state.room_name)
                            } else {
                                format!(
                                    "ROOM: {}  |  {role_badge}  |  {transport_label}  |  Share: {share_addr}",
                                    lobby.state.room_name
                                )
                            }),
                            TextFont {
                                font_size: FontSize::Px(14.0),
                                ..default()
                            },
                            TextColor(ACCENT_GOLD),
                        ));
                        if is_host && !is_encrypted {
                            spawn_lobby_action_btn(top_row, 12, "COPY SHARE IP", false);
                        }
                    });
                    hdr.spawn((
                        LobbyNetQualityText,
                        Text::new("Network: Measuring..."),
                        TextFont {
                            font_size: FontSize::Px(11.5),
                            ..default()
                        },
                        TextColor(ACCENT_CYAN),
                    ));
                });

                // Center two-column fighting-game P1 vs P2 cards
                col.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    column_gap: Val::Px(10.0),
                    ..default()
                })
                .with_children(|row| {
                    // P1 Host card
                    row.spawn((
                        Node {
                            width: Val::Percent(49.0),
                            flex_direction: FlexDirection::Column,
                            padding: UiRect::all(Val::Px(10.0)),
                            border: UiRect::all(Val::Px(2.0)),
                            row_gap: Val::Px(6.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.05, 0.09, 0.19, 0.94)),
                        BorderColor::all(ACCENT_CYAN),
                    ))
                    .with_children(|p1| {
                        p1.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(10.0),
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|top| {
                            top.spawn((
                                LobbyPortraitImg(0),
                                ImageNode::default(),
                                Node {
                                    width: Val::Px(88.0),
                                    height: Val::Px(74.0),
                                    ..default()
                                },
                            ));
                            top.spawn(Node {
                                flex_grow: 1.0,
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(4.0),
                                ..default()
                            })
                            .with_children(|info| {
                                info.spawn((
                                    LobbyP1CardText,
                                    Text::new("P1 (HOST)\nLoading..."),
                                    TextFont {
                                        font_size: FontSize::Px(13.0),
                                        ..default()
                                    },
                                    TextColor(Color::WHITE),
                                ));
                                info.spawn((
                                    LobbyReadyPill(0),
                                    Text::new("NOT READY"),
                                    TextFont {
                                        font_size: FontSize::Px(12.0),
                                        ..default()
                                    },
                                    TextColor(ACCENT_CRIMSON),
                                ));
                            });
                        });
                        p1.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(5.0),
                            row_gap: Val::Px(4.0),
                            ..default()
                        })
                        .with_children(|btns| {
                            spawn_lobby_action_btn(btns, 0, "P1 < CHAR", !is_host);
                            spawn_lobby_action_btn(btns, 1, "P1 CHAR >", !is_host);
                            spawn_lobby_action_btn(btns, 2, "P1 RANDOM", !is_host);
                            spawn_lobby_action_btn(btns, 3, "P1 ASSIST", !is_host);
                        });
                    });

                    // P2 Guest card
                    row.spawn((
                        Node {
                            width: Val::Percent(49.0),
                            flex_direction: FlexDirection::Column,
                            padding: UiRect::all(Val::Px(10.0)),
                            border: UiRect::all(Val::Px(2.0)),
                            row_gap: Val::Px(6.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.10, 0.06, 0.16, 0.94)),
                        BorderColor::all(ACCENT_CRIMSON),
                    ))
                    .with_children(|p2| {
                        p2.spawn(Node {
                            flex_direction: FlexDirection::RowReverse,
                            column_gap: Val::Px(10.0),
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|top| {
                            top.spawn((
                                LobbyPortraitImg(1),
                                ImageNode::default(),
                                Node {
                                    width: Val::Px(88.0),
                                    height: Val::Px(74.0),
                                    ..default()
                                },
                            ));
                            top.spawn(Node {
                                flex_grow: 1.0,
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(4.0),
                                ..default()
                            })
                            .with_children(|info| {
                                info.spawn((
                                    LobbyP2CardText,
                                    Text::new("P2 (GUEST)\nWaiting..."),
                                    TextFont {
                                        font_size: FontSize::Px(13.0),
                                        ..default()
                                    },
                                    TextColor(Color::WHITE),
                                ));
                                info.spawn((
                                    LobbyReadyPill(1),
                                    Text::new("NOT READY"),
                                    TextFont {
                                        font_size: FontSize::Px(12.0),
                                        ..default()
                                    },
                                    TextColor(ACCENT_CRIMSON),
                                ));
                            });
                        });
                        p2.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(5.0),
                            row_gap: Val::Px(4.0),
                            ..default()
                        })
                        .with_children(|btns| {
                            spawn_lobby_action_btn(btns, 4, "P2 < CHAR", is_host);
                            spawn_lobby_action_btn(btns, 5, "P2 CHAR >", is_host);
                            spawn_lobby_action_btn(btns, 6, "P2 RANDOM", is_host);
                            spawn_lobby_action_btn(btns, 7, "P2 ASSIST", is_host);
                        });
                    });
                });

                // Stage Preview + Match Rules & Action Bar
                col.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(10.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        row_gap: Val::Px(6.0),
                        ..default()
                    },
                    BackgroundColor(BG_PANEL),
                    BorderColor::all(ACCENT_BORDER_BLUE),
                ))
                .with_children(|mid| {
                    mid.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(12.0),
                        ..default()
                    })
                    .with_children(|st_row| {
                        st_row.spawn((
                            LobbyStageThumbImg,
                            ImageNode::default(),
                            Node {
                                width: Val::Px(112.0),
                                height: Val::Px(64.0),
                                ..default()
                            },
                        ));
                        st_row.spawn((
                            LobbyStageRulesText,
                            Text::new("Stage & Match Rules..."),
                            TextFont {
                                font_size: FontSize::Px(13.0),
                                ..default()
                            },
                            TextColor(TEXT_SECONDARY),
                        ));
                    });
                    mid.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(8.0),
                        row_gap: Val::Px(5.0),
                        ..default()
                    })
                    .with_children(|bar| {
                        spawn_lobby_action_btn(bar, 8, "STAGE (HOST) [V]", !is_host);
                        spawn_lobby_action_btn(bar, 9, "RULES (HOST)", !is_host);
                        spawn_lobby_action_btn(bar, 10, "TOGGLE READY [Space/R]", false);
                        if is_host {
                            spawn_lobby_action_btn(bar, 11, "START MATCH [Enter]", false);
                        }
                        spawn_lobby_action_btn(
                            bar,
                            13,
                            if is_host {
                                "CLOSE ROOM [Esc]"
                            } else {
                                "LEAVE ROOM [Esc]"
                            },
                            false,
                        );
                    });
                });

                col.spawn((
                    LobbyBannerText,
                    Text::new(lobby.status_banner.clone()),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(ACCENT_GOLD),
                ));
            });
        });
}

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct LobbyUiTextQueries<'w, 's> {
    pub hdr: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<LobbyHeaderText>,
            Without<LobbyP1CardText>,
            Without<LobbyP2CardText>,
            Without<LobbyStageRulesText>,
            Without<LobbyBannerText>,
            Without<LobbyNetQualityText>,
            Without<LobbyReadyPill>,
        ),
    >,
    pub net_q: Query<
        'w,
        's,
        (&'static mut Text, &'static mut TextColor),
        (
            With<LobbyNetQualityText>,
            Without<LobbyHeaderText>,
            Without<LobbyP1CardText>,
            Without<LobbyP2CardText>,
            Without<LobbyStageRulesText>,
            Without<LobbyBannerText>,
            Without<LobbyReadyPill>,
        ),
    >,
    pub ready_q: Query<
        'w,
        's,
        (
            &'static LobbyReadyPill,
            &'static mut Text,
            &'static mut TextColor,
        ),
        (
            Without<LobbyHeaderText>,
            Without<LobbyP1CardText>,
            Without<LobbyP2CardText>,
            Without<LobbyStageRulesText>,
            Without<LobbyBannerText>,
            Without<LobbyNetQualityText>,
        ),
    >,
    pub p1: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<LobbyP1CardText>,
            Without<LobbyHeaderText>,
            Without<LobbyP2CardText>,
            Without<LobbyStageRulesText>,
            Without<LobbyBannerText>,
            Without<LobbyNetQualityText>,
            Without<LobbyReadyPill>,
        ),
    >,
    pub p2: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<LobbyP2CardText>,
            Without<LobbyHeaderText>,
            Without<LobbyP1CardText>,
            Without<LobbyStageRulesText>,
            Without<LobbyBannerText>,
            Without<LobbyNetQualityText>,
            Without<LobbyReadyPill>,
        ),
    >,
    pub stage: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<LobbyStageRulesText>,
            Without<LobbyHeaderText>,
            Without<LobbyP1CardText>,
            Without<LobbyP2CardText>,
            Without<LobbyBannerText>,
            Without<LobbyNetQualityText>,
            Without<LobbyReadyPill>,
        ),
    >,
    pub banner: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<LobbyBannerText>,
            Without<LobbyHeaderText>,
            Without<LobbyP1CardText>,
            Without<LobbyP2CardText>,
            Without<LobbyStageRulesText>,
            Without<LobbyNetQualityText>,
            Without<LobbyReadyPill>,
        ),
    >,
    pub stage_thumb_q: Query<
        'w,
        's,
        &'static mut ImageNode,
        (With<LobbyStageThumbImg>, Without<LobbyPortraitImg>),
    >,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_room_lobby(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    regs: RegistriesSnapshotParam,
    audio: AudioFeedbackParam,
    mut mp_ui: ResMut<MultiplayerUiState>,
    mut lobby_res: ResMut<LobbyRuntimeResource>,
    mut render_cache: Option<ResMut<LobbyUiRenderCache>>,
    mut ui_assets: ResMut<UiAssetsResource>,
    asset_server: Res<AssetServer>,
    mut extras: RoomLobbyNetExtras,
    mut next_state: ResMut<NextState<AppState>>,
    mut btn_q: Query<(
        &Hovered,
        Option<Ref<Pressed>>,
        &LobbyBtn,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut portrait_q: Query<(&LobbyPortraitImg, &mut ImageNode), Without<LobbyStageThumbImg>>,
    mut texts: LobbyUiTextQueries,
) {
    if keys.just_pressed(KeyCode::Escape) {
        extras.beacon.0 = None;
        let is_enc = lobby_res
            .0
            .as_ref()
            .is_some_and(LanLobbyRuntime::is_encrypted_transport);
        if let Some(ref mut lobby) = lobby_res.0 {
            lobby.send_leave_notice("Left room");
        }
        lobby_res.0 = None;
        commands.remove_resource::<LanActiveRoomMeta>();
        commands.remove_resource::<ReclaimedInternetTransport>();
        next_state.set(if is_enc {
            AppState::InternetP2pMenu
        } else {
            AppState::MultiplayerMenu
        });
        return;
    }

    let Some(ref mut lobby) = lobby_res.0 else {
        extras.beacon.0 = None;
        return;
    };
    let (Some(cat), Some(cr), Some(sr), Some(ar)) = (
        regs.catalog.as_ref(),
        regs.chars.as_ref(),
        regs.stages.as_ref(),
        regs.assists.as_ref(),
    ) else {
        return;
    };

    // Host discovery beacon: ONLY active while waiting in RoomLobby with 1/2 players!
    if lobby.role == LanPlayerRole::Host
        && lobby.advertise_discovery
        && !lobby.state.guest_connected
        && matches!(lobby.phase, LobbyPhase::InLobby)
    {
        if extras.beacon.0.is_none() {
            if let Ok(b) = LanDiscoveryBeacon::bind(extras.settings.network.discovery_port) {
                extras.beacon.0 = Some(b);
            }
        }
        if let Some(ref mut beacon) = extras.beacon.0 {
            let game_port = lobby
                .socket_local_addr()
                .map(|a| a.port())
                .unwrap_or(extras.settings.network.default_lan_port);
            let pkt = LanDiscoveryPacket::new(
                lobby.room_id,
                lobby.state.room_name.clone(),
                game_port,
                mp_ui.detected_lan_ip,
                lobby.player_count(),
                true,
                lobby.state.input_delay,
                lobby.state.max_prediction_window,
            );
            let _ = beacon.maybe_send(&pkt);
        }
    } else {
        extras.beacon.0 = None;
    }

    // Poll incoming UDP lobby packets before processing local UI clicks
    for ev in lobby.poll(&cat.char_summaries, &cr.0, &sr.0, &ar.0) {
        match ev {
            LobbyEvent::GuestJoined(_) => {
                play_ui_sfx(
                    &mut commands,
                    &audio.audio_cfg,
                    audio.audio_handles.as_deref(),
                    "menu_confirm",
                );
            }
            LobbyEvent::GuestLeft(_) => {
                play_ui_sfx(
                    &mut commands,
                    &audio.audio_cfg,
                    audio.audio_handles.as_deref(),
                    "menu_select",
                );
            }
            LobbyEvent::PeerDisconnected(reason) | LobbyEvent::Rejected(reason) => {
                if lobby.role == LanPlayerRole::Guest {
                    commands.insert_resource(LanDisconnectReason(reason));
                    extras.beacon.0 = None;
                    lobby_res.0 = None;
                    next_state.set(AppState::LanDisconnected);
                    return;
                }
            }
            LobbyEvent::MatchReadyToStart { agreed, tuning } => {
                extras.beacon.0 = None;
                let sock = lobby.socket.take();
                let role = lobby.role;
                let timeout = lobby.connection_timeout;
                handoff_lobby_to_match_loading(
                    &mut commands,
                    &mut extras.session,
                    &mut extras.loading,
                    lobby,
                    sock,
                    role,
                    agreed,
                    tuning,
                    timeout,
                    &cat.char_summaries,
                );
                lobby_res.0 = None;
                play_ui_sfx(
                    &mut commands,
                    &audio.audio_cfg,
                    audio.audio_handles.as_deref(),
                    "menu_enter",
                );
                next_state.set(AppState::MatchLoading);
                return;
            }
            _ => {}
        }
    }

    let is_host = lobby.role == LanPlayerRole::Host;
    let can_start =
        is_host && lobby.state.both_ready() && matches!(lobby.phase, LobbyPhase::InLobby);

    let mut action: Option<usize> = None;
    if keys.just_pressed(KeyCode::Space) || keys.just_pressed(KeyCode::KeyR) {
        action = Some(10);
    } else if keys.just_pressed(KeyCode::Enter) && can_start {
        action = Some(11);
    } else if keys.just_pressed(KeyCode::KeyA) || keys.just_pressed(KeyCode::ArrowLeft) {
        action = Some(if is_host { 0 } else { 4 });
    } else if keys.just_pressed(KeyCode::KeyD) || keys.just_pressed(KeyCode::ArrowRight) {
        action = Some(if is_host { 1 } else { 5 });
    } else if keys.just_pressed(KeyCode::KeyQ) || keys.just_pressed(KeyCode::KeyE) {
        action = Some(if is_host { 3 } else { 7 });
    } else if keys.just_pressed(KeyCode::KeyV) && is_host {
        action = Some(8);
    }

    for (hovered, pressed, btn, mut bg, mut border) in &mut btn_q {
        if pressed.as_ref().is_some_and(Ref::is_added) && !btn.disabled {
            action = Some(btn.id);
        }
        let is_ready_btn = btn.id == 10;
        let is_start_btn = btn.id == 11;
        let local_ready = if is_host {
            lobby.state.host_ready
        } else {
            lobby.state.guest_ready
        };
        if btn.disabled || (is_start_btn && !can_start) {
            *bg = BackgroundColor(Color::srgba(0.14, 0.14, 0.18, 0.72));
            *border = BorderColor::all(Color::srgb(0.24, 0.24, 0.30));
        } else if is_start_btn {
            *bg = BackgroundColor(if hovered.get() {
                Color::srgba(0.22, 0.65, 0.26, 0.98)
            } else {
                Color::srgba(0.14, 0.48, 0.18, 0.94)
            });
            *border = BorderColor::all(Color::srgb(0.45, 1.0, 0.50));
        } else if is_ready_btn && local_ready {
            *bg = BackgroundColor(Color::srgba(0.18, 0.56, 0.22, 0.95));
            *border = BorderColor::all(Color::srgb(0.55, 1.0, 0.55));
        } else if hovered.get() {
            *bg = BackgroundColor(Color::srgba(0.72, 0.38, 0.08, 0.95));
            *border = BorderColor::all(Color::srgb(1.0, 0.85, 0.25));
        } else {
            *bg = BackgroundColor(Color::srgba(0.09, 0.15, 0.30, 0.92));
            *border = BorderColor::all(Color::srgb(0.28, 0.50, 0.85));
        }
    }

    if let Some(act) = action {
        match act {
            0 if is_host => {
                let next_id =
                    cycle_character_id(&cat.char_summaries, &lobby.state.p1_character_id, -1);
                lobby.host_set_p1_character(&next_id, None, false, &cat.char_summaries);
            }
            1 if is_host => {
                let next_id =
                    cycle_character_id(&cat.char_summaries, &lobby.state.p1_character_id, 1);
                lobby.host_set_p1_character(&next_id, None, false, &cat.char_summaries);
            }
            2 if is_host => {
                lobby.host_set_p1_character("", None, true, &cat.char_summaries);
            }
            3 if is_host => {
                let next_a = cycle_assist_id(&ar.0, lobby.state.p1_assist_id.as_deref());
                lobby.host_set_p1_assist(next_a);
            }
            4 if !is_host => {
                let next_id =
                    cycle_character_id(&cat.char_summaries, &lobby.state.p2_character_id, -1);
                lobby.guest_select_p2(
                    GuestPickChoice::Concrete(next_id),
                    GuestAssistChoice::Concrete(lobby.state.p2_assist_id.clone()),
                );
            }
            5 if !is_host => {
                let next_id =
                    cycle_character_id(&cat.char_summaries, &lobby.state.p2_character_id, 1);
                lobby.guest_select_p2(
                    GuestPickChoice::Concrete(next_id),
                    GuestAssistChoice::Concrete(lobby.state.p2_assist_id.clone()),
                );
            }
            6 if !is_host => {
                let seed = render_cache
                    .as_mut()
                    .map(|c| {
                        c.guest_random_nonce = c.guest_random_nonce.wrapping_add(1);
                        c.guest_random_nonce
                    })
                    .unwrap_or(0x5A17_0002);
                lobby.guest_select_p2(
                    GuestPickChoice::Random {
                        comic_filter: None,
                        seed,
                    },
                    GuestAssistChoice::Concrete(lobby.state.p2_assist_id.clone()),
                );
            }
            7 if !is_host => {
                let next_a = cycle_assist_id(&ar.0, lobby.state.p2_assist_id.as_deref());
                lobby.guest_select_p2(
                    if lobby.state.p2_is_random {
                        GuestPickChoice::Random {
                            comic_filter: None,
                            seed: lobby.state.match_seed,
                        }
                    } else {
                        GuestPickChoice::Concrete(lobby.state.p2_character_id.clone())
                    },
                    GuestAssistChoice::Concrete(next_a),
                );
            }
            8 if is_host => {
                let (next_st, next_rand) = cycle_stage_selection(
                    &sr.0,
                    &lobby.state.stage_id,
                    lobby.state.stage_is_random,
                );
                lobby.host_set_stage(next_st, next_rand);
            }
            9 if is_host => {
                let next_time = match lobby.state.round_time_secs {
                    60 => 99,
                    99 => 999,
                    _ => 60,
                };
                lobby.host_cycle_round_rules(
                    next_time,
                    lobby.state.wins_to_win,
                    lobby.state.hp_scale_pct,
                );
            }
            10 => {
                lobby.toggle_ready();
                play_ui_sfx(
                    &mut commands,
                    &audio.audio_cfg,
                    audio.audio_handles.as_deref(),
                    "menu_select",
                );
            }
            11 if is_host => {
                if let Err(err) = lobby.host_initiate_start_with_stages(&cat.char_summaries, &sr.0)
                {
                    lobby.last_error = Some(err);
                } else {
                    play_ui_sfx(
                        &mut commands,
                        &audio.audio_cfg,
                        audio.audio_handles.as_deref(),
                        "menu_confirm",
                    );
                }
            }
            12 if is_host => {
                let port_num = lobby
                    .socket_local_addr()
                    .map(|a| a.port())
                    .unwrap_or(DEFAULT_LAN_PORT);
                let (share_addr, _) =
                    format_connect_hint(mp_ui.bind_mode, mp_ui.detected_lan_ip, port_num);
                match write_clipboard_text(&share_addr) {
                    Ok(()) => {
                        lobby.status_banner = format!("Copied share address: {share_addr}");
                    }
                    Err(e) => {
                        lobby.status_banner = e;
                    }
                }
            }
            13 => {
                let is_enc = lobby.is_encrypted_transport();
                lobby.send_leave_notice("Player left room");
                lobby_res.0 = None;
                commands.remove_resource::<LanActiveRoomMeta>();
                commands.remove_resource::<ReclaimedInternetTransport>();
                next_state.set(if is_enc {
                    AppState::InternetP2pMenu
                } else {
                    AppState::MultiplayerMenu
                });
                return;
            }
            _ => {}
        }
    }

    // Update portraits and stage thumbnail only when IDs change
    if let Some(ref mut cache) = render_cache {
        for (slot, mut img) in &mut portrait_q {
            let target_id = if slot.0 == 0 {
                &lobby.state.p1_character_id
            } else {
                &lobby.state.p2_character_id
            };
            let prev = if slot.0 == 0 {
                &cache.last_p1_id
            } else {
                &cache.last_p2_id
            };
            if prev != target_id {
                if let Some(path) = cat
                    .char_summaries
                    .iter()
                    .find(|s| s.id == *target_id)
                    .and_then(|s| s.portrait_path.as_deref())
                {
                    if let Some(h) = ui_assets.get_or_load_image(path, &asset_server) {
                        img.image = h;
                    }
                }
                if slot.0 == 0 {
                    cache.last_p1_id = target_id.clone();
                } else {
                    cache.last_p2_id = target_id.clone();
                }
            }
        }
        let st_key = if lobby.state.stage_is_random {
            "random".to_string()
        } else {
            lobby.state.stage_id.clone()
        };
        if cache.last_stage_id != st_key {
            if let Some(rel) =
                sr.0.manifest
                    .stages
                    .iter()
                    .find(|m| m.id == st_key)
                    .and_then(|m| m.preview_img.as_deref())
            {
                let full = format!("imported/assets/{rel}");
                if let Some(h) = ui_assets.get_or_load_image(&full, &asset_server) {
                    for mut st_img in &mut texts.stage_thumb_q {
                        st_img.image = h.clone();
                    }
                }
            }
            cache.last_stage_id = st_key;
        }
    }

    // Update HUD text cards + live Network Quality Indicator
    let rtt_u64 = lobby.rtt_ms.map(|ms| ms as u64);
    let conn_str = if lobby.state.guest_connected {
        "Connected (2/2)"
    } else {
        "Waiting (1/2)"
    };
    let path_disp = if lobby.transport_label.contains("Virtual LAN") {
        "Secure Virtual LAN"
    } else if lobby.is_encrypted_transport() {
        "Direct P2P"
    } else {
        "LAN UDP"
    };
    let (tier, net_summary) =
        format_network_quality_summary(rtt_u64, path_disp, conn_str, lobby.state.input_delay);
    for (mut t, mut col) in &mut texts.net_q {
        **t = net_summary.clone();
        col.0 = tier.color();
    }
    for (pill, mut t, mut col) in &mut texts.ready_q {
        let ready = if pill.0 == 0 {
            lobby.state.host_ready
        } else {
            lobby.state.guest_ready
        };
        **t = if ready {
            "READY".to_string()
        } else {
            "NOT READY".to_string()
        };
        col.0 = if ready { ACCENT_GREEN } else { ACCENT_CRIMSON };
    }
    let port_num = lobby
        .socket_local_addr()
        .map(|a| a.port())
        .unwrap_or(DEFAULT_LAN_PORT);
    let (share_addr, _) = format_connect_hint(mp_ui.bind_mode, mp_ui.detected_lan_ip, port_num);

    for mut t in &mut texts.hdr {
        if lobby.is_encrypted_transport() {
            **t = format!(
                "ROOM: {}  |  {}  |  {}",
                lobby.state.room_name,
                lobby.role.label(),
                lobby.transport_label,
            );
        } else {
            **t = format!(
                "ROOM: {}  |  {}  |  {}  |  Share: {share_addr}",
                lobby.state.room_name,
                lobby.role.label(),
                lobby.transport_label,
            );
        }
    }

    let p1_name = cat
        .char_summaries
        .iter()
        .find(|s| s.id == lobby.state.p1_character_id)
        .map(|s| sanitize_ui_name(&s.id, &s.name))
        .unwrap_or_else(|| lobby.state.p1_character_id.clone());
    let p2_name = cat
        .char_summaries
        .iter()
        .find(|s| s.id == lobby.state.p2_character_id)
        .map(|s| sanitize_ui_name(&s.id, &s.name))
        .unwrap_or_else(|| lobby.state.p2_character_id.clone());

    for mut t in &mut texts.p1 {
        **t = format!(
            "PLAYER 1 (HOST)  [{}]\nFighter: {}{}\nAssist: {}\nStatus: {}",
            if lobby.state.host_ready {
                "READY"
            } else {
                "NOT READY"
            },
            p1_name,
            if lobby.state.p1_is_random {
                " (RANDOM SYNC)"
            } else {
                ""
            },
            lobby.state.p1_assist_id.as_deref().unwrap_or("None"),
            "CONNECTED",
        );
    }
    for mut t in &mut texts.p2 {
        **t = format!(
            "PLAYER 2 (GUEST)  [{}]\nFighter: {}{}\nAssist: {}\nStatus: {}",
            if lobby.state.guest_ready {
                "READY"
            } else {
                "NOT READY"
            },
            p2_name,
            if lobby.state.p2_is_random {
                " (RANDOM SYNC)"
            } else {
                ""
            },
            lobby.state.p2_assist_id.as_deref().unwrap_or("None"),
            if lobby.state.guest_connected {
                "CONNECTED"
            } else {
                "Waiting for Player 2..."
            },
        );
    }
    for mut t in &mut texts.stage {
        let stage_disp = if lobby.state.stage_is_random {
            "RANDOM STAGE".to_string()
        } else {
            format!(
                "{} ({})",
                sanitize_ui_name(&lobby.state.stage_id, &lobby.state.stage_id),
                lobby.state.stage_id
            )
        };
        **t = format!(
            "Stage: {}  |  Rules: Best of {} (First to {}), {}s Round  |  Input Delay: {}f / Pred {}f  |  Rev #{}",
            stage_disp,
            lobby.state.wins_to_win * 2 - 1,
            lobby.state.wins_to_win,
            lobby.state.round_time_secs,
            lobby.state.input_delay,
            lobby.state.max_prediction_window,
            lobby.state.selection_revision,
        );
    }
    for mut t in &mut texts.banner {
        if let Some(ref err) = lobby.last_error {
            **t = format!("Error: {err}");
        } else if is_host && !lobby.state.guest_connected {
            **t = if lobby.is_encrypted_transport() {
                "Waiting for Guest on encrypted Internet P2P — Start Match locked until 2/2 READY."
                    .to_string()
            } else {
                format!(
                    "Waiting for Guest to join ({share_addr}) — Start Match locked until 2/2 READY."
                )
            };
        } else if !lobby.state.both_ready() {
            **t = format!(
                "{} | Both players must toggle READY before Start Match.",
                lobby.status_banner
            );
        } else {
            **t = "Both players READY! Host may press START MATCH [Enter].".to_string();
        }
    }
    mp_ui.post_match_status = None;
}

#[allow(clippy::too_many_arguments)]
pub fn handoff_lobby_to_match_loading(
    commands: &mut Commands,
    session: &mut MenuSelectionSession,
    loading: &mut MatchLoadingState,
    lobby: &mut LanLobbyRuntime,
    socket: Option<LanUdpSocket>,
    role: LanPlayerRole,
    agreed: LanAgreedSession,
    tuning: RollbackTuningConfig,
    timeout: Duration,
    summaries: &[crate::character::CharacterMetadataSummary],
) {
    let custom_control = lobby.take_control_transport();
    let is_encrypted = custom_control.is_some();
    let transport_label = lobby.transport_label.clone();
    let local_socket_addr = socket
        .as_ref()
        .map(|s| s.local_addr())
        .or_else(|| custom_control.as_ref().and_then(|c| c.local_socket_addr()))
        .unwrap_or_else(|| "0.0.0.0:0".parse().expect("valid addr"));
    let cfg = agreed.spec.match_config.clone();
    commands.insert_resource(LanActiveRoomMeta {
        role,
        room_id: lobby.room_id,
        local_socket_addr,
        peer_addr: agreed.peer_addr,
        sync_state: lobby.state.clone(),
        advertise_discovery: lobby.advertise_discovery,
        connection_timeout: timeout,
        active_session_id: agreed.spec.session_id,
        is_encrypted,
        transport_label: transport_label.clone(),
    });
    commands.insert_resource(LanHandshakeRuntime {
        role,
        socket,
        custom_control,
        is_encrypted,
        transport_label,
        host_machine: None,
        guest_machine: None,
        agreed: Some(agreed),
        status_text: if is_encrypted {
            "Internet Direct P2P Match Agreed".to_string()
        } else {
            "LAN Room Match Agreed".to_string()
        },
        tuning,
        timeout,
    });
    session.pending_match_config = cfg.clone();
    commands.insert_resource(cfg.clone());
    let _ = loading.prepare_for_config(&cfg, summaries);
}

// ---------- LAN Post-Match Consensus Helpers (Used by MatchResult) ----------

pub fn setup_lan_post_match_on_result(
    meta: &LanActiveRoomMeta,
    lobby_res: &mut LobbyRuntimeResource,
    mp_ui: &mut MultiplayerUiState,
) {
    mp_ui.post_match_status = None;
    let bind_target = meta.local_socket_addr.to_string();
    match LanUdpSocket::bind_str(&bind_target).or_else(|_| LanUdpSocket::bind_str("0.0.0.0:0")) {
        Ok(sock) => {
            lobby_res.0 = Some(LanLobbyRuntime::resume_post_match(
                meta.role,
                meta.room_id,
                meta.peer_addr,
                meta.sync_state.clone(),
                meta.advertise_discovery,
                meta.connection_timeout,
                meta.active_session_id,
                sock,
            ));
        }
        Err(e) => {
            lobby_res.0 = None;
            mp_ui.post_match_status = Some(format!("Failed to reopen LAN post-match socket: {e}"));
        }
    }
}

/// Reclaim authenticated `SecurePeerTransport` after an encrypted Internet P2P match finishes,
/// preserving Noise_XX authentication and monotonic AEAD nonces without downgrading to LAN UDP.
/// Returns `true` if encrypted Rematch / Return to Room Lobby is safely available.
pub fn setup_internet_post_match_on_result(
    meta: &LanActiveRoomMeta,
    reclaimed: &mut ReclaimedInternetTransport,
    lobby_res: &mut LobbyRuntimeResource,
    mp_ui: &mut MultiplayerUiState,
) -> bool {
    mp_ui.post_match_status = None;
    let Some(slot) = reclaimed.0.take() else {
        lobby_res.0 = None;
        return false;
    };
    let Some(ctrl) = take_reclaimed_transport(&slot) else {
        lobby_res.0 = None;
        return false;
    };
    if !ctrl.is_ready_for_lobby() {
        lobby_res.0 = None;
        return false;
    }
    match LanLobbyRuntime::resume_post_match_with_transport(
        meta.role,
        meta.room_id,
        meta.peer_addr,
        meta.sync_state.clone(),
        meta.connection_timeout,
        meta.active_session_id,
        ctrl,
        meta.transport_label.clone(),
    ) {
        Ok(lobby) => {
            lobby_res.0 = Some(lobby);
            true
        }
        Err(e) => {
            lobby_res.0 = None;
            mp_ui.post_match_status = Some(e);
            false
        }
    }
}

pub enum LanPostMatchOutcome {
    None,
    StartRematch {
        agreed: Box<LanAgreedSession>,
        tuning: RollbackTuningConfig,
    },
    ReturnToRoomLobby,
    PeerLeft(String),
}

pub fn poll_lan_post_match(
    lobby_res: &mut LobbyRuntimeResource,
    regs: &RegistriesSnapshotParam,
    mp_ui: &mut MultiplayerUiState,
) -> LanPostMatchOutcome {
    let (Some(ref mut lobby), Some(cat), Some(cr), Some(sr), Some(ar)) = (
        lobby_res.0.as_mut(),
        regs.catalog.as_ref(),
        regs.chars.as_ref(),
        regs.stages.as_ref(),
        regs.assists.as_ref(),
    ) else {
        return LanPostMatchOutcome::None;
    };

    for ev in lobby.poll(&cat.char_summaries, &cr.0, &sr.0, &ar.0) {
        match ev {
            LobbyEvent::RematchAgreed { agreed, tuning } => {
                mp_ui.post_match_status = Some("Both players confirmed Rematch!".to_string());
                return LanPostMatchOutcome::StartRematch {
                    agreed: Box::new(agreed),
                    tuning,
                };
            }
            LobbyEvent::ReturnedToRoom(msg) => {
                mp_ui.post_match_status = Some(msg);
                return LanPostMatchOutcome::ReturnToRoomLobby;
            }
            LobbyEvent::GuestLeft(msg) | LobbyEvent::PeerDisconnected(msg) => {
                mp_ui.post_match_status = Some(msg.clone());
                return LanPostMatchOutcome::PeerLeft(msg);
            }
            _ => {}
        }
    }
    LanPostMatchOutcome::None
}

pub fn format_post_match_vote_label(vote: Option<PostMatchChoice>) -> &'static str {
    match vote {
        None => "Pending",
        Some(PostMatchChoice::Rematch) => "REMATCH",
        Some(PostMatchChoice::ReturnToRoom) => "RETURN TO ROOM",
        Some(PostMatchChoice::LeaveRoom) => "LEAVE",
    }
}

// ---------- 5. Discover LAN Rooms Screen (Non-blocking UDP Broadcast) ----------

const DISCOVER_MAX_SLOTS: usize = 6;

#[derive(Component)]
pub struct DiscoverSlotBtn(pub usize);

#[derive(Component)]
pub struct DiscoverSlotText(pub usize);

#[derive(Component)]
pub struct DiscoverActionBtn(pub usize); // 0 = Refresh, 1 = Manual IP Join, 2 = Back

#[derive(Component)]
pub struct DiscoverHeaderText;

pub fn setup_discover_rooms(
    mut commands: Commands,
    settings: Res<SettingsConfig>,
    mut disc_res: ResMut<DiscoveryListenerResource>,
) {
    disc_res.listed_room_ids.clear();
    match LanDiscoveryListener::bind(settings.network.discovery_port) {
        Ok(listener) => {
            disc_res.listener = Some(listener);
            disc_res.bind_error = None;
        }
        Err(err) => {
            disc_res.listener = None;
            disc_res.bind_error = Some(err);
        }
    }

    commands
        .spawn((
            screen_root_bundle(AppState::DiscoverRooms),
            BackgroundColor(Color::srgb(0.05, 0.06, 0.11)),
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                padding: UiRect::all(Val::Px(24.0)),
                row_gap: Val::Px(10.0),
                ..default()
            })
            .with_children(|col| {
                col.spawn((
                    Text::new("DISCOVER LAN ROOMS (UDP BROADCAST)"),
                    TextFont {
                        font_size: FontSize::Px(22.0),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.86, 0.28)),
                ));

                col.spawn((
                    DiscoverHeaderText,
                    Text::new(format!(
                        "Listening on UDP 0.0.0.0:{} (click a room to join — no auto-connect)",
                        settings.network.discovery_port
                    )),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.76, 0.86, 0.96)),
                ));

                col.spawn((
                    Node {
                        width: Val::Percent(94.0),
                        max_width: Val::Px(680.0),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(12.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        row_gap: Val::Px(6.0),
                        ..default()
                    },
                    BackgroundColor(BG_PANEL),
                    BorderColor::all(ACCENT_BORDER_BLUE),
                ))
                .with_children(|panel| {
                    for slot in 0..DISCOVER_MAX_SLOTS {
                        panel
                            .spawn((
                                Button,
                                Hovered::default(),
                                DiscoverSlotBtn(slot),
                                Node {
                                    width: Val::Percent(100.0),
                                    padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
                                    border: UiRect::all(Val::Px(2.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.09, 0.14, 0.24, 0.88)),
                                BorderColor::all(Color::srgb(0.24, 0.38, 0.62)),
                            ))
                            .with_children(|b| {
                                b.spawn((
                                    DiscoverSlotText(slot),
                                    Text::new("(Scanning for LAN rooms...)"),
                                    TextFont {
                                        font_size: FontSize::Px(13.0),
                                        ..default()
                                    },
                                    TextColor(Color::srgb(0.84, 0.88, 0.96)),
                                ));
                            });
                    }

                    panel
                        .spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(10.0),
                            padding: UiRect::top(Val::Px(6.0)),
                            ..default()
                        })
                        .with_children(|bar| {
                            for (aid, lbl) in [
                                (0usize, "REFRESH SCAN [R]"),
                                (1, "MANUAL IP JOIN"),
                                (2, "BACK [Esc]"),
                            ] {
                                bar.spawn((
                                    Button,
                                    Hovered::default(),
                                    DiscoverActionBtn(aid),
                                    Node {
                                        padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
                                        border: UiRect::all(Val::Px(2.0)),
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgba(0.11, 0.18, 0.34, 0.92)),
                                    BorderColor::all(Color::srgb(0.32, 0.54, 0.88)),
                                ))
                                .with_children(|b| {
                                    b.spawn((
                                        Text::new(lbl),
                                        TextFont {
                                            font_size: FontSize::Px(13.0),
                                            ..default()
                                        },
                                        TextColor(Color::WHITE),
                                    ));
                                });
                            }
                        });
                });
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_discover_rooms(
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<SettingsConfig>,
    mut mp_ui: ResMut<MultiplayerUiState>,
    mut disc_res: ResMut<DiscoveryListenerResource>,
    mut lobby_res: ResMut<LobbyRuntimeResource>,
    mut next_state: ResMut<NextState<AppState>>,
    mut slot_btns: Query<
        (
            &Hovered,
            Option<Ref<Pressed>>,
            &DiscoverSlotBtn,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        Without<DiscoverActionBtn>,
    >,
    mut act_btns: Query<
        (
            &Hovered,
            Option<Ref<Pressed>>,
            &DiscoverActionBtn,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        Without<DiscoverSlotBtn>,
    >,
    mut hdr_q: Query<&mut Text, (With<DiscoverHeaderText>, Without<DiscoverSlotText>)>,
    mut slot_texts: Query<(&DiscoverSlotText, &mut Text), Without<DiscoverHeaderText>>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        disc_res.listener = None;
        next_state.set(AppState::MultiplayerMenu);
        return;
    }

    if keys.just_pressed(KeyCode::KeyR) {
        if let Some(ref mut l) = disc_res.listener {
            l.clear();
        }
    }

    if let Some(ref mut l) = disc_res.listener {
        l.poll_and_prune(DISCOVERY_ROOM_TTL);
    }

    let entries: Vec<crate::netcode::discovery::DiscoveredRoomEntry> = disc_res
        .listener
        .as_ref()
        .map(|l| l.rooms.values().cloned().collect())
        .unwrap_or_default();
    disc_res.listed_room_ids = entries.iter().map(|e| e.room_id).collect();

    let mut chosen_slot: Option<usize> = None;
    for (hovered, pressed, btn, mut bg, mut border) in &mut slot_btns {
        let entry = entries.get(btn.0);
        let available = entry.is_some_and(|e| e.available && e.player_count < e.max_players);
        if pressed.as_ref().is_some_and(Ref::is_added) && available {
            chosen_slot = Some(btn.0);
        }
        *bg = BackgroundColor(if !available {
            Color::srgba(0.10, 0.11, 0.16, 0.65)
        } else if hovered.get() {
            Color::srgba(0.72, 0.38, 0.08, 0.95)
        } else {
            Color::srgba(0.09, 0.17, 0.32, 0.92)
        });
        *border = BorderColor::all(if available && hovered.get() {
            Color::srgb(1.0, 0.85, 0.25)
        } else {
            Color::srgb(0.24, 0.38, 0.62)
        });
    }

    let mut clicked_act: Option<usize> = None;
    for (hovered, pressed, btn, mut bg, mut border) in &mut act_btns {
        if pressed.as_ref().is_some_and(Ref::is_added) {
            clicked_act = Some(btn.0);
        }
        *bg = BackgroundColor(if hovered.get() {
            Color::srgba(0.72, 0.38, 0.08, 0.95)
        } else {
            Color::srgba(0.11, 0.18, 0.34, 0.92)
        });
        *border = BorderColor::all(if hovered.get() {
            Color::srgb(1.0, 0.85, 0.25)
        } else {
            Color::srgb(0.32, 0.54, 0.88)
        });
    }

    if let Some(slot) = chosen_slot {
        if let Some(room) = entries.get(slot) {
            mp_ui.join_ip = room.connect_ip.to_string();
            mp_ui.join_port = room.game_port.to_string();
            let target = SocketAddr::from((room.connect_ip, room.game_port));
            disc_res.listener = None;
            if let Ok(sock) = LanUdpSocket::bind_str("0.0.0.0:0") {
                let timeout = Duration::from_millis(settings.network.connection_timeout_ms);
                lobby_res.0 = Some(LanLobbyRuntime::guest_connecting(sock, target, timeout));
                mp_ui.join_status = Some((
                    format!(
                        "Joining discovered room '{}' at {target}...",
                        room.room_name
                    ),
                    false,
                ));
            }
            next_state.set(AppState::JoinRoom);
            return;
        }
    }

    if let Some(act) = clicked_act {
        match act {
            0 => {
                if let Some(ref mut l) = disc_res.listener {
                    l.clear();
                } else if let Ok(l) = LanDiscoveryListener::bind(settings.network.discovery_port) {
                    disc_res.listener = Some(l);
                    disc_res.bind_error = None;
                }
            }
            1 => {
                disc_res.listener = None;
                next_state.set(AppState::JoinRoom);
                return;
            }
            2 => {
                disc_res.listener = None;
                next_state.set(AppState::MultiplayerMenu);
                return;
            }
            _ => {}
        }
    }

    for mut t in &mut hdr_q {
        if let Some(ref err) = disc_res.bind_error {
            **t = err.clone();
        } else {
            let rej = disc_res
                .listener
                .as_ref()
                .map(|l| l.incompatible_dropped + l.malformed_dropped)
                .unwrap_or(0);
            **t = format!(
                "Listening UDP 0.0.0.0:{} | Found {} room(s) | Ignored invalid/incompatible: {rej}",
                settings.network.discovery_port,
                entries.len()
            );
        }
    }

    for (st, mut t) in &mut slot_texts {
        if let Some(e) = entries.get(st.0) {
            let status = if e.available && e.player_count < e.max_players {
                "JOINABLE"
            } else {
                "FULL"
            };
            **t = format!(
                "[JOIN] {}  |  {}:{}  |  {}/{}  |  Delay {}f / Pred {}f  |  {}",
                e.room_name,
                e.connect_ip,
                e.game_port,
                e.player_count,
                e.max_players,
                e.input_delay,
                e.max_prediction_window,
                status
            );
        } else {
            **t = if st.0 == 0 && entries.is_empty() {
                "No open LAN rooms heard yet (Host must advertise RoomLobby on LAN)...".to_string()
            } else {
                "—".to_string()
            };
        }
    }
}

// ---------- 6. Network Settings Screen (XDG / Windows Persisted) ----------

const NET_SETTINGS_ROWS: usize = 10;

#[derive(Component)]
pub struct NetSettingsRowBtn(pub usize);

#[derive(Component)]
pub struct NetSettingsRowText(pub usize);

#[derive(Component)]
pub struct NetSettingsBannerText;

pub fn setup_network_settings(
    mut commands: Commands,
    mut mp_ui: ResMut<MultiplayerUiState>,
    mut text_focus: Option<ResMut<UiTextFocus>>,
) {
    if let Some(ref mut tf) = text_focus {
        tf.active = false;
    }
    mp_ui.network_settings_row = 0;
    mp_ui.network_settings_status = None;

    commands
        .spawn((
            screen_root_bundle(AppState::NetworkSettings),
            BackgroundColor(BG_SCREEN),
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                padding: UiRect::all(Val::Px(14.0)),
                row_gap: Val::Px(6.0),
                ..default()
            })
            .with_children(|col| {
                col.spawn((
                    Text::new("NETWORK SETTINGS — LAN PORTS, NETCODE & STUN"),
                    TextFont {
                        font_size: FontSize::Px(20.0),
                        ..default()
                    },
                    TextColor(ACCENT_GOLD),
                ));

                col.spawn((
                    Text::new("Note: Input Delay (frames) buffers local controls — it is distinct from network Ping (RTT)."),
                    TextFont {
                        font_size: FontSize::Px(FONT_SMALL),
                        ..default()
                    },
                    TextColor(ACCENT_CYAN),
                ));

                spawn_panel_card(col, 680.0, ACCENT_BORDER_BLUE, 10.0, 5.0).with_children(|card| {
                    for row in 0..NET_SETTINGS_ROWS {
                        card.spawn((
                            Button,
                            Hovered::default(),
                            NetSettingsRowBtn(row),
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.09, 0.15, 0.29, 0.92)),
                            BorderColor::all(ACCENT_BORDER_BLUE),
                        ))
                        .with_children(|b| {
                            b.spawn((
                                NetSettingsRowText(row),
                                Text::new("Loading..."),
                                TextFont {
                                    font_size: FontSize::Px(12.5),
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));
                        });
                    }

                    card.spawn((
                        NetSettingsBannerText,
                        Text::new("Use W/S to select, A/D or Click to adjust, Esc to Save & Back."),
                        TextFont {
                            font_size: FontSize::Px(12.0),
                            ..default()
                        },
                        TextColor(ACCENT_GOLD),
                    ));
                });
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_network_settings(
    keys: Res<ButtonInput<KeyCode>>,
    mut mp_ui: ResMut<MultiplayerUiState>,
    mut settings: ResMut<SettingsConfig>,
    lan_active: Option<Res<LanSessionRuntime>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut btn_q: Query<(
        Ref<Hovered>,
        Option<Ref<Pressed>>,
        &NetSettingsRowBtn,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut row_texts: Query<(&NetSettingsRowText, &mut Text), Without<NetSettingsBannerText>>,
    mut banner_q: Query<&mut Text, (With<NetSettingsBannerText>, Without<NetSettingsRowText>)>,
) {
    let locked = lan_active.is_some();

    if keys.just_pressed(KeyCode::Escape) {
        if let Err(e) = settings.save_to_path(&SettingsConfig::default_config_path()) {
            mp_ui.network_settings_status = Some((e, true));
        } else {
            mp_ui.sync_defaults_from_settings(&settings);
            next_state.set(mp_ui.return_from_net_settings);
        }
        return;
    }

    if keys.just_pressed(KeyCode::KeyW) || keys.just_pressed(KeyCode::ArrowUp) {
        mp_ui.network_settings_row =
            (mp_ui.network_settings_row + NET_SETTINGS_ROWS - 1) % NET_SETTINGS_ROWS;
    } else if keys.just_pressed(KeyCode::KeyS) || keys.just_pressed(KeyCode::ArrowDown) {
        mp_ui.network_settings_row = (mp_ui.network_settings_row + 1) % NET_SETTINGS_ROWS;
    }

    let left = keys.just_pressed(KeyCode::KeyA) || keys.just_pressed(KeyCode::ArrowLeft);
    let right = keys.just_pressed(KeyCode::KeyD) || keys.just_pressed(KeyCode::ArrowRight);
    let mut act = if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::KeyJ) {
        Some(mp_ui.network_settings_row)
    } else {
        None
    };

    for (hovered, pressed, btn, mut bg, mut border) in &mut btn_q {
        let is_hovered = hovered.get();
        if was_pressed(pressed) {
            mp_ui.network_settings_row = btn.0;
            act = Some(btn.0);
        } else if hover_newly_entered(hovered) && mp_ui.network_settings_row != btn.0 {
            mp_ui.network_settings_row = btn.0;
        }
        let sel = mp_ui.network_settings_row == btn.0;
        apply_button_style(
            &mut bg,
            &mut border,
            MenuButtonRole::Standard,
            sel,
            is_hovered,
        );
    }

    let dir: i32 = if right {
        1
    } else if left {
        -1
    } else {
        0
    };
    if act.is_some() || dir != 0 {
        let row = act.unwrap_or(mp_ui.network_settings_row);
        let d = if dir != 0 { dir } else { 1 };
        if locked && row <= 4 {
            mp_ui.network_settings_status = Some((
                "Network ports/netcode locked while a LAN match is active.".to_string(),
                true,
            ));
        } else {
            match row {
                0 => {
                    let cand = (settings.network.default_lan_port as i32 + d * 10)
                        .clamp(1024, 65000) as u16;
                    if cand != settings.network.discovery_port {
                        settings.network.default_lan_port = cand;
                        mp_ui.network_settings_status = None;
                    } else {
                        mp_ui.network_settings_status =
                            Some(("LAN port cannot equal Discovery port.".to_string(), true));
                    }
                }
                1 => {
                    let cand =
                        (settings.network.discovery_port as i32 + d * 10).clamp(1024, 65000) as u16;
                    if cand != settings.network.default_lan_port {
                        settings.network.discovery_port = cand;
                        mp_ui.network_settings_status = None;
                    } else {
                        mp_ui.network_settings_status =
                            Some(("Discovery port cannot equal LAN port.".to_string(), true));
                    }
                }
                2 => {
                    let presets = [0usize, 2, 4];
                    let pos = presets
                        .iter()
                        .position(|&x| x == settings.network.input_delay)
                        .unwrap_or(1);
                    let next = ((pos as i32 + d).rem_euclid(presets.len() as i32)) as usize;
                    settings.network.input_delay = presets[next];
                }
                3 => {
                    let presets = [4usize, 6, 8];
                    let pos = presets
                        .iter()
                        .position(|&x| x == settings.network.max_prediction_window)
                        .unwrap_or(2);
                    let next = ((pos as i32 + d).rem_euclid(presets.len() as i32)) as usize;
                    settings.network.max_prediction_window = presets[next];
                }
                4 => {
                    let presets = [5000u64, 10_000, 15_000, 20_000];
                    let pos = presets
                        .iter()
                        .position(|&x| x == settings.network.connection_timeout_ms)
                        .unwrap_or(1);
                    let next = ((pos as i32 + d).rem_euclid(presets.len() as i32)) as usize;
                    settings.network.connection_timeout_ms = presets[next];
                }
                5 => {
                    settings.network.show_network_overlay = !settings.network.show_network_overlay;
                }
                6 => {
                    settings.network.stun_enabled = !settings.network.stun_enabled;
                    if !settings.network.stun_enabled {
                        settings.network.stun_consented = false;
                    }
                    mp_ui.network_settings_status = Some((
                        "STUN discovers public IP:port only; never carries gameplay.".to_string(),
                        false,
                    ));
                }
                7 => {
                    settings.network.stun_consented = !settings.network.stun_consented;
                    if settings.network.stun_consented {
                        settings.network.stun_enabled = true;
                    }
                    mp_ui.network_settings_status = Some((
                        "External STUN traffic requires explicit user consent & configured server."
                            .to_string(),
                        false,
                    ));
                }
                8 if act.is_some() => {
                    settings.network = NetworkSettingsConfig::default();
                    mp_ui.network_settings_status =
                        Some(("Restored default network settings.".to_string(), false));
                }
                9 if act.is_some() => {
                    match settings.save_to_path(&SettingsConfig::default_config_path()) {
                        Ok(()) => {
                            mp_ui.sync_defaults_from_settings(&settings);
                            next_state.set(mp_ui.return_from_net_settings);
                            return;
                        }
                        Err(e) => mp_ui.network_settings_status = Some((e, true)),
                    }
                }
                _ => {}
            }
        }
    }

    for (rt, mut t) in &mut row_texts {
        **t = match rt.0 {
            0 => format!(
                "Default LAN Room Port: < {} >{}",
                settings.network.default_lan_port,
                if locked { " [LOCKED]" } else { "" }
            ),
            1 => format!(
                "Discovery Broadcast Port: < {} >{}",
                settings.network.discovery_port,
                if locked { " [LOCKED]" } else { "" }
            ),
            2 => format!(
                "Default Input Delay: < {} frames > (0=Instant, 2=LAN Recommended, 4=WiFi){}",
                settings.network.input_delay,
                if locked { " [LOCKED]" } else { "" }
            ),
            3 => format!(
                "Max Prediction Window: < {} frames >{}",
                settings.network.max_prediction_window,
                if locked { " [LOCKED]" } else { "" }
            ),
            4 => format!(
                "Connection Timeout: < {} ms >{}",
                settings.network.connection_timeout_ms,
                if locked { " [LOCKED]" } else { "" }
            ),
            5 => format!(
                "Show Rollback / Netcode Overlay In Match: < {} >",
                if settings.network.show_network_overlay {
                    "ON"
                } else {
                    "OFF"
                }
            ),
            6 => format!(
                "Internet P2P STUN Discovery: < {} > (Zero-cost, Host-only when OFF)",
                if settings.network.stun_enabled {
                    "ENABLED"
                } else {
                    "HOST-ONLY"
                }
            ),
            7 => format!(
                "External STUN Server Consent: < {} > (IP visible to STUN if used)",
                if settings.network.stun_consented {
                    "CONSENTED"
                } else {
                    "NOT CONSENTED"
                }
            ),
            8 => "Restore Default Network Settings".to_string(),
            9 => "Save & Return".to_string(),
            _ => String::new(),
        };
    }

    for mut t in &mut banner_q {
        **t = mp_ui
            .network_settings_status
            .as_ref()
            .map(|(m, _)| m.clone())
            .unwrap_or_else(|| {
                format!(
                    "Saved path: {}",
                    SettingsConfig::default_config_path().display()
                )
            });
    }
}

// ---------- 7. Connection Diagnostics Screen (Physical LAN + Export Report) ----------

#[derive(Component)]
pub struct DiagReportText;

#[derive(Component)]
pub struct DiagBtn(pub usize); // 0 = Refresh, 1 = Export JSON+TXT, 2 = Back

#[derive(Component)]
pub struct DiagStatusText;

#[allow(clippy::too_many_arguments)]
pub fn build_connection_diagnostics_report(
    mp_ui: &MultiplayerUiState,
    settings: &SettingsConfig,
    lobby_res: Option<&LobbyRuntimeResource>,
    disc_res: Option<&DiscoveryListenerResource>,
    hs: Option<&LanHandshakeRuntime>,
    lan: Option<&LanSessionRuntime>,
    stats: Option<&RollbackOverlayStats>,
    sig_res: Option<&crate::ui::internet::ManualSignalingResource>,
) -> ConnectionDiagnosticsReport {
    let lobby = lobby_res.and_then(|r| r.0.as_ref());
    let disc = disc_res.and_then(|r| r.listener.as_ref());

    let local_port = lobby
        .and_then(|l| l.socket_local_addr().map(|a| a.port()))
        .or_else(|| hs.and_then(|h| h.socket.as_ref().map(|s| s.local_addr().port())));
    let remote_ep = lan
        .map(|l| l.agreed.peer_addr.to_string())
        .or_else(|| lobby.and_then(|l| l.peer_addr.map(|a| a.to_string())));

    let pkt_counters = lobby
        .and_then(|l| {
            l.socket
                .as_ref()
                .map(|s| DiagnosticPacketCounters::from(s.counters()))
        })
        .or_else(|| {
            hs.and_then(|h| {
                h.socket
                    .as_ref()
                    .map(|s| DiagnosticPacketCounters::from(s.counters()))
            })
        })
        .unwrap_or_default();

    let sock_c = lobby
        .and_then(|l| l.socket.as_ref().map(|s| s.counters().clone()))
        .or_else(|| hs.and_then(|h| h.socket.as_ref().map(|s| s.counters().clone())))
        .unwrap_or_default();

    let invalid_counters = InvalidPacketCounters {
        udp_malformed: sock_c.malformed_packets,
        udp_filtered: sock_c.filtered_packets,
        udp_oversized: sock_c.oversized_packets,
        discovery_malformed: disc.map(|d| d.malformed_dropped).unwrap_or(0),
        discovery_incompatible: disc.map(|d| d.incompatible_dropped).unwrap_or(0),
        discovery_oversized: disc.map(|d| d.oversized_dropped).unwrap_or(0),
    };

    let (socket_state, ggrs_state, rtt_ms) = if let Some(l) = lan {
        let snap = &l.driver.stats;
        (
            "Owned by GGRS P2PSession".to_string(),
            snap.session_state.clone(),
            snap.rtt_ms,
        )
    } else if let Some(l) = lobby {
        (
            if l.socket.is_some() {
                "Bound Non-Blocking UDP".to_string()
            } else {
                "Socket Handed Off".to_string()
            },
            "Inactive".to_string(),
            l.rtt_ms.map(|v| v as u128),
        )
    } else {
        (
            "Unbound (Menu Idle)".to_string(),
            "Inactive".to_string(),
            None,
        )
    };

    ConnectionDiagnosticsReport {
        local_ipv4_addresses: mp_ui.detected_interfaces.clone(),
        adapter_warnings: mp_ui.adapter_warnings.clone(),
        selected_bind_address: format!(
            "{}:{}",
            mp_ui.bind_mode.bind_ip_str(),
            settings.network.default_lan_port
        ),
        local_udp_port: local_port,
        remote_endpoint: remote_ep,
        socket_state,
        handshake_status: hs
            .map(|h| h.status_text.clone())
            .unwrap_or_else(|| "Idle".to_string()),
        lobby_state: lobby
            .map(|l| format!("{:?} (Rev #{})", l.phase, l.state.selection_revision))
            .unwrap_or_else(|| "None".to_string()),
        ggrs_session_state: ggrs_state,
        rtt_ms,
        packet_counters: pkt_counters,
        invalid_packet_counters: invalid_counters,
        current_frame: stats.map(|s| s.current_frame).unwrap_or(0),
        confirmed_frame: stats.map(|s| s.confirmed_frame).unwrap_or(-1),
        prediction_window: settings.network.max_prediction_window,
        rollback_count: stats.map(|s| s.rollback_count).unwrap_or(0),
        max_rollback_distance: stats.map(|s| s.max_rollback_distance).unwrap_or(0),
        desync_count: stats.map(|s| s.desync_count).unwrap_or(0),
        input_delay_frames: Some(settings.network.input_delay),
        internet_ice: sig_res
            .and_then(|sr| {
                sr.session
                    .as_ref()
                    .map(|s| {
                        s.diagnostics_snapshot(
                            crate::netcode::internet_peer::current_unix_timestamp_secs(),
                        )
                    })
                    .or_else(|| sr.last_diag.clone())
            })
            .map(|mut d| {
                let fallback_ref = sig_res.map(|sr| &sr.fallback);
                if let Some(fb) = fallback_ref {
                    d.attempted_paths = fb
                        .attempted_paths
                        .iter()
                        .map(|p| p.label().to_string())
                        .collect();
                    if let Some(ref itype) = fb.selected_interface_type {
                        d.interface_type = itype.clone();
                    }
                    d.fallback_availability = fb.fallback_availability_summary();
                    if fb.recovery.failure_category
                        != crate::netcode::connection_fallback::ConnectionFailureCategory::None
                    {
                        d.failure_category = fb.recovery.failure_category.label().to_string();
                    }
                }
                if let Some(l) = lan {
                    d.prediction_stalls = l.driver.prediction_threshold_hits;
                    d.connection_duration_ms = l.recovery.connection_duration_ms;
                    d.interruption_count = l.recovery.interruption_count;
                    d.recovery_duration_ms = l.recovery.last_recovery_duration_ms;
                    if let Some(ref slot) = l.shared_control {
                        if let Ok(g) = slot.lock() {
                            if let Some(ref ctrl) = *g {
                                let (icount, last_rec, _) = ctrl.interruption_stats();
                                d.interruption_count = d.interruption_count.max(icount);
                                if last_rec.is_some() {
                                    d.recovery_duration_ms = last_rec;
                                }
                            }
                        }
                    }
                }
                d
            }),
    }
}

pub fn setup_connection_diagnostics(mut commands: Commands, mut mp_ui: ResMut<MultiplayerUiState>) {
    mp_ui.refresh_interfaces();
    mp_ui.diag_export_status = None;

    commands
        .spawn((
            screen_root_bundle(AppState::ConnectionDiagnostics),
            BackgroundColor(Color::srgb(0.04, 0.06, 0.10)),
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                padding: UiRect::all(Val::Px(22.0)),
                row_gap: Val::Px(10.0),
                ..default()
            })
            .with_children(|col| {
                col.spawn((
                    Text::new("CONNECTION DIAGNOSTICS (LOCAL ONLY — ZERO TELEMETRY)"),
                    TextFont {
                        font_size: FontSize::Px(20.0),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.86, 0.28)),
                ));

                col.spawn((
                    Node {
                        width: Val::Percent(95.0),
                        max_width: Val::Px(740.0),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(12.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        row_gap: Val::Px(6.0),
                        ..default()
                    },
                    BackgroundColor(BG_PANEL),
                    BorderColor::all(ACCENT_BORDER_BLUE),
                ))
                .with_children(|card| {
                    card.spawn((
                        DiagReportText,
                        Text::new("Collecting local connection diagnostics..."),
                        TextFont {
                            font_size: FontSize::Px(12.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.90, 0.94, 1.0)),
                    ));

                    card.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(10.0),
                        ..default()
                    })
                    .with_children(|bar| {
                        for (id, lbl) in [
                            (0usize, "REFRESH [R]"),
                            (1, "EXPORT JSON + TXT [E]"),
                            (2, "BACK [Esc]"),
                        ] {
                            bar.spawn((
                                Button,
                                Hovered::default(),
                                DiagBtn(id),
                                Node {
                                    padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
                                    border: UiRect::all(Val::Px(2.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.11, 0.18, 0.34, 0.92)),
                                BorderColor::all(Color::srgb(0.32, 0.54, 0.88)),
                            ))
                            .with_children(|b| {
                                b.spawn((
                                    Text::new(lbl),
                                    TextFont {
                                        font_size: FontSize::Px(13.0),
                                        ..default()
                                    },
                                    TextColor(Color::WHITE),
                                ));
                            });
                        }
                    });

                    card.spawn((
                        DiagStatusText,
                        Text::new("LAN Tips: If Discovery fails, use Manual IP Join; if UDP drops across routers, check Wi-Fi Client Isolation or OS firewall UDP port."),
                        TextFont {
                            font_size: FontSize::Px(12.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.95, 0.82, 0.35)),
                    ));
                });
            });
        });
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update_connection_diagnostics(
    keys: Res<ButtonInput<KeyCode>>,
    mut mp_ui: ResMut<MultiplayerUiState>,
    settings: Res<SettingsConfig>,
    lobby_res: Option<Res<LobbyRuntimeResource>>,
    disc_res: Option<Res<DiscoveryListenerResource>>,
    hs: Option<Res<LanHandshakeRuntime>>,
    lan_sess: Option<Res<LanSessionRuntime>>,
    rollback_stats: Option<Res<RollbackOverlayStats>>,
    sig_res: Option<Res<crate::ui::internet::ManualSignalingResource>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut btn_q: Query<(
        &Hovered,
        Option<Ref<Pressed>>,
        &DiagBtn,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut report_q: Query<&mut Text, (With<DiagReportText>, Without<DiagStatusText>)>,
    mut status_q: Query<&mut Text, (With<DiagStatusText>, Without<DiagReportText>)>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        next_state.set(mp_ui.return_from_diagnostics);
        return;
    }

    let mut action = if keys.just_pressed(KeyCode::KeyR) {
        Some(0)
    } else if keys.just_pressed(KeyCode::KeyE) {
        Some(1)
    } else {
        None
    };

    for (hovered, pressed, btn, mut bg, mut border) in &mut btn_q {
        if pressed.as_ref().is_some_and(Ref::is_added) {
            action = Some(btn.0);
        }
        *bg = BackgroundColor(if hovered.get() {
            Color::srgba(0.72, 0.38, 0.08, 0.95)
        } else {
            Color::srgba(0.11, 0.18, 0.34, 0.92)
        });
        *border = BorderColor::all(if hovered.get() {
            Color::srgb(1.0, 0.85, 0.25)
        } else {
            Color::srgb(0.32, 0.54, 0.88)
        });
    }

    if matches!(action, Some(0)) {
        mp_ui.refresh_interfaces();
        mp_ui.diag_export_status = Some("Refreshed network interface list & diagnostics.".into());
    } else if matches!(action, Some(2)) {
        next_state.set(mp_ui.return_from_diagnostics);
        return;
    }

    let report = build_connection_diagnostics_report(
        &mp_ui,
        &settings,
        lobby_res.as_deref(),
        disc_res.as_deref(),
        hs.as_deref(),
        lan_sess.as_deref(),
        rollback_stats.as_deref(),
        sig_res.as_deref(),
    );
    let txt = report.to_human_txt();

    if matches!(action, Some(1)) {
        let dir = SettingsConfig::default_diagnostics_dir();
        match report.export_to_dir(&dir) {
            Ok((jp, tp)) => {
                mp_ui.diag_export_status = Some(format!(
                    "Saved JSON & TXT reports to {} and {}",
                    jp.display(),
                    tp.display()
                ));
            }
            Err(e) => mp_ui.diag_export_status = Some(format!("Export failed: {e}")),
        }
    }

    for mut t in &mut report_q {
        **t = txt.clone();
    }
    if let Some(ref msg) = mp_ui.diag_export_status {
        for mut t in &mut status_q {
            **t = msg.clone();
        }
    }
}

pub fn cleanup_discovery_beacon(mut beacon: ResMut<DiscoveryBeaconResource>) {
    beacon.0 = None;
}

pub fn cleanup_discovery_listener(mut disc: ResMut<DiscoveryListenerResource>) {
    disc.listener = None;
}

pub fn cleanup_multiplayer_resources(
    mut commands: Commands,
    mut lobby_res: ResMut<LobbyRuntimeResource>,
    mut beacon: ResMut<DiscoveryBeaconResource>,
    mut disc: ResMut<DiscoveryListenerResource>,
    mut sig_res: Option<ResMut<crate::ui::internet::ManualSignalingResource>>,
) {
    beacon.0 = None;
    disc.listener = None;
    if let Some(ref mut sr) = sig_res {
        if let Some(mut s) = sr.session.take() {
            s.cancel();
        }
    }
    if let Some(ref mut lobby) = lobby_res.0 {
        lobby.send_leave_notice("Returned to Main Menu");
    }
    lobby_res.0 = None;
    commands.remove_resource::<LanActiveRoomMeta>();
    commands.remove_resource::<ReclaimedInternetTransport>();
    commands.remove_resource::<LanSessionRuntime>();
    commands.remove_resource::<LanHandshakeRuntime>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_form_validation_rejects_empty_and_privileged_port() {
        assert!(validate_host_room_form("", "7000", BindMode::AllInterfaces, 2, 8).is_err());
        assert!(validate_host_room_form("Room", "80", BindMode::AllInterfaces, 2, 8).is_err());
        assert!(validate_host_room_form("Room", "abc", BindMode::AllInterfaces, 2, 8).is_err());
        let ok = validate_host_room_form("Tokyo Room", "7000", BindMode::AllInterfaces, 2, 8)
            .expect("valid host form");
        assert_eq!(ok.bind_addr, "0.0.0.0:7000");
        assert_eq!(ok.room_name, "Tokyo Room");
    }

    #[test]
    fn join_form_validation_rejects_unspecified_zero_and_bad_ip() {
        assert!(validate_join_room_form("0.0.0.0", "7000", "0").is_err());
        assert!(validate_join_room_form("999.1.2.3", "7000", "0").is_err());
        assert!(validate_join_room_form("192.168.1.42", "0", "0").is_err());
        assert!(validate_join_room_form("192.168.1.42", "7000", "80").is_err());
        let ok = validate_join_room_form("127.0.0.1", "7000", "0").expect("valid localhost");
        assert_eq!(ok.host_addr, "127.0.0.1:7000".parse().unwrap());
        assert_eq!(ok.bind_addr, "0.0.0.0:0");
    }

    #[test]
    fn paste_ipv4_port_parses_both_variants_cleanly() {
        assert_eq!(
            parse_ipv4_port_paste(" 192.168.1.50:7123 "),
            Some(("192.168.1.50".to_string(), Some("7123".to_string())))
        );
        assert_eq!(
            parse_ipv4_port_paste("10.0.0.5"),
            Some(("10.0.0.5".to_string(), None))
        );
        assert_eq!(parse_ipv4_port_paste("not-an-ip:7000"), None);
    }

    #[test]
    fn connect_hint_distinguishes_bind_lan_and_loopback() {
        let (_, hint_lan) = format_connect_hint(
            BindMode::AllInterfaces,
            Some(Ipv4Addr::new(192, 168, 1, 20)),
            7000,
        );
        assert!(hint_lan.contains("192.168.1.20:7000"));
        assert!(hint_lan.contains("127.0.0.1:7000"));

        let (_, hint_lo) = format_connect_hint(BindMode::LocalhostOnly, None, 7000);
        assert!(hint_lo.contains("loopback only"));
    }
}
