//! Experimental Internet P2P UI (Phase 5C-3..5C-5):
//! - `AppState::InternetP2pMenu`
//! - `AppState::CreateInternetRoom` (Host: Room Name -> Create Invite -> Copy/Send -> Paste Reply -> Connect)
//! - `AppState::JoinInternetRoom` (Guest: Paste Invite -> Generate Reply -> Copy/Send -> Wait for Host)
//! - `AppState::InternetFallback` (Manual zero-cost fallback when direct P2P cannot be established)
//!
//! Zero server cost, zero fake rooms/player counts, zero automatic clipboard polling, zero fake progress %.

use crate::app_state::{AppState, AssetCatalogResource};
use crate::audio::{play_ui_sfx, AudioConfigResource, AudioHandlesResource};
use crate::config::SettingsConfig;
use crate::netcode::connection_fallback::{
    no_virtual_adapter_guidance, ConnectionFailureCategory, ConnectionFallbackManager,
    ConnectionPathKind, RELAY_FALLBACK_STATUS_MSG,
};
use crate::netcode::internet_peer::{current_unix_timestamp_secs, InternetRole};
use crate::netcode::lobby::LanLobbyRuntime;
use crate::netcode::manual_signaling::{
    decode_invite_code, decode_reply_code, normalize_connection_code_paste, ManualGuestConfig,
    ManualHostConfig, ManualSignalingError, ManualSignalingSession, ManualSignalingState,
    DEFAULT_ICE_ACTIVE_TIMEOUT_MS, DEFAULT_INVITE_TTL_SECS,
};
use crate::netcode::net_diag::InternetIceDiagnostics;
use crate::netcode::transport_abstraction::StunServerConfig;
use crate::ui::components::{
    spawn_action_button, spawn_panel_card, spawn_status_banner, spawn_step_progress_bar,
    spawn_title_banner, spawn_tooltip_footer, ActionButtonKind,
};
use crate::ui::multiplayer::{
    read_clipboard_text, write_clipboard_text, BindMode, LobbyRuntimeResource, MultiplayerUiState,
};
use crate::ui::navigation::{
    apply_button_style, hover_newly_entered, step_wrap, was_pressed, MenuButtonRole, UiTextFocus,
};
use crate::ui::screen_root_bundle;
use crate::ui::theme::{
    ACCENT_BORDER_BLUE, ACCENT_CRIMSON, ACCENT_WARN, BG_FALLBACK_SCREEN, BG_PANEL_DARK, BG_SCREEN,
    FONT_BODY, FONT_SMALL, FONT_TINY, TEXT_PRIMARY, TEXT_SECONDARY,
};
use bevy::ecs::system::SystemParam;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::Pressed;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Resource, Default)]
pub struct ManualSignalingResource {
    pub session: Option<ManualSignalingSession>,
    pub last_diag: Option<InternetIceDiagnostics>,
    pub fallback: ConnectionFallbackManager,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateInternetField {
    None,
    RoomName,
    StunServer,
    ReplyInput,
}

#[derive(Resource, Clone, Debug)]
pub struct InternetUiState {
    pub menu_index: usize,
    pub host_btn_cursor: usize,
    pub guest_btn_cursor: usize,
    pub room_name: String,
    pub bind_mode: BindMode,
    pub input_delay: usize,
    pub max_prediction: usize,
    pub invite_ttl_secs: u64,
    pub stun_enabled: bool,
    pub stun_server: String,
    pub stun_consented: bool,
    pub pasted_reply: String,
    pub pasted_invite: String,
    pub active_field: CreateInternetField,
    pub editing_text: bool,
    pub show_invite_preview: bool,
    pub show_reply_preview: bool,
    pub show_advanced: bool,
    pub show_tech_details: bool,
    pub host_status: Option<(String, bool)>,
    pub guest_status: Option<(String, bool)>,
    pub next_generation: u32,
    pub active_role: InternetRole,
    pub selected_iface_idx: usize,
    pub selected_virt_idx: usize,
    pub fallback_menu_index: usize,
    pub fallback_status: Option<(String, bool)>,
    pub auto_cleanup_code_files: bool,
}

impl Default for InternetUiState {
    fn default() -> Self {
        Self {
            menu_index: 0,
            host_btn_cursor: 0,
            guest_btn_cursor: 0,
            room_name: "Internet Room".to_string(),
            bind_mode: BindMode::AllInterfaces,
            input_delay: 2,
            max_prediction: 8,
            invite_ttl_secs: DEFAULT_INVITE_TTL_SECS,
            stun_enabled: false,
            stun_server: String::new(),
            stun_consented: false,
            pasted_reply: String::new(),
            pasted_invite: String::new(),
            active_field: CreateInternetField::None,
            editing_text: false,
            show_invite_preview: false,
            show_reply_preview: false,
            show_advanced: false,
            show_tech_details: false,
            host_status: None,
            guest_status: None,
            next_generation: 1,
            active_role: InternetRole::Host,
            selected_iface_idx: 0,
            selected_virt_idx: 0,
            fallback_menu_index: 0,
            fallback_status: None,
            auto_cleanup_code_files: true,
        }
    }
}

impl InternetUiState {
    pub fn sync_from_settings(&mut self, settings: &SettingsConfig) {
        self.input_delay = settings.network.input_delay;
        self.max_prediction = settings.network.max_prediction_window;
        self.stun_enabled = settings.network.stun_enabled;
        if self.stun_server.is_empty() && !settings.network.stun_server.is_empty() {
            self.stun_server = settings.network.stun_server.clone();
        }
        self.stun_consented = settings.network.stun_consented;
    }

    fn build_stun_config(&self) -> StunServerConfig {
        if !self.stun_enabled || self.stun_server.trim().is_empty() {
            StunServerConfig::disabled()
        } else {
            StunServerConfig::with_servers(
                vec![self.stun_server.trim().to_string()],
                self.stun_consented,
            )
        }
    }

    fn bind_socket_addr(&self) -> SocketAddr {
        match self.bind_mode {
            BindMode::AllInterfaces => SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0),
            BindMode::LocalhostOnly => SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        }
    }
}

#[derive(SystemParam)]
pub struct InternetAudioCatalogParam<'w> {
    pub audio_cfg: Res<'w, AudioConfigResource>,
    pub audio_handles: Option<Res<'w, AudioHandlesResource>>,
    pub catalog: Option<Res<'w, AssetCatalogResource>>,
}

fn default_invite_file_path() -> PathBuf {
    SettingsConfig::default_diagnostics_dir().join("internet_invite_code.txt")
}

fn default_reply_file_path() -> PathBuf {
    SettingsConfig::default_diagnostics_dir().join("internet_reply_code.txt")
}

fn write_code_fallback_file(path: &PathBuf, code: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir '{}': {e}", parent.display()))?;
    }
    fs::write(path, format!("{code}\n")).map_err(|e| format!("write '{}': {e}", path.display()))
}

fn read_code_fallback_file(path: &PathBuf) -> Result<String, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read '{}': {e}", path.display()))?;
    let cleaned = normalize_connection_code_paste(&raw);
    if cleaned.is_empty() {
        return Err(format!("file '{}' is empty", path.display()));
    }
    Ok(cleaned)
}

pub fn cleanup_manual_signaling_files() -> usize {
    let mut removed = 0usize;
    for path in [default_invite_file_path(), default_reply_file_path()] {
        if path.exists() {
            // Overwrite credential file contents cleanly before unlinking.
            let _ = fs::write(&path, b"");
            if fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

fn redacted_code_summary(code: &str, fp: Option<&str>, reveal: bool) -> String {
    if reveal {
        let head: String = code.chars().take(36).collect();
        let tail: String = code
            .chars()
            .rev()
            .take(16)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        format!(
            "{} chars | fp={}: {head}...{tail}",
            code.len(),
            fp.unwrap_or("?"),
        )
    } else {
        format!(
            "[MASKED — {} chars ready | local fp={}] (Copy to share or Toggle Show/Hide)",
            code.len(),
            fp.unwrap_or("?")
        )
    }
}

fn friendly_connection_status(
    sess: Option<&ManualSignalingSession>,
    role: InternetRole,
) -> &'static str {
    let Some(s) = sess else {
        return "Idle (click Create Invite to begin)";
    };
    match s.state() {
        ManualSignalingState::Idle => "Preparing connection...",
        ManualSignalingState::GatheringCandidates => "Preparing connection...",
        ManualSignalingState::InviteReady => "Ready — copy Invite & send privately to your friend.",
        ManualSignalingState::WaitingForReply => "Waiting for your friend's Reply Code...",
        ManualSignalingState::ProcessingInvite => "Preparing Reply...",
        ManualSignalingState::ReplyReady => "Reply ready — copy & send privately to your Host.",
        ManualSignalingState::CheckingConnectivity => match role {
            InternetRole::Host => "Checking connection...",
            InternetRole::Guest => "Waiting for your friend / checking connection...",
        },
        ManualSignalingState::Authenticating => "Securing connection (Noise_XX mutual auth)...",
        ManualSignalingState::Connected => "Connected!",
        ManualSignalingState::Expired => "Invitation expired — create a new Invitation.",
        ManualSignalingState::Cancelled => "Connection cancelled.",
        ManualSignalingState::Failed(_) => "Connection failed — review status or try Fallback.",
    }
}

fn apply_typing_text(
    keys: &ButtonInput<KeyCode>,
    field: &mut String,
    max_len: usize,
    allow_spaces: bool,
) {
    if keys.just_pressed(KeyCode::Backspace) {
        field.pop();
        return;
    }
    if field.len() >= max_len {
        return;
    }
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let mut push_ch = |ch: char| {
        if field.len() < max_len {
            field.push(ch);
        }
    };
    if allow_spaces && keys.just_pressed(KeyCode::Space) {
        push_ch(' ');
    }
    if keys.just_pressed(KeyCode::Period) {
        push_ch('.');
    }
    if keys.just_pressed(KeyCode::Minus) {
        push_ch(if shift { '_' } else { '-' });
    }
    if keys.just_pressed(KeyCode::Semicolon) && shift {
        push_ch(':');
    }
    for (kc, lo, hi) in [
        (KeyCode::Digit0, '0', ')'),
        (KeyCode::Digit1, '1', '!'),
        (KeyCode::Digit2, '2', '@'),
        (KeyCode::Digit3, '3', '#'),
        (KeyCode::Digit4, '4', '$'),
        (KeyCode::Digit5, '5', '%'),
        (KeyCode::Digit6, '6', '^'),
        (KeyCode::Digit7, '7', '&'),
        (KeyCode::Digit8, '8', '*'),
        (KeyCode::Digit9, '9', '('),
    ] {
        if keys.just_pressed(kc) {
            push_ch(if shift { hi } else { lo });
        }
    }
    for (kc, lower) in [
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
    ] {
        if keys.just_pressed(kc) {
            push_ch(if shift {
                lower.to_ascii_uppercase()
            } else {
                lower
            });
        }
    }
}

fn spawn_compact_btn(
    parent: &mut ChildSpawnerCommands,
    comp: impl Component,
    label: &str,
    primary: bool,
    danger: bool,
) {
    let kind = if danger {
        ActionButtonKind::Danger
    } else if primary {
        ActionButtonKind::Primary
    } else {
        ActionButtonKind::Standard
    };
    spawn_action_button(parent, comp, label, None, kind, false);
}

// ---------- 1. Experimental Internet P2P Menu ----------

#[derive(Component)]
pub struct InternetMenuBtn(pub usize);

const INTERNET_MENU_ITEMS: [(&str, &str); 5] = [
    (
        "CREATE INTERNET ROOM (HOST)",
        "Create invite -> copy to friend -> paste Reply -> fight",
    ),
    (
        "JOIN INTERNET ROOM (GUEST)",
        "Paste friend's invite -> generate & copy Reply -> connect",
    ),
    (
        "NETWORK SETTINGS (STUN OPT-IN)",
        "Configure Netcode delay, ports & explicit STUN server consent",
    ),
    (
        "CONNECTION DIAGNOSTICS",
        "Inspect STUN/ICE/Noise/Signaling state & export report",
    ),
    ("BACK TO MULTIPLAYER MENU", "Return to Online Menu"),
];

pub fn setup_internet_p2p_menu(
    mut commands: Commands,
    mut inet_ui: ResMut<InternetUiState>,
    settings: Res<SettingsConfig>,
    mut text_focus: Option<ResMut<UiTextFocus>>,
) {
    if let Some(ref mut tf) = text_focus {
        tf.active = false;
    }
    inet_ui.editing_text = false;
    inet_ui.menu_index = 0;
    inet_ui.sync_from_settings(&settings);

    commands
        .spawn((
            screen_root_bundle(AppState::InternetP2pMenu),
            BackgroundColor(BG_SCREEN),
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                padding: UiRect::all(Val::Px(18.0)),
                row_gap: Val::Px(10.0),
                ..default()
            })
            .with_children(|col| {
                spawn_title_banner(
                    col,
                    "INTERNET P2P — EXPERIMENTAL (NO TERMINAL NEEDED)",
                    Some("Zero-cost P2P: Exchanges private Invite/Reply codes over chat. Direct STUN/ICE + Noise_XX encryption (no relay configured)."),
                );

                spawn_panel_card(col, 580.0, ACCENT_BORDER_BLUE, 14.0, 8.0).with_children(|card| {
                    for (idx, (title, sub)) in INTERNET_MENU_ITEMS.iter().enumerate() {
                        spawn_action_button(
                            card,
                            InternetMenuBtn(idx),
                            title,
                            Some(sub),
                            if idx < 2 {
                                ActionButtonKind::Primary
                            } else {
                                ActionButtonKind::Standard
                            },
                            true,
                        );
                    }
                });

                spawn_tooltip_footer(
                    col,
                    "W/S or Up/Down: Select | Enter / Click: Open | Esc: Back",
                );
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_internet_p2p_menu(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut inet_ui: ResMut<InternetUiState>,
    mut mp_ui: ResMut<MultiplayerUiState>,
    mut sig_res: ResMut<ManualSignalingResource>,
    audio: InternetAudioCatalogParam,
    mut next_state: ResMut<NextState<AppState>>,
    mut btn_q: Query<(
        Ref<Hovered>,
        Option<Ref<Pressed>>,
        &InternetMenuBtn,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        if let Some(mut s) = sig_res.session.take() {
            s.cancel();
        }
        next_state.set(AppState::MultiplayerMenu);
        return;
    }

    let total = INTERNET_MENU_ITEMS.len();
    if keys.just_pressed(KeyCode::KeyW) || keys.just_pressed(KeyCode::ArrowUp) {
        inet_ui.menu_index = step_wrap(inet_ui.menu_index, total, -1);
        play_ui_sfx(
            &mut commands,
            &audio.audio_cfg,
            audio.audio_handles.as_deref(),
            "menu_select",
        );
    } else if keys.just_pressed(KeyCode::KeyS) || keys.just_pressed(KeyCode::ArrowDown) {
        inet_ui.menu_index = step_wrap(inet_ui.menu_index, total, 1);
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
        Some(inet_ui.menu_index)
    } else {
        None
    };

    for (hovered, pressed, btn, mut bg, mut border) in &mut btn_q {
        let is_hovered = hovered.get();
        if was_pressed(pressed) {
            inet_ui.menu_index = btn.0;
            activate = Some(btn.0);
        } else if hover_newly_entered(hovered) && inet_ui.menu_index != btn.0 {
            inet_ui.menu_index = btn.0;
            play_ui_sfx(
                &mut commands,
                &audio.audio_cfg,
                audio.audio_handles.as_deref(),
                "menu_select",
            );
        }
        let sel = inet_ui.menu_index == btn.0;
        let role = if btn.0 < 2 {
            MenuButtonRole::Primary
        } else {
            MenuButtonRole::Standard
        };
        apply_button_style(&mut bg, &mut border, role, sel, is_hovered);
    }

    if let Some(idx) = activate {
        play_ui_sfx(
            &mut commands,
            &audio.audio_cfg,
            audio.audio_handles.as_deref(),
            "menu_enter",
        );
        match idx {
            0 => next_state.set(AppState::CreateInternetRoom),
            1 => next_state.set(AppState::JoinInternetRoom),
            2 => {
                mp_ui.return_from_net_settings = AppState::InternetP2pMenu;
                next_state.set(AppState::NetworkSettings);
            }
            3 => {
                mp_ui.return_from_diagnostics = AppState::InternetP2pMenu;
                next_state.set(AppState::ConnectionDiagnostics);
            }
            4 => {
                if let Some(mut s) = sig_res.session.take() {
                    s.cancel();
                }
                next_state.set(AppState::MultiplayerMenu);
            }
            _ => {}
        }
    }
}

// ---------- 2. Create Internet Room (Host) ----------

#[derive(Component)]
pub struct CreateInetBtn(pub usize);

#[derive(Component)]
pub struct CreateInetSummaryText;

#[derive(Component)]
pub struct CreateInetStatusText;

#[derive(Component)]
pub struct CreateInetTechText;

#[derive(Component)]
pub struct CreateInetAdvancedRow;

const HOST_NAV_ORDER: [usize; 10] = [
    0,  // Edit Room Name
    8,  // Create Invite
    9,  // Copy Invite
    12, // Paste Reply
    14, // Connect
    18, // Clear Reply
    11, // Toggle Show/Hide
    19, // Toggle Advanced
    20, // Toggle Tech Details
    16, // Back
];

pub fn setup_create_internet_room(
    mut commands: Commands,
    mut inet_ui: ResMut<InternetUiState>,
    mut sig_res: ResMut<ManualSignalingResource>,
    settings: Res<SettingsConfig>,
    mut text_focus: Option<ResMut<UiTextFocus>>,
) {
    if let Some(mut old) = sig_res.session.take() {
        old.cancel();
    }
    sig_res.fallback.refresh_adapters();
    inet_ui.active_role = InternetRole::Host;
    inet_ui.sync_from_settings(&settings);
    inet_ui.pasted_reply.clear();
    inet_ui.host_status = None;
    inet_ui.show_invite_preview = false;
    inet_ui.active_field = CreateInternetField::None;
    inet_ui.editing_text = false;
    inet_ui.host_btn_cursor = 1; // CREATE INVITE
    if let Some(ref mut tf) = text_focus {
        tf.active = false;
    }

    commands
        .spawn((
            screen_root_bundle(AppState::CreateInternetRoom),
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
                spawn_title_banner(
                    col,
                    "CREATE INTERNET ROOM (HOST — EXPERIMENTAL P2P)",
                    Some("Share Invite privately ONLY with your friend (codes carry IP & ICE info). External STUN requires explicit Consent."),
                );

                spawn_panel_card(col, 760.0, ACCENT_BORDER_BLUE, 10.0, 6.0).with_children(|card| {
                    spawn_step_progress_bar(
                        card,
                        &["Room Name", "Create Invite", "Copy & Send", "Paste Reply", "Connect"],
                        1,
                    );

                    card.spawn((
                        CreateInetSummaryText,
                        Text::new("Loading host settings..."),
                        TextFont {
                            font_size: FontSize::Px(FONT_BODY),
                            ..default()
                        },
                        TextColor(TEXT_PRIMARY),
                    ));

                    // Primary guided action bar
                    card.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(6.0),
                        row_gap: Val::Px(5.0),
                        ..default()
                    })
                    .with_children(|r| {
                        spawn_compact_btn(r, CreateInetBtn(0), "1. EDIT ROOM NAME", false, false);
                        spawn_compact_btn(r, CreateInetBtn(8), "2. CREATE INVITE", true, false);
                        spawn_compact_btn(r, CreateInetBtn(9), "3. COPY INVITE", false, false);
                        spawn_compact_btn(r, CreateInetBtn(12), "4. PASTE REPLY", false, false);
                        spawn_compact_btn(r, CreateInetBtn(14), "5. CONNECT", true, false);
                        spawn_compact_btn(r, CreateInetBtn(18), "CLEAR REPLY", false, false);
                        spawn_compact_btn(r, CreateInetBtn(11), "SHOW/HIDE CODE", false, false);
                        spawn_compact_btn(r, CreateInetBtn(10), "EXPORT FILE", false, false);
                        spawn_compact_btn(r, CreateInetBtn(13), "IMPORT REPLY FILE", false, false);
                        spawn_compact_btn(r, CreateInetBtn(19), "ADVANCED SETTINGS", false, false);
                        spawn_compact_btn(r, CreateInetBtn(20), "TECHNICAL DETAILS", false, false);
                        spawn_compact_btn(r, CreateInetBtn(15), "CANCEL / RESET", false, true);
                        spawn_compact_btn(r, CreateInetBtn(17), "FALLBACK OPTIONS", false, false);
                        spawn_compact_btn(r, CreateInetBtn(16), "BACK", false, false);
                    });

                    // Collapsible Advanced Settings row
                    card.spawn((
                        CreateInetAdvancedRow,
                        Node {
                            display: if inet_ui.show_advanced {
                                Display::Flex
                            } else {
                                Display::None
                            },
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(6.0),
                            row_gap: Val::Px(5.0),
                            padding: UiRect::all(Val::Px(6.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(BG_PANEL_DARK),
                        BorderColor::all(ACCENT_BORDER_BLUE),
                    ))
                    .with_children(|adv| {
                        spawn_compact_btn(adv, CreateInetBtn(1), "BIND MODE", false, false);
                        spawn_compact_btn(adv, CreateInetBtn(2), "INPUT DELAY +/-", false, false);
                        spawn_compact_btn(adv, CreateInetBtn(3), "PRED WINDOW +/-", false, false);
                        spawn_compact_btn(adv, CreateInetBtn(4), "INVITE TTL +/-", false, false);
                        spawn_compact_btn(adv, CreateInetBtn(5), "STUN ENABLE", false, false);
                        spawn_compact_btn(adv, CreateInetBtn(6), "EDIT STUN SERVER", false, false);
                        spawn_compact_btn(adv, CreateInetBtn(7), "STUN CONSENT", false, false);
                    });

                    card.spawn((
                        CreateInetTechText,
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(FONT_TINY),
                            ..default()
                        },
                        TextColor(TEXT_SECONDARY),
                    ));

                    spawn_status_banner(
                        card,
                        CreateInetStatusText,
                        "Preparing connection: click CREATE INVITE to start.",
                        false,
                    );
                });

                spawn_tooltip_footer(
                    col,
                    "Up/Down or W/S: Navigate | Enter: Activate | Tab: Toggle Text Editing | Esc: Back",
                );
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_create_internet_room(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut inet_ui: ResMut<InternetUiState>,
    mut sig_res: ResMut<ManualSignalingResource>,
    mut lobby_res: ResMut<LobbyRuntimeResource>,
    mut mp_ui: ResMut<MultiplayerUiState>,
    audio: InternetAudioCatalogParam,
    mut text_focus: Option<ResMut<UiTextFocus>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut btn_q: Query<(
        Ref<Hovered>,
        Option<Ref<Pressed>>,
        &CreateInetBtn,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut adv_row_q: Query<&mut Node, With<CreateInetAdvancedRow>>,
    mut summary_q: Query<
        &mut Text,
        (
            With<CreateInetSummaryText>,
            Without<CreateInetStatusText>,
            Without<CreateInetTechText>,
        ),
    >,
    mut tech_q: Query<
        &mut Text,
        (
            With<CreateInetTechText>,
            Without<CreateInetSummaryText>,
            Without<CreateInetStatusText>,
        ),
    >,
    mut status_q: Query<
        &mut Text,
        (
            With<CreateInetStatusText>,
            Without<CreateInetSummaryText>,
            Without<CreateInetTechText>,
        ),
    >,
) {
    let now_s = current_unix_timestamp_secs();

    if keys.just_pressed(KeyCode::Escape) {
        if inet_ui.editing_text {
            inet_ui.editing_text = false;
            inet_ui.active_field = CreateInternetField::None;
            if let Some(ref mut tf) = text_focus {
                tf.active = false;
            }
            return;
        }
        if let Some(ref mut tf) = text_focus {
            tf.active = false;
        }
        if let Some(mut s) = sig_res.session.take() {
            s.cancel();
        }
        next_state.set(AppState::InternetP2pMenu);
        return;
    }

    let can_edit_config = sig_res.session.is_none()
        || matches!(
            sig_res.session.as_ref().map(ManualSignalingSession::state),
            Some(
                ManualSignalingState::Expired
                    | ManualSignalingState::Cancelled
                    | ManualSignalingState::Failed(_)
            )
        );
    if inet_ui.editing_text && !can_edit_config {
        inet_ui.editing_text = false;
        inet_ui.active_field = CreateInternetField::None;
    }

    if let Some(ref mut tf) = text_focus {
        tf.active = inet_ui.editing_text;
    }

    if inet_ui.editing_text {
        if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Tab) {
            inet_ui.editing_text = false;
            inet_ui.active_field = CreateInternetField::None;
            if let Some(ref mut tf) = text_focus {
                tf.active = false;
            }
        } else {
            match inet_ui.active_field {
                CreateInternetField::RoomName if can_edit_config => {
                    apply_typing_text(&keys, &mut inet_ui.room_name, 32, true);
                }
                CreateInternetField::StunServer if can_edit_config => {
                    apply_typing_text(&keys, &mut inet_ui.stun_server, 96, false);
                }
                _ => {}
            }
        }
    } else if keys.just_pressed(KeyCode::Tab) && can_edit_config {
        inet_ui.editing_text = true;
        inet_ui.active_field = CreateInternetField::RoomName;
        if let Some(ref mut tf) = text_focus {
            tf.active = true;
        }
    }

    // Non-blocking poll on active ManualSignalingSession
    let now_inst = Instant::now();
    let mut pending_diag: Option<InternetIceDiagnostics> = None;
    let mut clear_session = false;
    let mut goto_fallback = false;
    let mut direct_failure: Option<(ConnectionFailureCategory, String)> = None;
    let mut connected_lobby: Option<LanLobbyRuntime> = None;
    let active_path_label = sig_res.fallback.active_path.label();
    let mut fallback_connected = false;
    if let Some(ref mut sess) = sig_res.session {
        let st = sess.poll(now_inst, now_s).clone();
        pending_diag = Some(sess.diagnostics_snapshot(now_s));
        match st {
            ManualSignalingState::Connected => match sess.take_connected_transport() {
                Ok((sec, info)) => {
                    fallback_connected = true;
                    if inet_ui.auto_cleanup_code_files {
                        let _ = cleanup_manual_signaling_files();
                    }
                    let cid = info.connection_id;
                    let room_name = info.room_name.clone();
                    let label = format!("{active_path_label} ({})", info.selected_path.label());
                    pending_diag = Some(sess.diagnostics_snapshot(now_s));
                    clear_session = true;
                    match LanLobbyRuntime::host_new_with_transport(
                        Box::new(sec),
                        cid,
                        room_name,
                        inet_ui.input_delay,
                        inet_ui.max_prediction,
                        Duration::from_millis(12_000),
                        "ichigo".to_string(),
                        "naruto".to_string(),
                        "shuangji".to_string(),
                        Some("kon".to_string()),
                        Some("uryuu".to_string()),
                    ) {
                        Ok(mut lobby) => {
                            lobby.set_transport_label(label);
                            connected_lobby = Some(lobby);
                        }
                        Err(e) => {
                            inet_ui.host_status = Some((format!("Lobby error: {e}"), true));
                        }
                    }
                }
                Err(e) => {
                    inet_ui.host_status = Some((e.user_message(), true));
                }
            },
            ManualSignalingState::Failed(err) => {
                let msg = err.user_message();
                let cat = ConnectionFailureCategory::from_signaling_error(&err);
                if matches!(
                    err,
                    ManualSignalingError::DirectP2pUnavailable
                        | ManualSignalingError::IceConnectivityFailed(_)
                        | ManualSignalingError::StunServerUnavailable(_)
                ) {
                    direct_failure = Some((cat, msg.clone()));
                    goto_fallback = true;
                }
                inet_ui.host_status = Some((msg, true));
            }
            ManualSignalingState::Expired => {
                inet_ui.host_status = Some((
                    "Invitation expired! Click 2. CREATE INVITE to start a fresh invitation."
                        .into(),
                    true,
                ));
            }
            _ => {}
        }
    }
    if fallback_connected {
        sig_res.fallback.mark_connected(now_inst);
    }
    if let Some((cat, msg)) = direct_failure {
        sig_res.fallback.record_direct_failure(now_inst, cat, msg);
    }
    if let Some(d) = pending_diag {
        sig_res.last_diag = Some(d);
    }
    if clear_session {
        sig_res.session = None;
    }
    if goto_fallback {
        if let Some(mut old) = sig_res.session.take() {
            old.cancel();
        }
        if let Some(ref mut tf) = text_focus {
            tf.active = false;
        }
        inet_ui.editing_text = false;
        inet_ui.active_role = InternetRole::Host;
        next_state.set(AppState::InternetFallback);
        return;
    }
    if let Some(lobby) = connected_lobby {
        if let Some(ref mut tf) = text_focus {
            tf.active = false;
        }
        inet_ui.editing_text = false;
        lobby_res.0 = Some(lobby);
        mp_ui.post_match_status = None;
        next_state.set(AppState::RoomLobby);
        return;
    }

    // Keyboard navigation across Host action buttons when not actively typing
    let mut action: Option<usize> = None;
    if !inet_ui.editing_text {
        let up = keys.just_pressed(KeyCode::KeyW)
            || keys.just_pressed(KeyCode::ArrowUp)
            || keys.just_pressed(KeyCode::ArrowLeft);
        let down = keys.just_pressed(KeyCode::KeyS)
            || keys.just_pressed(KeyCode::ArrowDown)
            || keys.just_pressed(KeyCode::ArrowRight);
        if up {
            inet_ui.host_btn_cursor = step_wrap(inet_ui.host_btn_cursor, HOST_NAV_ORDER.len(), -1);
        } else if down {
            inet_ui.host_btn_cursor = step_wrap(inet_ui.host_btn_cursor, HOST_NAV_ORDER.len(), 1);
        }
        if keys.just_pressed(KeyCode::Enter) {
            action = HOST_NAV_ORDER.get(inet_ui.host_btn_cursor).copied();
        }
    }

    for (hovered, pressed, btn, mut bg, mut border) in &mut btn_q {
        let is_hovered = hovered.get();
        if was_pressed(pressed) {
            action = Some(btn.0);
            if let Some(pos) = HOST_NAV_ORDER.iter().position(|&id| id == btn.0) {
                inet_ui.host_btn_cursor = pos;
            }
        } else if !inet_ui.editing_text && hover_newly_entered(hovered) {
            if let Some(pos) = HOST_NAV_ORDER.iter().position(|&id| id == btn.0) {
                inet_ui.host_btn_cursor = pos;
            }
        }
        let selected = HOST_NAV_ORDER
            .get(inet_ui.host_btn_cursor)
            .is_some_and(|&id| id == btn.0);
        let role = if matches!(btn.0, 8 | 14) {
            MenuButtonRole::Primary
        } else if btn.0 == 15 {
            MenuButtonRole::Danger
        } else {
            MenuButtonRole::Standard
        };
        apply_button_style(&mut bg, &mut border, role, selected, is_hovered);
    }

    for mut adv_node in &mut adv_row_q {
        adv_node.display = if inet_ui.show_advanced {
            Display::Flex
        } else {
            Display::None
        };
    }

    if let Some(act) = action {
        play_ui_sfx(
            &mut commands,
            &audio.audio_cfg,
            audio.audio_handles.as_deref(),
            "menu_select",
        );
        match act {
            0 => {
                if can_edit_config {
                    inet_ui.active_field = CreateInternetField::RoomName;
                    inet_ui.editing_text = true;
                }
            }
            1 if can_edit_config => inet_ui.bind_mode = inet_ui.bind_mode.toggle(),
            2 if can_edit_config => {
                inet_ui.input_delay = match inet_ui.input_delay {
                    0 => 2,
                    2 => 4,
                    _ => 0,
                };
            }
            3 if can_edit_config => {
                inet_ui.max_prediction = match inet_ui.max_prediction {
                    4 => 6,
                    6 => 8,
                    _ => 4,
                };
            }
            4 if can_edit_config => {
                inet_ui.invite_ttl_secs = match inet_ui.invite_ttl_secs {
                    600 => 1800,
                    1800 => 3600,
                    _ => 600,
                };
            }
            5 if can_edit_config => {
                inet_ui.stun_enabled = !inet_ui.stun_enabled;
                if !inet_ui.stun_enabled {
                    inet_ui.stun_consented = false;
                }
            }
            6 => {
                if can_edit_config {
                    inet_ui.active_field = CreateInternetField::StunServer;
                    inet_ui.editing_text = true;
                }
            }
            7 if can_edit_config => {
                inet_ui.stun_consented = !inet_ui.stun_consented;
                if inet_ui.stun_consented {
                    inet_ui.stun_enabled = true;
                }
            }
            8 => {
                inet_ui.editing_text = false;
                if let Some(mut old) = sig_res.session.take() {
                    inet_ui.next_generation = old.next_generation();
                    old.cancel();
                }
                let allow_lo = inet_ui.bind_mode == BindMode::LocalhostOnly;
                let mut cfg = if sig_res.fallback.user_confirmed_fallback {
                    match sig_res.fallback.build_host_config(
                        inet_ui.room_name.clone(),
                        0,
                        inet_ui.build_stun_config(),
                        inet_ui.next_generation,
                        allow_lo,
                    ) {
                        Ok(c) => c,
                        Err(e) => {
                            inet_ui.host_status = Some((e, true));
                            return;
                        }
                    }
                } else {
                    let mut c = ManualHostConfig::new(
                        inet_ui.room_name.clone(),
                        inet_ui.bind_socket_addr(),
                    );
                    c.stun_config = inet_ui.build_stun_config();
                    c.invite_ttl_secs = inet_ui.invite_ttl_secs;
                    c.connection_generation = inet_ui.next_generation;
                    c
                };
                cfg.invite_ttl_secs = inet_ui.invite_ttl_secs;
                cfg.connection_generation = inet_ui.next_generation;
                match ManualSignalingSession::host_start_invite_at(cfg, now_s) {
                    Ok(sess) => {
                        inet_ui.next_generation = sess.next_generation();
                        inet_ui.pasted_reply.clear();
                        sig_res.last_diag = Some(sess.diagnostics_snapshot(now_s));
                        sig_res.session = Some(sess);
                        inet_ui.host_status = Some((
                            "Created Invite session. Click COPY INVITE to copy it for your friend."
                                .into(),
                            false,
                        ));
                    }
                    Err(e) => inet_ui.host_status = Some((e.user_message(), true)),
                }
            }
            9 => {
                if let Some(ref mut sess) = sig_res.session {
                    if let Some(code) = sess.invite_code().map(str::to_string) {
                        sess.mark_waiting_for_reply();
                        match write_clipboard_text(&code) {
                            Ok(()) => {
                                inet_ui.host_status = Some((
                                    format!(
                                        "Copied Invite Code ({} chars)! Send privately to your friend.",
                                        code.len()
                                    ),
                                    false,
                                ));
                            }
                            Err(_) => {
                                inet_ui.host_status = Some((
                                    format!(
                                        "Clipboard copy failed ({} chars not in OS clipboard). Click EXPORT FILE instead.",
                                        code.len()
                                    ),
                                    true,
                                ));
                            }
                        }
                    } else {
                        inet_ui.host_status = Some((
                            "Invite Code is not ready yet (preparing or expired).".into(),
                            true,
                        ));
                    }
                } else {
                    inet_ui.host_status = Some(("Click 2. CREATE INVITE first.".into(), true));
                }
            }
            10 => {
                if let Some(ref mut sess) = sig_res.session {
                    if let Some(code) = sess.invite_code().map(str::to_string) {
                        sess.mark_waiting_for_reply();
                        let p = default_invite_file_path();
                        match write_code_fallback_file(&p, &code) {
                            Ok(()) => {
                                inet_ui.host_status = Some((
                                    format!("Exported Invite Code to {}", p.display()),
                                    false,
                                ));
                            }
                            Err(e) => inet_ui.host_status = Some((e, true)),
                        }
                    }
                }
            }
            11 => inet_ui.show_invite_preview = !inet_ui.show_invite_preview,
            12 => match read_clipboard_text() {
                Ok(text) => {
                    let normalized = normalize_connection_code_paste(&text);
                    match decode_reply_code(
                        &normalized,
                        sig_res.session.as_ref().map(|s| s.connection_generation()),
                        now_s,
                    ) {
                        Ok(ans) => {
                            inet_ui.pasted_reply = normalized;
                            inet_ui.host_status = Some((
                                format!(
                                    "Reply validated ({} chars | Friend fp={}). Click 5. CONNECT!",
                                    inet_ui.pasted_reply.len(),
                                    ans.validated.public_identity.short_fingerprint()
                                ),
                                false,
                            ));
                        }
                        Err(e) => inet_ui.host_status = Some((e.user_message(), true)),
                    }
                }
                Err(e) => inet_ui.host_status = Some((e, true)),
            },
            13 => {
                let p = default_reply_file_path();
                match read_code_fallback_file(&p) {
                    Ok(text) => match decode_reply_code(
                        &text,
                        sig_res.session.as_ref().map(|s| s.connection_generation()),
                        now_s,
                    ) {
                        Ok(ans) => {
                            inet_ui.pasted_reply = text;
                            inet_ui.host_status = Some((
                                format!(
                                    "Imported Reply file ({} chars | Friend fp={}). Click 5. CONNECT!",
                                    inet_ui.pasted_reply.len(),
                                    ans.validated.public_identity.short_fingerprint()
                                ),
                                false,
                            ));
                        }
                        Err(e) => inet_ui.host_status = Some((e.user_message(), true)),
                    },
                    Err(e) => inet_ui.host_status = Some((e, true)),
                }
            }
            14 => {
                if let Some(ref mut sess) = sig_res.session {
                    if inet_ui.pasted_reply.trim().is_empty() {
                        inet_ui.host_status = Some((
                            "Paste or import your friend's Reply Code before clicking CONNECT."
                                .into(),
                            true,
                        ));
                    } else {
                        match sess.host_import_reply_code(&inet_ui.pasted_reply, now_s) {
                            Ok(()) => {
                                inet_ui.host_status = Some((
                                    "Reply accepted — checking connection & securing Noise_XX..."
                                        .into(),
                                    false,
                                ));
                            }
                            Err(e) => inet_ui.host_status = Some((e.user_message(), true)),
                        }
                    }
                } else {
                    inet_ui.host_status = Some(("Click 2. CREATE INVITE first.".into(), true));
                }
            }
            15 => {
                if let Some(mut s) = sig_res.session.take() {
                    s.cancel();
                }
                let _ = cleanup_manual_signaling_files();
                inet_ui.pasted_reply.clear();
                inet_ui.editing_text = false;
                inet_ui.host_status = Some((
                    "Cancelled attempt and cleared session & temporary code files.".into(),
                    false,
                ));
            }
            16 => {
                if let Some(mut s) = sig_res.session.take() {
                    s.cancel();
                }
                let _ = cleanup_manual_signaling_files();
                inet_ui.editing_text = false;
                next_state.set(AppState::InternetP2pMenu);
                return;
            }
            17 => {
                if let Some(mut s) = sig_res.session.take() {
                    s.cancel();
                }
                sig_res.fallback.refresh_adapters();
                inet_ui.editing_text = false;
                inet_ui.active_role = InternetRole::Host;
                next_state.set(AppState::InternetFallback);
                return;
            }
            18 => {
                inet_ui.pasted_reply.clear();
                inet_ui.host_status = Some(("Cleared staged Reply Code.".into(), false));
            }
            19 => inet_ui.show_advanced = !inet_ui.show_advanced,
            20 => inet_ui.show_tech_details = !inet_ui.show_tech_details,
            _ => {}
        }
    }

    let (summary_text, tech_text) = {
        let typing_tag = if inet_ui.editing_text {
            match inet_ui.active_field {
                CreateInternetField::RoomName => " [TYPING ROOM NAME — Enter/Tab to finish]",
                CreateInternetField::StunServer => " [TYPING STUN SERVER — Enter/Tab to finish]",
                _ => "",
            }
        } else {
            ""
        };
        let conn_status = friendly_connection_status(sig_res.session.as_ref(), InternetRole::Host);
        let mut lines = vec![
            format!(
                "Room: [{}]{typing_tag}  |  Status: {conn_status}",
                inet_ui.room_name
            ),
            format!(
                "Path: {} ({})  |  STUN Discovery: {} (Consent: {})",
                sig_res.fallback.active_path.label(),
                sig_res
                    .fallback
                    .selected_adapter_name
                    .as_deref()
                    .unwrap_or("Auto"),
                if inet_ui.stun_enabled {
                    "ON"
                } else {
                    "OFF (Local/Direct IP)"
                },
                if inet_ui.stun_consented { "YES" } else { "NO" },
            ),
        ];
        let mut tech_lines = Vec::new();
        if let Some(ref sess) = sig_res.session {
            let rem = sess
                .remaining_ttl_secs(now_s)
                .map(|s| format!("{s}s ({}m)", s / 60))
                .unwrap_or_else(|| "N/A".into());
            let invite_preview = sess
                .invite_code()
                .map(|c| {
                    redacted_code_summary(
                        c,
                        sess.local_peer_fingerprint().as_deref(),
                        inet_ui.show_invite_preview,
                    )
                })
                .unwrap_or_else(|| "Preparing connection...".to_string());
            lines.push(format!(
                "Invite Code: {invite_preview}  |  Expires in: {rem}"
            ));
            if let Some(fp) = sess.remote_peer_fingerprint() {
                lines.push(format!(
                    "Friend Verification Fingerprint: {fp} (confirm privately with friend)"
                ));
            }
            if inet_ui.show_tech_details {
                let diag = sess.diagnostics_snapshot(now_s);
                let tb = sess.timing_breakdown(now_inst, now_s);
                tech_lines.push(format!(
                    "Tech — STUN: {} (RTT {:?}) | ICE: {} ({}) | Noise_XX: {} | Gen #{} | NAT Mapping: {}",
                    diag.stun_status,
                    diag.stun_rtt_ms,
                    diag.pair_check_status,
                    diag.selected_transport_path,
                    diag.noise_auth_status,
                    diag.connection_generation,
                    tb.nat_mapping_status,
                ));
                tech_lines.push(format!(
                    "Timers — Code TTL: {}s | Exchange Wait Window: {}s | ICE Active Timeout: {}ms | Candidates: {}",
                    tb.code_ttl_secs, tb.exchange_wait_window_secs, tb.ice_active_timeout_ms, diag.candidate_count
                ));
            }
        } else if inet_ui.show_tech_details {
            tech_lines.push(format!(
                "Advanced — Bind: {} | Delay: {}f | Pred Window: {}f | TTL: {}m | STUN Server: [{}]",
                inet_ui.bind_mode.label(),
                inet_ui.input_delay,
                inet_ui.max_prediction,
                inet_ui.invite_ttl_secs / 60,
                if inet_ui.stun_server.is_empty() { "<none>" } else { inet_ui.stun_server.as_str() }
            ));
        }
        if !inet_ui.pasted_reply.is_empty() {
            lines.push(format!(
                "Staged Reply: {} chars (click 5. CONNECT)",
                inet_ui.pasted_reply.len()
            ));
        }
        (lines.join("\n"), tech_lines.join("\n"))
    };
    for mut t in &mut summary_q {
        **t = summary_text.clone();
    }
    for mut t in &mut tech_q {
        **t = tech_text.clone();
    }
    for mut t in &mut status_q {
        let msg = inet_ui
            .host_status
            .as_ref()
            .map(|(m, _)| m.clone())
            .unwrap_or_else(|| {
                friendly_connection_status(sig_res.session.as_ref(), InternetRole::Host).into()
            });
        **t = msg;
    }
    let _ = catalog_check(&audio);
}

fn catalog_check(_audio: &InternetAudioCatalogParam) -> bool {
    _audio.catalog.is_some()
}

// ---------- 3. Join Internet Room (Guest) ----------

#[derive(Component)]
pub struct JoinInetBtn(pub usize);

#[derive(Component)]
pub struct JoinInetSummaryText;

#[derive(Component)]
pub struct JoinInetStatusText;

#[derive(Component)]
pub struct JoinInetTechText;

#[derive(Component)]
pub struct JoinInetAdvancedRow;

const GUEST_NAV_ORDER: [usize; 10] = [
    3,  // Paste Invite
    5,  // Generate Reply
    6,  // Copy Reply
    12, // Clear Input
    8,  // Toggle Show/Hide
    4,  // Import Invite File
    7,  // Export Reply File
    13, // Toggle Advanced
    14, // Toggle Tech Details
    10, // Back
];

pub fn setup_join_internet_room(
    mut commands: Commands,
    mut inet_ui: ResMut<InternetUiState>,
    mut sig_res: ResMut<ManualSignalingResource>,
    settings: Res<SettingsConfig>,
    text_focus: Option<ResMut<UiTextFocus>>,
) {
    if let Some(mut tf) = text_focus {
        tf.active = false;
    }
    if let Some(mut old) = sig_res.session.take() {
        old.cancel();
    }
    sig_res.fallback.refresh_adapters();
    inet_ui.active_role = InternetRole::Guest;
    inet_ui.sync_from_settings(&settings);
    inet_ui.pasted_invite.clear();
    inet_ui.guest_status = None;
    inet_ui.show_reply_preview = false;
    inet_ui.editing_text = false;
    inet_ui.guest_btn_cursor = 0; // PASTE INVITE

    commands
        .spawn((
            screen_root_bundle(AppState::JoinInternetRoom),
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
                spawn_title_banner(
                    col,
                    "JOIN INTERNET ROOM (GUEST — EXPERIMENTAL P2P)",
                    Some("Paste Host's Invite privately, verify Host Fingerprint, then generate & send Reply Code back."),
                );

                spawn_panel_card(col, 760.0, ACCENT_BORDER_BLUE, 10.0, 6.0).with_children(|card| {
                    spawn_step_progress_bar(
                        card,
                        &["Paste Invite", "Generate Reply", "Copy & Send", "Wait for Host"],
                        0,
                    );

                    card.spawn((
                        JoinInetSummaryText,
                        Text::new("Loading guest state..."),
                        TextFont {
                            font_size: FontSize::Px(FONT_BODY),
                            ..default()
                        },
                        TextColor(TEXT_PRIMARY),
                    ));

                    card.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(6.0),
                        row_gap: Val::Px(5.0),
                        ..default()
                    })
                    .with_children(|r| {
                        spawn_compact_btn(r, JoinInetBtn(3), "1. PASTE INVITE", true, false);
                        spawn_compact_btn(r, JoinInetBtn(5), "2. GENERATE REPLY", true, false);
                        spawn_compact_btn(r, JoinInetBtn(6), "3. COPY REPLY", false, false);
                        spawn_compact_btn(r, JoinInetBtn(12), "CLEAR INPUT", false, false);
                        spawn_compact_btn(r, JoinInetBtn(8), "SHOW/HIDE CODE", false, false);
                        spawn_compact_btn(r, JoinInetBtn(4), "IMPORT INVITE FILE", false, false);
                        spawn_compact_btn(r, JoinInetBtn(7), "EXPORT REPLY FILE", false, false);
                        spawn_compact_btn(r, JoinInetBtn(13), "ADVANCED SETTINGS", false, false);
                        spawn_compact_btn(r, JoinInetBtn(14), "TECHNICAL DETAILS", false, false);
                        spawn_compact_btn(r, JoinInetBtn(9), "CANCEL / RESET", false, true);
                        spawn_compact_btn(r, JoinInetBtn(11), "FALLBACK OPTIONS", false, false);
                        spawn_compact_btn(r, JoinInetBtn(10), "BACK", false, false);
                    });

                    card.spawn((
                        JoinInetAdvancedRow,
                        Node {
                            display: if inet_ui.show_advanced {
                                Display::Flex
                            } else {
                                Display::None
                            },
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(6.0),
                            row_gap: Val::Px(5.0),
                            padding: UiRect::all(Val::Px(6.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(BG_PANEL_DARK),
                        BorderColor::all(ACCENT_BORDER_BLUE),
                    ))
                    .with_children(|adv| {
                        spawn_compact_btn(adv, JoinInetBtn(0), "BIND MODE", false, false);
                        spawn_compact_btn(adv, JoinInetBtn(1), "STUN ENABLE", false, false);
                        spawn_compact_btn(adv, JoinInetBtn(2), "STUN CONSENT", false, false);
                    });

                    card.spawn((
                        JoinInetTechText,
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(FONT_TINY),
                            ..default()
                        },
                        TextColor(TEXT_SECONDARY),
                    ));

                    spawn_status_banner(
                        card,
                        JoinInetStatusText,
                        "Step 1: Paste or import Host's Invite Code.",
                        false,
                    );
                });

                spawn_tooltip_footer(
                    col,
                    "Up/Down or W/S: Select | Enter / Click: Activate | Esc: Back",
                );
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_join_internet_room(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut inet_ui: ResMut<InternetUiState>,
    mut sig_res: ResMut<ManualSignalingResource>,
    mut lobby_res: ResMut<LobbyRuntimeResource>,
    mut mp_ui: ResMut<MultiplayerUiState>,
    audio: InternetAudioCatalogParam,
    mut next_state: ResMut<NextState<AppState>>,
    mut btn_q: Query<(
        Ref<Hovered>,
        Option<Ref<Pressed>>,
        &JoinInetBtn,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut adv_row_q: Query<&mut Node, With<JoinInetAdvancedRow>>,
    mut summary_q: Query<
        &mut Text,
        (
            With<JoinInetSummaryText>,
            Without<JoinInetStatusText>,
            Without<JoinInetTechText>,
        ),
    >,
    mut tech_q: Query<
        &mut Text,
        (
            With<JoinInetTechText>,
            Without<JoinInetSummaryText>,
            Without<JoinInetStatusText>,
        ),
    >,
    mut status_q: Query<
        &mut Text,
        (
            With<JoinInetStatusText>,
            Without<JoinInetSummaryText>,
            Without<JoinInetTechText>,
        ),
    >,
) {
    let now_s = current_unix_timestamp_secs();

    if keys.just_pressed(KeyCode::Escape) {
        if let Some(mut s) = sig_res.session.take() {
            s.cancel();
        }
        next_state.set(AppState::InternetP2pMenu);
        return;
    }

    let now_inst = Instant::now();
    let mut pending_diag: Option<InternetIceDiagnostics> = None;
    let mut clear_session = false;
    let mut goto_fallback = false;
    let mut direct_failure: Option<(ConnectionFailureCategory, String)> = None;
    let mut connected_lobby: Option<LanLobbyRuntime> = None;
    let active_path_label = sig_res.fallback.active_path.label();
    let mut fallback_connected = false;
    if let Some(ref mut sess) = sig_res.session {
        let st = sess.poll(now_inst, now_s).clone();
        pending_diag = Some(sess.diagnostics_snapshot(now_s));
        match st {
            ManualSignalingState::Connected => match sess.take_connected_transport() {
                Ok((sec, info)) => {
                    fallback_connected = true;
                    if inet_ui.auto_cleanup_code_files {
                        let _ = cleanup_manual_signaling_files();
                    }
                    let peer_addr = info.peer_addr;
                    let label = format!("{active_path_label} ({})", info.selected_path.label());
                    pending_diag = Some(sess.diagnostics_snapshot(now_s));
                    clear_session = true;
                    match LanLobbyRuntime::guest_connecting_with_transport(
                        Box::new(sec),
                        peer_addr,
                        Duration::from_millis(12_000),
                    ) {
                        Ok(mut lobby) => {
                            lobby.set_transport_label(label);
                            connected_lobby = Some(lobby);
                        }
                        Err(e) => {
                            inet_ui.guest_status = Some((format!("Lobby error: {e}"), true));
                        }
                    }
                }
                Err(e) => inet_ui.guest_status = Some((e.user_message(), true)),
            },
            ManualSignalingState::Failed(err) => {
                let msg = err.user_message();
                let cat = ConnectionFailureCategory::from_signaling_error(&err);
                if matches!(
                    err,
                    ManualSignalingError::DirectP2pUnavailable
                        | ManualSignalingError::IceConnectivityFailed(_)
                        | ManualSignalingError::StunServerUnavailable(_)
                ) {
                    direct_failure = Some((cat, msg.clone()));
                    goto_fallback = true;
                }
                inet_ui.guest_status = Some((msg, true));
            }
            ManualSignalingState::Expired => {
                inet_ui.guest_status = Some((
                    "Host Invite expired. Request a new Invite Code from your friend.".into(),
                    true,
                ));
            }
            _ => {}
        }
    }
    if fallback_connected {
        sig_res.fallback.mark_connected(now_inst);
    }
    if let Some((cat, msg)) = direct_failure {
        sig_res.fallback.record_direct_failure(now_inst, cat, msg);
    }
    if let Some(d) = pending_diag {
        sig_res.last_diag = Some(d);
    }
    if clear_session {
        sig_res.session = None;
    }
    if goto_fallback {
        if let Some(mut old) = sig_res.session.take() {
            old.cancel();
        }
        inet_ui.active_role = InternetRole::Guest;
        next_state.set(AppState::InternetFallback);
        return;
    }
    if let Some(lobby) = connected_lobby {
        lobby_res.0 = Some(lobby);
        mp_ui.post_match_status = None;
        next_state.set(AppState::RoomLobby);
        return;
    }

    let can_edit = sig_res.session.is_none();
    let up = keys.just_pressed(KeyCode::KeyW)
        || keys.just_pressed(KeyCode::ArrowUp)
        || keys.just_pressed(KeyCode::ArrowLeft);
    let down = keys.just_pressed(KeyCode::KeyS)
        || keys.just_pressed(KeyCode::ArrowDown)
        || keys.just_pressed(KeyCode::ArrowRight);
    if up {
        inet_ui.guest_btn_cursor = step_wrap(inet_ui.guest_btn_cursor, GUEST_NAV_ORDER.len(), -1);
    } else if down {
        inet_ui.guest_btn_cursor = step_wrap(inet_ui.guest_btn_cursor, GUEST_NAV_ORDER.len(), 1);
    }

    let mut action = if keys.just_pressed(KeyCode::Enter) {
        GUEST_NAV_ORDER.get(inet_ui.guest_btn_cursor).copied()
    } else {
        None
    };

    for (hovered, pressed, btn, mut bg, mut border) in &mut btn_q {
        let is_hovered = hovered.get();
        if was_pressed(pressed) {
            action = Some(btn.0);
            if let Some(pos) = GUEST_NAV_ORDER.iter().position(|&id| id == btn.0) {
                inet_ui.guest_btn_cursor = pos;
            }
        } else if hover_newly_entered(hovered) {
            if let Some(pos) = GUEST_NAV_ORDER.iter().position(|&id| id == btn.0) {
                inet_ui.guest_btn_cursor = pos;
            }
        }
        let selected = GUEST_NAV_ORDER
            .get(inet_ui.guest_btn_cursor)
            .is_some_and(|&id| id == btn.0);
        let role = if matches!(btn.0, 3 | 5) {
            MenuButtonRole::Primary
        } else if btn.0 == 9 {
            MenuButtonRole::Danger
        } else {
            MenuButtonRole::Standard
        };
        apply_button_style(&mut bg, &mut border, role, selected, is_hovered);
    }

    for mut adv_node in &mut adv_row_q {
        adv_node.display = if inet_ui.show_advanced {
            Display::Flex
        } else {
            Display::None
        };
    }

    if let Some(act) = action {
        play_ui_sfx(
            &mut commands,
            &audio.audio_cfg,
            audio.audio_handles.as_deref(),
            "menu_select",
        );
        match act {
            0 if can_edit => inet_ui.bind_mode = inet_ui.bind_mode.toggle(),
            1 if can_edit => {
                inet_ui.stun_enabled = !inet_ui.stun_enabled;
                if !inet_ui.stun_enabled {
                    inet_ui.stun_consented = false;
                }
            }
            2 if can_edit => {
                inet_ui.stun_consented = !inet_ui.stun_consented;
                if inet_ui.stun_consented {
                    inet_ui.stun_enabled = true;
                }
            }
            3 => match read_clipboard_text() {
                Ok(text) => {
                    let normalized = normalize_connection_code_paste(&text);
                    match decode_invite_code(&normalized, now_s) {
                        Ok(offer) => {
                            inet_ui.pasted_invite = normalized;
                            inet_ui.guest_status = Some((
                                format!(
                                    "Invite validated ({} chars | Host fp={} | Room='{}'). Click 2. GENERATE REPLY!",
                                    inet_ui.pasted_invite.len(),
                                    offer.validated.public_identity.short_fingerprint(),
                                    offer.envelope.room_name.as_deref().unwrap_or("Internet Room")
                                ),
                                false,
                            ));
                        }
                        Err(e) => inet_ui.guest_status = Some((e.user_message(), true)),
                    }
                }
                Err(e) => inet_ui.guest_status = Some((e, true)),
            },
            4 => {
                let p = default_invite_file_path();
                match read_code_fallback_file(&p) {
                    Ok(text) => match decode_invite_code(&text, now_s) {
                        Ok(offer) => {
                            inet_ui.pasted_invite = text;
                            inet_ui.guest_status = Some((
                                format!(
                                    "Imported Invite file ({} chars | Host fp={}). Click 2. GENERATE REPLY!",
                                    inet_ui.pasted_invite.len(),
                                    offer.validated.public_identity.short_fingerprint()
                                ),
                                false,
                            ));
                        }
                        Err(e) => inet_ui.guest_status = Some((e.user_message(), true)),
                    },
                    Err(e) => inet_ui.guest_status = Some((e, true)),
                }
            }
            5 => {
                if inet_ui.pasted_invite.trim().is_empty() {
                    inet_ui.guest_status =
                        Some(("Paste or import Host's Invite Code first.".into(), true));
                } else {
                    if let Some(mut old) = sig_res.session.take() {
                        old.cancel();
                    }
                    let allow_lo = inet_ui.bind_mode == BindMode::LocalhostOnly;
                    let mut cfg = if sig_res.fallback.user_confirmed_fallback {
                        match sig_res.fallback.build_guest_config(
                            0,
                            inet_ui.build_stun_config(),
                            allow_lo,
                        ) {
                            Ok(c) => c,
                            Err(e) => {
                                inet_ui.guest_status = Some((e, true));
                                return;
                            }
                        }
                    } else {
                        let mut c = ManualGuestConfig::new(inet_ui.bind_socket_addr());
                        c.stun_config = inet_ui.build_stun_config();
                        c
                    };
                    cfg.ice_active_timeout = Duration::from_millis(DEFAULT_ICE_ACTIVE_TIMEOUT_MS);
                    match ManualSignalingSession::guest_from_invite_code(
                        &inet_ui.pasted_invite,
                        cfg,
                        now_s,
                    ) {
                        Ok(sess) => {
                            sig_res.last_diag = Some(sess.diagnostics_snapshot(now_s));
                            sig_res.session = Some(sess);
                            inet_ui.guest_status = Some((
                                "Preparing Reply Code (keeping your UDP socket & ICE keys alive)..."
                                    .into(),
                                false,
                            ));
                        }
                        Err(e) => inet_ui.guest_status = Some((e.user_message(), true)),
                    }
                }
            }
            6 => {
                if let Some(ref mut sess) = sig_res.session {
                    if let Some(code) = sess.reply_code().map(str::to_string) {
                        let _ = sess.guest_begin_waiting_for_host(now_s);
                        match write_clipboard_text(&code) {
                            Ok(()) => {
                                inet_ui.guest_status = Some((
                                    format!(
                                        "Copied Reply Code ({} chars)! Send to Host & wait for Host CONNECT.",
                                        code.len()
                                    ),
                                    false,
                                ));
                            }
                            Err(_) => {
                                inet_ui.guest_status = Some((
                                    format!(
                                        "Clipboard copy failed ({} chars not in OS clipboard). Use EXPORT REPLY FILE instead.",
                                        code.len()
                                    ),
                                    true,
                                ));
                            }
                        }
                    } else {
                        inet_ui.guest_status = Some(("Reply Code not ready yet.".into(), true));
                    }
                }
            }
            7 => {
                if let Some(ref mut sess) = sig_res.session {
                    if let Some(code) = sess.reply_code().map(str::to_string) {
                        let _ = sess.guest_begin_waiting_for_host(now_s);
                        let p = default_reply_file_path();
                        match write_code_fallback_file(&p, &code) {
                            Ok(()) => {
                                inet_ui.guest_status = Some((
                                    format!("Exported Reply Code to {}", p.display()),
                                    false,
                                ));
                            }
                            Err(e) => inet_ui.guest_status = Some((e, true)),
                        }
                    }
                }
            }
            8 => inet_ui.show_reply_preview = !inet_ui.show_reply_preview,
            9 => {
                if let Some(mut s) = sig_res.session.take() {
                    s.cancel();
                }
                let _ = cleanup_manual_signaling_files();
                inet_ui.pasted_invite.clear();
                inet_ui.guest_status = Some((
                    "Cancelled attempt and cleared temp code files.".into(),
                    false,
                ));
            }
            10 => {
                if let Some(mut s) = sig_res.session.take() {
                    s.cancel();
                }
                let _ = cleanup_manual_signaling_files();
                next_state.set(AppState::InternetP2pMenu);
                return;
            }
            11 => {
                if let Some(mut s) = sig_res.session.take() {
                    s.cancel();
                }
                sig_res.fallback.refresh_adapters();
                inet_ui.active_role = InternetRole::Guest;
                next_state.set(AppState::InternetFallback);
                return;
            }
            12 => {
                inet_ui.pasted_invite.clear();
                inet_ui.guest_status = Some(("Cleared staged Invite Code.".into(), false));
            }
            13 => inet_ui.show_advanced = !inet_ui.show_advanced,
            14 => inet_ui.show_tech_details = !inet_ui.show_tech_details,
            _ => {}
        }
    }

    let (summary_text, tech_text) = {
        let conn_status = friendly_connection_status(sig_res.session.as_ref(), InternetRole::Guest);
        let mut lines = vec![format!(
            "Path: {} ({})  |  Status: {conn_status}",
            sig_res.fallback.active_path.label(),
            sig_res
                .fallback
                .selected_adapter_name
                .as_deref()
                .unwrap_or("Auto"),
        )];
        if !inet_ui.pasted_invite.is_empty() {
            if let Ok(offer) = decode_invite_code(&inet_ui.pasted_invite, now_s) {
                let rem = offer
                    .validated
                    .expires_unix_s
                    .map(|e| format!("{}s left", e.saturating_sub(now_s)))
                    .unwrap_or_else(|| "N/A".into());
                lines.push(format!(
                    "Invite Loaded: Room='{}' | Host Fingerprint={} | Expires: {rem}",
                    offer
                        .envelope
                        .room_name
                        .as_deref()
                        .unwrap_or("Internet Room"),
                    offer.validated.public_identity.short_fingerprint(),
                ));
            }
        }
        let mut tech_lines = Vec::new();
        if let Some(ref sess) = sig_res.session {
            let reply_preview = sess
                .reply_code()
                .map(|c| {
                    redacted_code_summary(
                        c,
                        sess.local_peer_fingerprint().as_deref(),
                        inet_ui.show_reply_preview,
                    )
                })
                .unwrap_or_else(|| "Generating Reply...".to_string());
            lines.push(format!("Reply Code: {reply_preview}"));
            if inet_ui.show_tech_details {
                let diag = sess.diagnostics_snapshot(now_s);
                let tb = sess.timing_breakdown(now_inst, now_s);
                tech_lines.push(format!(
                    "Tech — STUN: {} (RTT {:?}) | ICE: {} ({}) | Noise_XX: {} | Gen #{} | NAT Mapping: {}",
                    diag.stun_status,
                    diag.stun_rtt_ms,
                    diag.pair_check_status,
                    diag.selected_transport_path,
                    diag.noise_auth_status,
                    diag.connection_generation,
                    tb.nat_mapping_status,
                ));
            }
        } else {
            lines.push("Session: Waiting for Invite Code.".to_string());
        }
        (lines.join("\n"), tech_lines.join("\n"))
    };
    for mut t in &mut summary_q {
        **t = summary_text.clone();
    }
    for mut t in &mut tech_q {
        **t = tech_text.clone();
    }
    for mut t in &mut status_q {
        let msg = inet_ui
            .guest_status
            .as_ref()
            .map(|(m, _)| m.clone())
            .unwrap_or_else(|| "Step 1: Paste or import Host's Invite Code.".into());
        **t = msg;
    }
}

// ---------- 4. Internet Fallback Options Screen (Phase 5C-4 / 5C-5 Polished) ----------

#[derive(Component)]
pub struct FallbackBtn(pub usize);

#[derive(Component)]
pub struct FallbackSummaryText;

#[derive(Component)]
pub struct FallbackStatusText;

const FALLBACK_NAV_ORDER: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

pub fn setup_internet_fallback(
    mut commands: Commands,
    mut inet_ui: ResMut<InternetUiState>,
    mut sig_res: ResMut<ManualSignalingResource>,
    mut text_focus: Option<ResMut<UiTextFocus>>,
) {
    if let Some(ref mut tf) = text_focus {
        tf.active = false;
    }
    sig_res.fallback.refresh_adapters();
    inet_ui.fallback_menu_index = 0;

    commands
        .spawn((
            screen_root_bundle(AppState::InternetFallback),
            BackgroundColor(BG_FALLBACK_SCREEN),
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
                    Text::new("Unable to establish a direct connection."),
                    TextFont {
                        font_size: FontSize::Px(21.0),
                        ..default()
                    },
                    TextColor(ACCENT_CRIMSON),
                ));
                col.spawn((
                    Text::new(
                        "Some networks block direct peer-to-peer connections. Choose an option below (0 server cost; Noise_XX E2EE stays active; no auto VPN install).",
                    ),
                    TextFont {
                        font_size: FontSize::Px(FONT_SMALL),
                        ..default()
                    },
                    TextColor(TEXT_SECONDARY),
                ));

                spawn_panel_card(col, 760.0, ACCENT_WARN, 12.0, 8.0).with_children(|card| {
                    card.spawn((
                        FallbackSummaryText,
                        Text::new("Inspecting local interfaces & fallback options..."),
                        TextFont {
                            font_size: FontSize::Px(FONT_BODY),
                            ..default()
                        },
                        TextColor(TEXT_PRIMARY),
                    ));

                    card.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(6.0),
                        row_gap: Val::Px(6.0),
                        ..default()
                    })
                    .with_children(|r| {
                        spawn_compact_btn(r, FallbackBtn(0), "RETRY CONNECTION", true, false);
                        spawn_compact_btn(r, FallbackBtn(1), "CYCLE ADAPTER", false, false);
                        spawn_compact_btn(
                            r,
                            FallbackBtn(2),
                            "SELECT ANOTHER NETWORK INTERFACE",
                            false,
                            false,
                        );
                        spawn_compact_btn(r, FallbackBtn(3), "CYCLE VIRTUAL LAN", false, false);
                        spawn_compact_btn(r, FallbackBtn(4), "USE EXISTING VIRTUAL LAN", true, false);
                        spawn_compact_btn(r, FallbackBtn(5), "CREATE NEW INVITATION", false, false);
                        spawn_compact_btn(r, FallbackBtn(6), "CONNECTION DIAGNOSTICS", false, false);
                        spawn_compact_btn(r, FallbackBtn(7), "BACK", false, false);
                    });

                    spawn_status_banner(
                        card,
                        FallbackStatusText,
                        RELAY_FALLBACK_STATUS_MSG,
                        true,
                    );
                });

                spawn_tooltip_footer(
                    col,
                    "W/S or Arrows: Select Option | Enter / Click: Choose | Esc: Back",
                );
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_internet_fallback(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut inet_ui: ResMut<InternetUiState>,
    mut sig_res: ResMut<ManualSignalingResource>,
    mut mp_ui: ResMut<MultiplayerUiState>,
    audio: InternetAudioCatalogParam,
    mut next_state: ResMut<NextState<AppState>>,
    mut btn_q: Query<(
        Ref<Hovered>,
        Option<Ref<Pressed>>,
        &FallbackBtn,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut summary_q: Query<&mut Text, (With<FallbackSummaryText>, Without<FallbackStatusText>)>,
    mut status_q: Query<&mut Text, (With<FallbackStatusText>, Without<FallbackSummaryText>)>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        sig_res.fallback.cancel_fallback();
        next_state.set(AppState::InternetP2pMenu);
        return;
    }

    let up = keys.just_pressed(KeyCode::KeyW)
        || keys.just_pressed(KeyCode::ArrowUp)
        || keys.just_pressed(KeyCode::ArrowLeft);
    let down = keys.just_pressed(KeyCode::KeyS)
        || keys.just_pressed(KeyCode::ArrowDown)
        || keys.just_pressed(KeyCode::ArrowRight);
    if up {
        inet_ui.fallback_menu_index =
            step_wrap(inet_ui.fallback_menu_index, FALLBACK_NAV_ORDER.len(), -1);
    } else if down {
        inet_ui.fallback_menu_index =
            step_wrap(inet_ui.fallback_menu_index, FALLBACK_NAV_ORDER.len(), 1);
    }

    let mut activate = if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::KeyJ) {
        FALLBACK_NAV_ORDER.get(inet_ui.fallback_menu_index).copied()
    } else {
        None
    };

    for (hovered, pressed, btn, mut bg, mut border) in &mut btn_q {
        let is_hovered = hovered.get();
        if was_pressed(pressed) {
            activate = Some(btn.0);
            if let Some(pos) = FALLBACK_NAV_ORDER.iter().position(|&id| id == btn.0) {
                inet_ui.fallback_menu_index = pos;
            }
        } else if hover_newly_entered(hovered) {
            if let Some(pos) = FALLBACK_NAV_ORDER.iter().position(|&id| id == btn.0) {
                inet_ui.fallback_menu_index = pos;
            }
        }
        let selected = FALLBACK_NAV_ORDER
            .get(inet_ui.fallback_menu_index)
            .is_some_and(|&id| id == btn.0);
        let role = if matches!(btn.0, 0 | 4) {
            MenuButtonRole::Primary
        } else {
            MenuButtonRole::Standard
        };
        apply_button_style(&mut bg, &mut border, role, selected, is_hovered);
    }

    let target_room_state = match inet_ui.active_role {
        InternetRole::Host => AppState::CreateInternetRoom,
        InternetRole::Guest => AppState::JoinInternetRoom,
    };

    if let Some(act) = activate {
        play_ui_sfx(
            &mut commands,
            &audio.audio_cfg,
            audio.audio_handles.as_deref(),
            "menu_select",
        );
        match act {
            0 => {
                let _ = sig_res.fallback.choose_fallback_path(
                    ConnectionPathKind::DirectIce,
                    None,
                    true,
                );
                inet_ui.fallback_status = Some(("Retrying Direct P2P connection...".into(), false));
                next_state.set(target_room_state);
                return;
            }
            1 => {
                let phys: Vec<_> = sig_res
                    .fallback
                    .alternate_adapters
                    .iter()
                    .filter(|c| c.kind != crate::netcode::net_diag::InterfaceKind::VirtualOrVpn)
                    .cloned()
                    .collect();
                if phys.is_empty() {
                    inet_ui.fallback_status = Some((
                        "No non-loopback physical LAN/Wi-Fi adapters detected.".into(),
                        true,
                    ));
                } else {
                    inet_ui.selected_iface_idx = (inet_ui.selected_iface_idx + 1) % phys.len();
                    let picked = &phys[inet_ui.selected_iface_idx];
                    inet_ui.fallback_status = Some((
                        format!(
                            "Selected local adapter: {} [{}] ({})",
                            picked.name,
                            picked.kind.label(),
                            picked.ip
                        ),
                        false,
                    ));
                }
            }
            2 => {
                let phys: Vec<_> = sig_res
                    .fallback
                    .alternate_adapters
                    .iter()
                    .filter(|c| c.kind != crate::netcode::net_diag::InterfaceKind::VirtualOrVpn)
                    .cloned()
                    .collect();
                if let Some(cand) = phys
                    .get(inet_ui.selected_iface_idx % phys.len().max(1))
                    .cloned()
                {
                    match sig_res.fallback.choose_fallback_path(
                        ConnectionPathKind::DirectLocalNetwork,
                        Some(&cand),
                        true,
                    ) {
                        Ok(()) => {
                            inet_ui.fallback_status = Some((
                                format!(
                                    "Confirmed Direct Local Network via {} ({})",
                                    cand.name, cand.ip
                                ),
                                false,
                            ));
                            next_state.set(target_room_state);
                            return;
                        }
                        Err(e) => inet_ui.fallback_status = Some((e, true)),
                    }
                } else {
                    inet_ui.fallback_status = Some((
                        "No alternate physical adapter available to select.".into(),
                        true,
                    ));
                }
            }
            3 => {
                let v = &sig_res.fallback.detected_virtual_adapters;
                if v.is_empty() {
                    inet_ui.fallback_status = Some((no_virtual_adapter_guidance().into(), true));
                } else {
                    inet_ui.selected_virt_idx = (inet_ui.selected_virt_idx + 1) % v.len();
                    let picked = &v[inet_ui.selected_virt_idx];
                    inet_ui.fallback_status = Some((
                        format!(
                            "Virtual LAN adapter detected (not yet tested): {} [{}] ({})",
                            picked.name, picked.provider_hint, picked.ip
                        ),
                        false,
                    ));
                }
            }
            4 => {
                let virt_cands: Vec<_> = sig_res
                    .fallback
                    .alternate_adapters
                    .iter()
                    .filter(|c| c.kind == crate::netcode::net_diag::InterfaceKind::VirtualOrVpn)
                    .cloned()
                    .collect();
                if let Some(cand) = virt_cands
                    .get(inet_ui.selected_virt_idx % virt_cands.len().max(1))
                    .cloned()
                {
                    match sig_res.fallback.choose_fallback_path(
                        ConnectionPathKind::VirtualLan,
                        Some(&cand),
                        true,
                    ) {
                        Ok(()) => {
                            inet_ui.fallback_status = Some((
                                format!(
                                    "Selected Secure Virtual LAN adapter {} ({}). Exchange Invite/Reply & verify Noise_XX.",
                                    cand.name, cand.ip
                                ),
                                false,
                            ));
                            next_state.set(target_room_state);
                            return;
                        }
                        Err(e) => inet_ui.fallback_status = Some((e, true)),
                    }
                } else {
                    inet_ui.fallback_status = Some((no_virtual_adapter_guidance().into(), true));
                }
            }
            5 => {
                let _ = cleanup_manual_signaling_files();
                inet_ui.next_generation = inet_ui.next_generation.saturating_add(1);
                inet_ui.pasted_reply.clear();
                inet_ui.pasted_invite.clear();
                next_state.set(AppState::CreateInternetRoom);
                return;
            }
            6 => {
                mp_ui.return_from_diagnostics = AppState::InternetFallback;
                next_state.set(AppState::ConnectionDiagnostics);
                return;
            }
            7 => {
                sig_res.fallback.cancel_fallback();
                next_state.set(AppState::InternetP2pMenu);
                return;
            }
            _ => {}
        }
    }

    let phys: Vec<_> = sig_res
        .fallback
        .alternate_adapters
        .iter()
        .filter(|c| c.kind != crate::netcode::net_diag::InterfaceKind::VirtualOrVpn)
        .collect();
    let cur_phys = phys
        .get(inet_ui.selected_iface_idx % phys.len().max(1))
        .map(|c| format!("{} [{}] ({})", c.name, c.kind.label(), c.ip))
        .unwrap_or_else(|| "None".to_string());

    let v = &sig_res.fallback.detected_virtual_adapters;
    let cur_virt = v
        .get(inet_ui.selected_virt_idx % v.len().max(1))
        .map(|a| {
            format!(
                "{} [{}] ({}) — Adapter Detected Only",
                a.name, a.provider_hint, a.ip
            )
        })
        .unwrap_or_else(|| "None detected".to_string());

    let last_err = sig_res
        .fallback
        .recovery
        .last_disconnect_detail
        .as_deref()
        .unwrap_or("Unable to establish a direct connection.");
    let summary = format!(
        "Details: {last_err}\n\
         Current Path: {}  |  Relay: {RELAY_FALLBACK_STATUS_MSG}\n\
         Local Adapter ({}): {cur_phys}\n\
         Virtual LAN Adapter ({}): {cur_virt}\n\
         Note: Ping (RTT) and fixed Input Delay ({} frames) are separate settings.",
        sig_res.fallback.active_path.label(),
        phys.len(),
        v.len(),
        inet_ui.input_delay,
    );
    for mut t in &mut summary_q {
        **t = summary.clone();
    }
    for mut t in &mut status_q {
        **t = inet_ui
            .fallback_status
            .as_ref()
            .map(|(m, _)| m.clone())
            .unwrap_or_else(|| RELAY_FALLBACK_STATUS_MSG.to_string());
    }
    let _ = catalog_check(&audio);
}
