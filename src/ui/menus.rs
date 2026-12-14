//! Interactive BVN 3.5 Menu Screens: Main Menu, Character/Assist/Stage Selection,
//! Real MatchLoading, Paused Overlay, Round/Match Results, and Settings (XDG persisted).

use crate::app_state::{
    cleanup_loaded_match_resources, AppState, AssetCatalogResource, AssistGridSlot, CharGridSlot,
    MatchLoadingState, MatchSeriesState, MenuSelectionSession, StageGridSlot,
};
use crate::audio::{
    play_ui_sfx, AudioConfigResource, AudioEventDeduplicator, AudioHandlesResource,
};
use crate::config::{
    format_keycode, ControlAction, GameModeKind, MatchConfig, RoundRulesConfig, SettingsConfig,
    TrainingConfig, WindowDisplayMode, RESOLUTION_PRESETS,
};
use crate::input::BufferedMatchInput;
use crate::netcode::lan_gui::ReclaimedInternetTransport;
use crate::netcode::lobby::PostMatchChoice;
use crate::rendering::{
    AssistRegistryResource, CharacterRegistryResource, DevClipPreviewState, MatchRuntimeState,
    StageRegistryResource,
};
use crate::simulation::{
    compute_match_asset_fingerprint_with_closures, MatchSimState, StageSimConfig,
};
use crate::ui::multiplayer::{
    format_post_match_vote_label, handoff_lobby_to_match_loading, poll_lan_post_match,
    setup_internet_post_match_on_result, setup_lan_post_match_on_result, LanActiveRoomMeta,
    LanPostMatchOutcome, LobbyRuntimeResource, MultiplayerUiState, RegistriesSnapshotParam,
};
use crate::ui::navigation::{
    apply_button_style, hover_newly_entered, step_wrap, was_pressed, MenuButtonRole, UiTextFocus,
};
use crate::ui::theme::{ACCENT_BORDER_BLUE, ACCENT_CRIMSON, ACCENT_CYAN, ACCENT_GOLD, BG_SCREEN};
use crate::ui::{sanitize_ui_name, screen_root_bundle, UiAssetsResource};
use bevy::app::AppExit;
use bevy::ecs::system::SystemParam;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;
use bevy::window::{
    MonitorSelection, PresentMode, VideoModeSelection, WindowMode, WindowResolution,
};

// ---------- Shared Marker Components ----------

#[derive(Component)]
pub struct MainMenuItem {
    pub index: usize,
    pub disabled: bool,
}

#[derive(Component)]
pub struct MainMenuItemLabel(pub usize);

#[derive(Component)]
pub struct MainMenuArrow(pub usize);

#[derive(Component)]
pub struct CharGridCard(pub usize);

#[derive(Component)]
pub struct CharSelectScrollContainer;

#[derive(Component)]
pub struct CharCardCursorBadge(pub usize);

#[derive(Component)]
pub struct CharPreviewText(pub usize); // 0 = P1, 1 = P2

#[derive(Component)]
pub struct CharPreviewPortrait(pub usize);

#[derive(Component)]
pub struct AssistGridCard(pub usize);

#[derive(Component)]
pub struct AssistPreviewText(pub usize);

#[derive(Component)]
pub struct StageGridCard(pub usize);

#[derive(Component)]
pub struct StagePageNavBtn(pub i32);

#[derive(Component)]
pub struct StagePageText;

#[derive(Component)]
pub struct StagePreviewPanelText;

#[derive(Component)]
pub struct LoadingProgressFill;

#[derive(Component)]
pub struct LoadingStatusText;

#[derive(Component)]
pub struct LoadingBackButton;

#[derive(Component)]
pub struct PauseMenuItem(pub usize);

#[derive(Component)]
pub struct PauseStatusText;

#[derive(Component)]
pub struct ResultMenuItem(pub usize);

#[derive(Component)]
pub struct SettingsRowButton(pub usize);

#[derive(Component)]
pub struct SettingsRowText(pub usize);

#[derive(Component)]
pub struct SettingsBannerText;

// ---------- 1. Main Menu ----------

const MAIN_MENU_ITEMS: [(&str, &str, bool); 5] = [
    ("LOCAL MULTIPLAYER", "2P Versus (Best of 3)", false),
    (
        "ONLINE MULTIPLAYER",
        "LAN & Internet P2P (Zero-Cost Rollback)",
        false,
    ),
    ("TRAINING MODE", "Practice + Frame Data + Dummy", false),
    ("SETTINGS", "Display, Audio, Controls & Network", false),
    ("EXIT GAME", "Quit Application", false),
];

pub fn setup_main_menu(
    mut commands: Commands,
    ui_assets: Res<UiAssetsResource>,
    mut session: ResMut<MenuSelectionSession>,
    mut text_focus: Option<ResMut<UiTextFocus>>,
) {
    if let Some(ref mut tf) = text_focus {
        tf.active = false;
    }
    session.validation_banner = None;
    let bg_tex = ui_assets.get_texture("title_bg");
    let logo_tex = ui_assets.get_texture("title_logo_gold");
    let art_b = ui_assets.get_texture("title_art_bleach");
    let art_n = ui_assets.get_texture("title_art_naruto");
    let arrow_tex = ui_assets.get_texture("menu_arrow");

    commands
        .spawn((
            screen_root_bundle(AppState::MainMenu),
            BackgroundColor(Color::srgb(0.05, 0.06, 0.10)),
        ))
        .with_children(|root| {
            // Authentic extracted BVN 3.5 title background
            if let Some(bg) = bg_tex {
                root.spawn((
                    ImageNode::new(bg),
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                ));
            }
            if let Some(ab) = art_b {
                root.spawn((
                    ImageNode::new(ab),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(-10.0),
                        bottom: Val::Px(0.0),
                        height: Val::Percent(76.0),
                        ..default()
                    },
                ));
            }
            if let Some(an) = art_n {
                root.spawn((
                    ImageNode::new(an),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(135.0),
                        bottom: Val::Px(0.0),
                        height: Val::Percent(68.0),
                        ..default()
                    },
                ));
            }

            // Content layout container
            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::all(Val::Px(24.0)),
                ..default()
            })
            .with_children(|row| {
                // Left column: Title Logo + Edition badge
                row.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::FlexStart,
                    align_items: AlignItems::FlexStart,
                    height: Val::Percent(100.0),
                    row_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|left| {
                    if let Some(logo) = logo_tex {
                        left.spawn((
                            ImageNode::new(logo),
                            Node {
                                width: Val::Px(300.0),
                                ..default()
                            },
                        ));
                    } else {
                        left.spawn((
                            Text::new("BLEACH VS NARUTO 3.5"),
                            TextFont {
                                font_size: FontSize::Px(26.0),
                                ..default()
                            },
                            TextColor(ACCENT_GOLD),
                        ));
                    }
                    left.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.04, 0.06, 0.12, 0.86)),
                    ))
                    .with_children(|badge| {
                        badge.spawn((
                            Text::new("BVN NATIVE ENGINE v3.5B — MULTIPLAYER PREVIEW"),
                            TextFont {
                                font_size: FontSize::Px(11.5),
                                ..default()
                            },
                            TextColor(Color::srgb(0.85, 0.90, 0.98)),
                        ));
                    });
                });

                // Right column: Interactive Menu Stack (`MenuBtnGroup` layout from MenuState.as:117)
                row.spawn((
                    Node {
                        width: Val::Percent(46.0),
                        max_width: Val::Px(340.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        padding: UiRect::all(Val::Px(14.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.04, 0.06, 0.12, 0.88)),
                    BorderColor::all(ACCENT_GOLD),
                ))
                .with_children(|col| {
                    col.spawn((
                        Text::new("MAIN MENU"),
                        TextFont {
                            font_size: FontSize::Px(20.0),
                            ..default()
                        },
                        TextColor(ACCENT_GOLD),
                    ));

                    for (idx, (title, sub, disabled)) in MAIN_MENU_ITEMS.iter().enumerate() {
                        col.spawn((
                            Button,
                            Hovered::default(),
                            MainMenuItem {
                                index: idx,
                                disabled: *disabled,
                            },
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                                border: UiRect::all(Val::Px(2.0)),
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(8.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.09, 0.14, 0.26, 0.92)),
                            BorderColor::all(ACCENT_BORDER_BLUE),
                        ))
                        .with_children(|btn| {
                            if let Some(arr) = arrow_tex.clone() {
                                btn.spawn((
                                    MainMenuArrow(idx),
                                    ImageNode::new(arr),
                                    Node {
                                        width: Val::Px(18.0),
                                        height: Val::Px(18.0),
                                        display: if idx == session.main_menu_index {
                                            Display::Flex
                                        } else {
                                            Display::None
                                        },
                                        ..default()
                                    },
                                ));
                            }
                            btn.spawn((
                                MainMenuItemLabel(idx),
                                Text::new(format!("{title}\n  {sub}")),
                                TextFont {
                                    font_size: FontSize::Px(13.5),
                                    ..default()
                                },
                                TextColor(if *disabled {
                                    Color::srgb(0.50, 0.54, 0.60)
                                } else {
                                    Color::srgb(0.95, 0.97, 1.0)
                                }),
                            ));
                        });
                    }

                    col.spawn((
                        Text::new("W/S or Up/Down: Move | J / Enter / Click: Select"),
                        TextFont {
                            font_size: FontSize::Px(10.5),
                            ..default()
                        },
                        TextColor(Color::srgb(0.68, 0.74, 0.84)),
                    ));
                });
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_main_menu(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut session: ResMut<MenuSelectionSession>,
    catalog: Res<AssetCatalogResource>,
    assist_reg: Option<Res<AssistRegistryResource>>,
    audio_cfg: Res<AudioConfigResource>,
    audio_handles: Option<Res<AudioHandlesResource>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut app_exit: MessageWriter<AppExit>,
    mut btn_query: Query<(
        Ref<Hovered>,
        Option<Ref<Pressed>>,
        &MainMenuItem,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut arrow_q: Query<(&MainMenuArrow, &mut Node)>,
) {
    let total = MAIN_MENU_ITEMS.len();
    let up = keys.just_pressed(KeyCode::KeyW) || keys.just_pressed(KeyCode::ArrowUp);
    let down = keys.just_pressed(KeyCode::KeyS) || keys.just_pressed(KeyCode::ArrowDown);
    if up {
        session.main_menu_index = step_wrap(session.main_menu_index, total, -1);
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
    }
    if down {
        session.main_menu_index = step_wrap(session.main_menu_index, total, 1);
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
    }

    let mut activate_idx: Option<usize> = None;
    if keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::KeyJ)
        || keys.just_pressed(KeyCode::Space)
    {
        activate_idx = Some(session.main_menu_index);
    }

    for (hovered, pressed, item, mut bg, mut border) in &mut btn_query {
        let is_hovered = hovered.get();
        if was_pressed(pressed) {
            session.main_menu_index = item.index;
            activate_idx = Some(item.index);
        } else if hover_newly_entered(hovered)
            && !item.disabled
            && session.main_menu_index != item.index
        {
            session.main_menu_index = item.index;
            play_ui_sfx(
                &mut commands,
                &audio_cfg,
                audio_handles.as_deref(),
                "menu_select",
            );
        }

        let selected = session.main_menu_index == item.index;
        let role = if item.disabled {
            MenuButtonRole::Disabled
        } else {
            MenuButtonRole::Standard
        };
        apply_button_style(&mut bg, &mut border, role, selected, is_hovered);
    }

    for (arr, mut node) in &mut arrow_q {
        node.display = if arr.0 == session.main_menu_index {
            Display::Flex
        } else {
            Display::None
        };
    }

    if let Some(idx) = activate_idx {
        match idx {
            0 => {
                play_ui_sfx(
                    &mut commands,
                    &audio_cfg,
                    audio_handles.as_deref(),
                    "menu_enter",
                );
                session.mode = GameModeKind::LocalMultiplayer;
                session.p1_char_confirmed = None;
                session.p2_char_confirmed = None;
                session.build_character_slots(&catalog.char_summaries);
                if let Some(ar) = assist_reg.as_ref() {
                    session.build_assist_slots(&ar.0);
                }
                next_state.set(AppState::CharacterSelection);
            }
            1 => {
                play_ui_sfx(
                    &mut commands,
                    &audio_cfg,
                    audio_handles.as_deref(),
                    "menu_enter",
                );
                next_state.set(AppState::MultiplayerMenu);
            }
            2 => {
                play_ui_sfx(
                    &mut commands,
                    &audio_cfg,
                    audio_handles.as_deref(),
                    "menu_enter",
                );
                session.mode = GameModeKind::Training;
                session.p1_char_confirmed = None;
                session.p2_char_confirmed = None;
                session.build_character_slots(&catalog.char_summaries);
                if let Some(ar) = assist_reg.as_ref() {
                    session.build_assist_slots(&ar.0);
                }
                next_state.set(AppState::CharacterSelection);
            }
            3 => {
                play_ui_sfx(
                    &mut commands,
                    &audio_cfg,
                    audio_handles.as_deref(),
                    "menu_confirm",
                );
                session.settings_return_state = AppState::MainMenu;
                session.awaiting_rebind = None;
                session.settings_status = None;
                next_state.set(AppState::Settings);
            }
            4 => {
                app_exit.write(AppExit::Success);
            }
            _ => {}
        }
    }
}

// ---------- 2. Character Selection (Generic CharacterRegistry + Variants + Random) ----------

pub fn setup_character_selection(
    mut commands: Commands,
    mut ui_assets: ResMut<UiAssetsResource>,
    asset_server: Res<AssetServer>,
    mut session: ResMut<MenuSelectionSession>,
    catalog: Res<AssetCatalogResource>,
) {
    if session.char_slots.is_empty() {
        session.build_character_slots(&catalog.char_summaries);
    }
    session.p1_char_confirmed = None;
    session.p2_char_confirmed = None;
    let bg_tex = ui_assets.get_texture("select_bg");

    // Preload ONLY menu portraits (`face/*.png`), NEVER heavy character sprite atlases
    let slot_thumbs: Vec<Option<Handle<Image>>> = session
        .char_slots
        .iter()
        .map(|s| match s {
            CharGridSlot::Character { portrait_path, .. }
            | CharGridSlot::Random { portrait_path, .. } => portrait_path
                .as_deref()
                .and_then(|p| ui_assets.get_or_load_image(p, &asset_server)),
        })
        .collect();

    commands
        .spawn((
            screen_root_bundle(AppState::CharacterSelection),
            BackgroundColor(Color::srgb(0.06, 0.05, 0.14)),
        ))
        .with_children(|root| {
            if let Some(bg) = bg_tex {
                root.spawn((
                    ImageNode::new(bg),
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                ));
            }

            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(Val::Px(14.0)),
                row_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|col| {
                // Header
                col.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.04, 0.05, 0.12, 0.85)),
                ))
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new(format!("CHARACTER SELECT — {}", session.mode.label())),
                        TextFont {
                            font_size: FontSize::Px(20.0),
                            ..default()
                        },
                        TextColor(Color::srgb(1.0, 0.86, 0.28)),
                    ));
                    hdr.spawn((
                        Text::new(format!(
                            "Discovered Bundles: {} | Esc: Main Menu",
                            catalog.char_summaries.len()
                        )),
                        TextFont {
                            font_size: FontSize::Px(12.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.76, 0.82, 0.92)),
                    ));
                });

                // P1 & P2 Selected Preview Row
                col.spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    column_gap: Val::Px(14.0),
                    ..default()
                })
                .with_children(|previews| {
                    for slot_idx in 0..2 {
                        let accent = if slot_idx == 0 {
                            Color::srgb(0.24, 0.78, 1.0)
                        } else {
                            Color::srgb(1.0, 0.34, 0.42)
                        };
                        previews
                            .spawn((
                                Node {
                                    width: Val::Percent(49.0),
                                    padding: UiRect::all(Val::Px(10.0)),
                                    border: UiRect::all(Val::Px(2.0)),
                                    flex_direction: if slot_idx == 0 {
                                        FlexDirection::Row
                                    } else {
                                        FlexDirection::RowReverse
                                    },
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(10.0),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.06, 0.08, 0.16, 0.88)),
                                BorderColor::all(accent),
                            ))
                            .with_children(|pbox| {
                                pbox.spawn((
                                    CharPreviewPortrait(slot_idx),
                                    ImageNode::new(Handle::default()),
                                    Node {
                                        width: Val::Px(72.0),
                                        height: Val::Px(56.0),
                                        ..default()
                                    },
                                ));
                                pbox.spawn((
                                    CharPreviewText(slot_idx),
                                    Text::new("..."),
                                    TextFont {
                                        font_size: FontSize::Px(13.0),
                                        ..default()
                                    },
                                    TextColor(Color::srgb(0.95, 0.96, 0.99)),
                                ));
                            });
                    }
                });

                // Scrollable Grid of discovered Character bundles + Random
                col.spawn((
                    CharSelectScrollContainer,
                    ScrollPosition::default(),
                    Node {
                        width: Val::Percent(100.0),
                        flex_grow: 1.0,
                        flex_shrink: 1.0,
                        min_height: Val::Px(0.0),
                        overflow: Overflow::scroll_y(),
                        padding: UiRect::all(Val::Px(4.0)),
                        ..default()
                    },
                ))
                .with_children(|scroll_box| {
                    scroll_box
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            flex_wrap: FlexWrap::Wrap,
                            justify_content: JustifyContent::Center,
                            align_content: AlignContent::FlexStart,
                            column_gap: Val::Px(8.0),
                            row_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|grid| {
                            for (idx, item) in session.char_slots.iter().enumerate() {
                                let (title, badge, compat) = match item {
                                    CharGridSlot::Character {
                                        id,
                                        name,
                                        select_role,
                                        compat_label,
                                        ..
                                    } => (
                                        format!("{}\n({id})", sanitize_ui_name(id, name)),
                                        match select_role {
                                            crate::config::RosterSelectRole::RootGrid => {
                                                "[BASE ROSTER]"
                                            }
                                            crate::config::RosterSelectRole::DualListed => {
                                                "[BASE + SUBMENU]"
                                            }
                                            crate::config::RosterSelectRole::SubmenuOnly => {
                                                "[SUBMENU VARIANT]"
                                            }
                                            crate::config::RosterSelectRole::LegacyOldVariant => {
                                                "[LEGACY VARIANT]"
                                            }
                                            crate::config::RosterSelectRole::ExcludedInternal => {
                                                "[INTERNAL]"
                                            }
                                        },
                                        compat_label.as_str(),
                                    ),
                                    CharGridSlot::Random { label, .. } => {
                                        (label.clone(), "[DETERMINISTIC RNG]", "Supported")
                                    }
                                };

                                grid.spawn((
                                    Button,
                                    Hovered::default(),
                                    CharGridCard(idx),
                                    Node {
                                        width: Val::Px(134.0),
                                        padding: UiRect::all(Val::Px(5.0)),
                                        border: UiRect::all(Val::Px(2.0)),
                                        flex_direction: FlexDirection::Column,
                                        align_items: AlignItems::Center,
                                        row_gap: Val::Px(2.0),
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgba(0.08, 0.11, 0.22, 0.92)),
                                    BorderColor::all(Color::srgb(0.30, 0.42, 0.64)),
                                ))
                                .with_children(|card| {
                                    if let Some(img) = slot_thumbs[idx].clone() {
                                        card.spawn((
                                            ImageNode::new(img),
                                            Node {
                                                width: Val::Px(48.0),
                                                height: Val::Px(36.0),
                                                ..default()
                                            },
                                        ));
                                    }
                                    card.spawn((
                                        CharCardCursorBadge(idx),
                                        Text::new(""),
                                        TextFont {
                                            font_size: FontSize::Px(10.0),
                                            ..default()
                                        },
                                        TextColor(ACCENT_GOLD),
                                    ));
                                    card.spawn((
                                        Text::new(format!("{title}\n{badge}\n{compat}")),
                                        TextFont {
                                            font_size: FontSize::Px(10.0),
                                            ..default()
                                        },
                                        TextColor(Color::srgb(0.92, 0.95, 1.0)),
                                    ));
                                });
                            }
                        });
                });

                // Footer Controls legend
                col.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.04, 0.05, 0.12, 0.85)),
                ))
                .with_children(|ftr| {
                    let txt = if session.mode == GameModeKind::Training {
                        "Training: A/D/W/S + J/Enter (P1 then Dummy) | K/Backspace: Cancel | Wheel: Scroll | Esc: Menu"
                    } else {
                        "P1: A/D/W/S + J/K | P2: Arrows + Num1/Slash | Click/Wheel: Scroll | Esc: Menu"
                    };
                    ftr.spawn((
                        Text::new(txt),
                        TextFont {
                            font_size: FontSize::Px(12.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.82, 0.88, 0.96)),
                    ));
                });
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_character_selection(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    wheel_evr: Option<MessageReader<MouseWheel>>,
    mut session: ResMut<MenuSelectionSession>,
    catalog: Res<AssetCatalogResource>,
    mut ui_assets: ResMut<UiAssetsResource>,
    asset_server: Res<AssetServer>,
    audio_cfg: Res<AudioConfigResource>,
    audio_handles: Option<Res<AudioHandlesResource>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut scroll_q: Query<(&mut ScrollPosition, &ComputedNode), With<CharSelectScrollContainer>>,
    mut card_q: Query<(
        Ref<Hovered>,
        Option<Ref<Pressed>>,
        &CharGridCard,
        &ComputedNode,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut badge_q: Query<(&CharCardCursorBadge, &mut Text, &mut TextColor), Without<CharPreviewText>>,
    mut prev_txt_q: Query<(&CharPreviewText, &mut Text), Without<CharCardCursorBadge>>,
    mut prev_img_q: Query<(&CharPreviewPortrait, &mut ImageNode)>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
        next_state.set(AppState::MainMenu);
        return;
    }

    let len = session.char_slots.len();
    if len == 0 {
        return;
    }
    let is_training = session.mode == GameModeKind::Training;
    let p1_controls_p2 = is_training && session.p1_char_confirmed.is_some();
    let mut active_cursor_moved: Option<usize> = None;

    // P1 Keyboard navigation
    if session.p1_char_confirmed.is_none() {
        let prev = keys.just_pressed(KeyCode::KeyA) || keys.just_pressed(KeyCode::KeyW);
        let next = keys.just_pressed(KeyCode::KeyD) || keys.just_pressed(KeyCode::KeyS);
        if prev {
            session.p1_char_cursor = (session.p1_char_cursor + len - 1) % len;
            active_cursor_moved = Some(session.p1_char_cursor);
            play_ui_sfx(
                &mut commands,
                &audio_cfg,
                audio_handles.as_deref(),
                "menu_select",
            );
        } else if next {
            session.p1_char_cursor = (session.p1_char_cursor + 1) % len;
            active_cursor_moved = Some(session.p1_char_cursor);
            play_ui_sfx(
                &mut commands,
                &audio_cfg,
                audio_handles.as_deref(),
                "menu_select",
            );
        }
        if keys.just_pressed(KeyCode::KeyJ) || keys.just_pressed(KeyCode::Enter) {
            let cur = session.p1_char_cursor;
            if let Some(cid) = session.resolve_char_slot(cur, &catalog.char_summaries) {
                session.p1_char_confirmed = Some(cid);
                play_ui_sfx(
                    &mut commands,
                    &audio_cfg,
                    audio_handles.as_deref(),
                    "menu_confirm",
                );
            }
        }
    } else if keys.just_pressed(KeyCode::KeyK) || keys.just_pressed(KeyCode::Backspace) {
        if p1_controls_p2 && session.p2_char_confirmed.is_some() {
            session.p2_char_confirmed = None;
        } else {
            session.p1_char_confirmed = None;
        }
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
    }

    // P2 Keyboard navigation (independent in 2P, or P1 drives P2 Dummy cursor in Training)
    let p2_prev = keys.just_pressed(KeyCode::ArrowLeft)
        || keys.just_pressed(KeyCode::ArrowUp)
        || (p1_controls_p2
            && (keys.just_pressed(KeyCode::KeyA) || keys.just_pressed(KeyCode::KeyW)));
    let p2_next = keys.just_pressed(KeyCode::ArrowRight)
        || keys.just_pressed(KeyCode::ArrowDown)
        || (p1_controls_p2
            && (keys.just_pressed(KeyCode::KeyD) || keys.just_pressed(KeyCode::KeyS)));
    let p2_confirm = keys.just_pressed(KeyCode::Numpad1)
        || keys.just_pressed(KeyCode::Slash)
        || (p1_controls_p2
            && (keys.just_pressed(KeyCode::KeyJ) || keys.just_pressed(KeyCode::Enter)));
    let p2_cancel = keys.just_pressed(KeyCode::Numpad2) || keys.just_pressed(KeyCode::ShiftRight);

    if session.p2_char_confirmed.is_none() {
        if p2_prev {
            session.p2_char_cursor = (session.p2_char_cursor + len - 1) % len;
            active_cursor_moved = Some(session.p2_char_cursor);
            play_ui_sfx(
                &mut commands,
                &audio_cfg,
                audio_handles.as_deref(),
                "menu_select",
            );
        } else if p2_next {
            session.p2_char_cursor = (session.p2_char_cursor + 1) % len;
            active_cursor_moved = Some(session.p2_char_cursor);
            play_ui_sfx(
                &mut commands,
                &audio_cfg,
                audio_handles.as_deref(),
                "menu_select",
            );
        }
        if p2_confirm {
            let cur = session.p2_char_cursor;
            if let Some(cid) = session.resolve_char_slot(cur, &catalog.char_summaries) {
                session.p2_char_confirmed = Some(cid);
                play_ui_sfx(
                    &mut commands,
                    &audio_cfg,
                    audio_handles.as_deref(),
                    "menu_confirm",
                );
            }
        }
    } else if p2_cancel {
        session.p2_char_confirmed = None;
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
    }

    // Mouse card click & newly-entered hover
    let mut sample_card_h: f32 = 96.0;
    for (hovered, pressed, card, card_computed, mut bg, mut border) in &mut card_q {
        if card_computed.size.y > 0.0 {
            sample_card_h = card_computed.size.y * card_computed.inverse_scale_factor;
        }
        if was_pressed(pressed) {
            if session.p1_char_confirmed.is_none() {
                session.p1_char_cursor = card.0;
                if let Some(cid) = session.resolve_char_slot(card.0, &catalog.char_summaries) {
                    session.p1_char_confirmed = Some(cid);
                    play_ui_sfx(
                        &mut commands,
                        &audio_cfg,
                        audio_handles.as_deref(),
                        "menu_confirm",
                    );
                }
            } else if session.p2_char_confirmed.is_none() {
                session.p2_char_cursor = card.0;
                if let Some(cid) = session.resolve_char_slot(card.0, &catalog.char_summaries) {
                    session.p2_char_confirmed = Some(cid);
                    play_ui_sfx(
                        &mut commands,
                        &audio_cfg,
                        audio_handles.as_deref(),
                        "menu_confirm",
                    );
                }
            }
        } else if hover_newly_entered(hovered) {
            if session.p1_char_confirmed.is_none() {
                session.p1_char_cursor = card.0;
            } else if session.p2_char_confirmed.is_none() {
                session.p2_char_cursor = card.0;
            }
        }
        let is_p1 = session.p1_char_cursor == card.0;
        let is_p2 = session.p2_char_cursor == card.0;
        *border = BorderColor::all(match (is_p1, is_p2) {
            (true, true) => ACCENT_GOLD,
            (true, false) => ACCENT_CYAN,
            (false, true) => ACCENT_CRIMSON,
            (false, false) => Color::srgb(0.28, 0.38, 0.58),
        });
        *bg = BackgroundColor(if is_p1 || is_p2 {
            Color::srgba(0.14, 0.22, 0.38, 0.96)
        } else {
            Color::srgba(0.08, 0.11, 0.22, 0.90)
        });
    }
    if let Ok((mut scroll_pos, scroll_node)) = scroll_q.single_mut() {
        let scale = scroll_node.inverse_scale_factor.max(0.1);
        let viewport_w = (scroll_node.size.x * scale).max(150.0);
        let viewport_h = (scroll_node.size.y * scale).max(120.0);
        let content_h = (scroll_node.content_size.y * scale).max(viewport_h);
        let max_scroll = (content_h - viewport_h).max(0.0);

        if let Some(mut evr) = wheel_evr {
            for ev in evr.read() {
                let dy = match ev.unit {
                    MouseScrollUnit::Line => ev.y * 42.0,
                    MouseScrollUnit::Pixel => ev.y,
                };
                scroll_pos.y = (scroll_pos.y - dy).clamp(0.0, max_scroll);
            }
        }
        if let Some(cursor) = active_cursor_moved {
            let cols = ((viewport_w - 8.0) / (134.0 + 8.0)).floor().max(1.0) as usize;
            let row = cursor / cols;
            let row_stride = sample_card_h + 8.0;
            let row_top = 4.0 + row as f32 * row_stride;
            let row_bottom = row_top + row_stride;
            if row_top < scroll_pos.y {
                scroll_pos.y = row_top.clamp(0.0, max_scroll);
            } else if row_bottom > scroll_pos.y + viewport_h {
                scroll_pos.y = (row_bottom - viewport_h).clamp(0.0, max_scroll);
            }
        }
        scroll_pos.y = scroll_pos.y.clamp(0.0, max_scroll);
    }
    for (badge, mut t, mut col) in &mut badge_q {
        let is_p1 = session.p1_char_cursor == badge.0;
        let is_p2 = session.p2_char_cursor == badge.0;
        let (lbl, color) = match (is_p1, is_p2) {
            (true, true) => ("[P1 + P2]", ACCENT_GOLD),
            (true, false) => (
                if session.p1_char_confirmed.is_some() {
                    "[P1 LOCKED]"
                } else {
                    "[P1]"
                },
                ACCENT_CYAN,
            ),
            (false, true) => (
                if session.p2_char_confirmed.is_some() {
                    "[P2 LOCKED]"
                } else {
                    "[P2]"
                },
                ACCENT_CRIMSON,
            ),
            (false, false) => ("", ACCENT_GOLD),
        };
        **t = lbl.to_string();
        col.0 = color;
    }

    // Update preview texts & portraits
    let previews = [
        (0usize, session.p1_char_cursor, &session.p1_char_confirmed),
        (1usize, session.p2_char_cursor, &session.p2_char_confirmed),
    ];
    for (pidx, cursor, confirmed) in previews {
        let slot = &session.char_slots[cursor];
        let (title, compat, img_path) = match slot {
            CharGridSlot::Character {
                id,
                name,
                portrait_path,
                compat_label,
                select_role,
                ..
            } => (
                format!(
                    "{} ({id}) {}",
                    sanitize_ui_name(id, name),
                    match select_role {
                        crate::config::RosterSelectRole::RootGrid => "[Base]",
                        crate::config::RosterSelectRole::DualListed => "[Base/Sub]",
                        crate::config::RosterSelectRole::SubmenuOnly => "[Submenu]",
                        crate::config::RosterSelectRole::LegacyOldVariant => "[Legacy]",
                        crate::config::RosterSelectRole::ExcludedInternal => "[Internal]",
                    }
                ),
                compat_label.clone(),
                portrait_path.as_deref(),
            ),
            CharGridSlot::Random {
                label,
                portrait_path,
                ..
            } => (
                label.clone(),
                "Random validated roster pick".to_string(),
                portrait_path.as_deref(),
            ),
        };
        let status = match confirmed {
            Some(cid) => format!("LOCKED IN: {cid}"),
            None => "SELECTING...".to_string(),
        };
        for (pm, mut t) in &mut prev_txt_q {
            if pm.0 == pidx {
                **t = format!("P{}\n{title}\nCompat: {compat}\nStatus: {status}", pidx + 1);
            }
        }
        if let Some(rel) = img_path {
            if let Some(h) = ui_assets.get_or_load_image(rel, &asset_server) {
                for (im, mut node_img) in &mut prev_img_q {
                    if im.0 == pidx {
                        node_img.image = h.clone();
                    }
                }
            }
        }
    }

    if session.p1_char_confirmed.is_some() && session.p2_char_confirmed.is_some() {
        next_state.set(AppState::AssistSelection);
    }
}

// ---------- 3. Assist Selection (Dynamic AssistRegistry) ----------

pub fn setup_assist_selection(
    mut commands: Commands,
    mut ui_assets: ResMut<UiAssetsResource>,
    asset_server: Res<AssetServer>,
    mut session: ResMut<MenuSelectionSession>,
    assist_reg: Option<Res<AssistRegistryResource>>,
) {
    if session.assist_slots.is_empty() {
        if let Some(ar) = assist_reg.as_ref() {
            session.build_assist_slots(&ar.0);
        }
    }
    session.p1_assist_confirmed = None;
    session.p2_assist_confirmed = None;
    let bg_tex = ui_assets.get_texture("select_bg");
    let unported_count = assist_reg
        .as_ref()
        .map(|ar| {
            ar.0.manifest
                .assists
                .iter()
                .filter(|m| !m.has_swf_bundle)
                .count()
        })
        .unwrap_or(0);

    let thumbs: Vec<Option<Handle<Image>>> = session
        .assist_slots
        .iter()
        .map(|s| match s {
            AssistGridSlot::Assist { portrait_path, .. }
            | AssistGridSlot::Random { portrait_path, .. } => portrait_path
                .as_deref()
                .and_then(|p| ui_assets.get_or_load_image(p, &asset_server)),
            AssistGridSlot::None => None,
        })
        .collect();

    commands
        .spawn((
            screen_root_bundle(AppState::AssistSelection),
            BackgroundColor(Color::srgb(0.06, 0.05, 0.14)),
        ))
        .with_children(|root| {
            if let Some(bg) = bg_tex {
                root.spawn((
                    ImageNode::new(bg),
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                ));
            }

            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(Val::Px(22.0)),
                ..default()
            })
            .with_children(|col| {
                col.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.04, 0.05, 0.12, 0.85)),
                ))
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new("ASSIST SELECTION (P1 & P2)"),
                        TextFont {
                            font_size: FontSize::Px(20.0),
                            ..default()
                        },
                        TextColor(Color::srgb(1.0, 0.86, 0.28)),
                    ));
                    hdr.spawn((
                        Text::new(format!(
                            "Unported manifest entries excluded: {unported_count} | Esc: Back to Fighters"
                        )),
                        TextFont {
                            font_size: FontSize::Px(12.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.75, 0.82, 0.92)),
                    ));
                });

                // Preview row
                col.spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                })
                .with_children(|row| {
                    for pidx in 0..2 {
                        row.spawn((
                            Node {
                                width: Val::Percent(48.0),
                                padding: UiRect::all(Val::Px(12.0)),
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.06, 0.08, 0.16, 0.88)),
                            BorderColor::all(if pidx == 0 {
                                Color::srgb(0.24, 0.78, 1.0)
                            } else {
                                Color::srgb(1.0, 0.34, 0.42)
                            }),
                        ))
                        .with_children(|b| {
                            b.spawn((
                                AssistPreviewText(pidx),
                                Text::new("..."),
                                TextFont {
                                    font_size: FontSize::Px(14.0),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.95, 0.96, 0.99)),
                            ));
                        });
                    }
                });

                // Assist grid
                col.spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(14.0),
                    flex_wrap: FlexWrap::Wrap,
                    ..default()
                })
                .with_children(|grid| {
                    for (idx, slot) in session.assist_slots.iter().enumerate() {
                        let (title, compat) = match slot {
                            AssistGridSlot::Assist {
                                id,
                                name,
                                compat_label,
                                ..
                            } => (format!("{}\n({id})", sanitize_ui_name(id, name)), compat_label.clone()),
                            AssistGridSlot::Random { label, .. } => {
                                (label.clone(), "Random Validated".into())
                            }
                            AssistGridSlot::None => ("No Assist\n(Disable)".into(), "Optional".into()),
                        };
                        grid.spawn((
                            Button,
                            Hovered::default(),
                            AssistGridCard(idx),
                            Node {
                                width: Val::Px(165.0),
                                padding: UiRect::all(Val::Px(10.0)),
                                border: UiRect::all(Val::Px(2.5)),
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                row_gap: Val::Px(6.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.08, 0.11, 0.22, 0.92)),
                            BorderColor::all(Color::srgb(0.30, 0.42, 0.64)),
                        ))
                        .with_children(|card| {
                            if let Some(img) = thumbs[idx].clone() {
                                card.spawn((
                                    ImageNode::new(img),
                                    Node {
                                        width: Val::Px(64.0),
                                        height: Val::Px(48.0),
                                        ..default()
                                    },
                                ));
                            }
                            card.spawn((
                                Text::new(format!("{title}\n[{compat}]")),
                                TextFont {
                                    font_size: FontSize::Px(12.0),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.92, 0.95, 1.0)),
                            ));
                        });
                    }
                });

                col.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.04, 0.05, 0.12, 0.85)),
                ))
                .with_children(|ftr| {
                    ftr.spawn((
                        Text::new("P1: A/D + J Confirm (K Cancel) | P2: Arrows + Num1/Slash Confirm | Esc: Back"),
                        TextFont {
                            font_size: FontSize::Px(12.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.82, 0.88, 0.96)),
                    ));
                });
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_assist_selection(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut session: ResMut<MenuSelectionSession>,
    assist_reg: Option<Res<AssistRegistryResource>>,
    audio_cfg: Res<AudioConfigResource>,
    audio_handles: Option<Res<AudioHandlesResource>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut card_q: Query<(
        Ref<Hovered>,
        Option<Ref<Pressed>>,
        &AssistGridCard,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut prev_q: Query<(&AssistPreviewText, &mut Text)>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
        next_state.set(AppState::CharacterSelection);
        return;
    }
    let Some(assist_reg) = assist_reg.as_ref() else {
        return;
    };
    let len = session.assist_slots.len();
    if len == 0 {
        return;
    }
    let is_training = session.mode == GameModeKind::Training;
    let p1_drives_p2 = is_training && session.p1_assist_confirmed.is_some();

    if session.p1_assist_confirmed.is_none() {
        if keys.just_pressed(KeyCode::KeyA) || keys.just_pressed(KeyCode::KeyW) {
            session.p1_assist_cursor = (session.p1_assist_cursor + len - 1) % len;
            play_ui_sfx(
                &mut commands,
                &audio_cfg,
                audio_handles.as_deref(),
                "menu_select",
            );
        } else if keys.just_pressed(KeyCode::KeyD) || keys.just_pressed(KeyCode::KeyS) {
            session.p1_assist_cursor = (session.p1_assist_cursor + 1) % len;
            play_ui_sfx(
                &mut commands,
                &audio_cfg,
                audio_handles.as_deref(),
                "menu_select",
            );
        }
        if keys.just_pressed(KeyCode::KeyJ) || keys.just_pressed(KeyCode::Enter) {
            let c = session.p1_assist_cursor;
            let picked = session.resolve_assist_slot(c, &assist_reg.0);
            session.p1_assist_confirmed = Some(picked);
            play_ui_sfx(
                &mut commands,
                &audio_cfg,
                audio_handles.as_deref(),
                "menu_confirm",
            );
        }
    } else if keys.just_pressed(KeyCode::KeyK) || keys.just_pressed(KeyCode::Backspace) {
        if p1_drives_p2 && session.p2_assist_confirmed.is_some() {
            session.p2_assist_confirmed = None;
        } else {
            session.p1_assist_confirmed = None;
        }
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
    }

    let p2_prev = keys.just_pressed(KeyCode::ArrowLeft)
        || keys.just_pressed(KeyCode::ArrowUp)
        || (p1_drives_p2 && (keys.just_pressed(KeyCode::KeyA) || keys.just_pressed(KeyCode::KeyW)));
    let p2_next = keys.just_pressed(KeyCode::ArrowRight)
        || keys.just_pressed(KeyCode::ArrowDown)
        || (p1_drives_p2 && (keys.just_pressed(KeyCode::KeyD) || keys.just_pressed(KeyCode::KeyS)));
    let p2_confirm = keys.just_pressed(KeyCode::Numpad1)
        || keys.just_pressed(KeyCode::Slash)
        || (p1_drives_p2
            && (keys.just_pressed(KeyCode::KeyJ) || keys.just_pressed(KeyCode::Enter)));
    if session.p2_assist_confirmed.is_none() {
        if p2_prev {
            session.p2_assist_cursor = (session.p2_assist_cursor + len - 1) % len;
            play_ui_sfx(
                &mut commands,
                &audio_cfg,
                audio_handles.as_deref(),
                "menu_select",
            );
        } else if p2_next {
            session.p2_assist_cursor = (session.p2_assist_cursor + 1) % len;
            play_ui_sfx(
                &mut commands,
                &audio_cfg,
                audio_handles.as_deref(),
                "menu_select",
            );
        }
        if p2_confirm {
            let c = session.p2_assist_cursor;
            let picked = session.resolve_assist_slot(c, &assist_reg.0);
            session.p2_assist_confirmed = Some(picked);
            play_ui_sfx(
                &mut commands,
                &audio_cfg,
                audio_handles.as_deref(),
                "menu_confirm",
            );
        }
    } else if keys.just_pressed(KeyCode::Numpad2) || keys.just_pressed(KeyCode::ShiftRight) {
        session.p2_assist_confirmed = None;
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
    }

    for (hovered, pressed, card, mut bg, mut border) in &mut card_q {
        if was_pressed(pressed) {
            if session.p1_assist_confirmed.is_none() {
                session.p1_assist_cursor = card.0;
                let picked = session.resolve_assist_slot(card.0, &assist_reg.0);
                session.p1_assist_confirmed = Some(picked);
                play_ui_sfx(
                    &mut commands,
                    &audio_cfg,
                    audio_handles.as_deref(),
                    "menu_confirm",
                );
            } else if session.p2_assist_confirmed.is_none() {
                session.p2_assist_cursor = card.0;
                let picked = session.resolve_assist_slot(card.0, &assist_reg.0);
                session.p2_assist_confirmed = Some(picked);
                play_ui_sfx(
                    &mut commands,
                    &audio_cfg,
                    audio_handles.as_deref(),
                    "menu_confirm",
                );
            }
        } else if hover_newly_entered(hovered) {
            if session.p1_assist_confirmed.is_none() {
                session.p1_assist_cursor = card.0;
            } else if session.p2_assist_confirmed.is_none() {
                session.p2_assist_cursor = card.0;
            }
        }
        let is_p1 = session.p1_assist_cursor == card.0;
        let is_p2 = session.p2_assist_cursor == card.0;
        *border = BorderColor::all(match (is_p1, is_p2) {
            (true, true) => Color::srgb(0.95, 0.78, 0.22),
            (true, false) => Color::srgb(0.24, 0.80, 1.0),
            (false, true) => Color::srgb(1.0, 0.34, 0.42),
            (false, false) => Color::srgb(0.28, 0.38, 0.58),
        });
        *bg = BackgroundColor(if is_p1 || is_p2 {
            Color::srgba(0.14, 0.22, 0.38, 0.96)
        } else {
            Color::srgba(0.08, 0.11, 0.22, 0.90)
        });
    }

    let slot_label = |idx: usize| -> String {
        match session.assist_slots.get(idx) {
            Some(AssistGridSlot::Assist { id, name, .. }) => {
                format!("{} ({id})", sanitize_ui_name(id, name))
            }
            Some(AssistGridSlot::Random { label, .. }) => label.clone(),
            _ => "None".into(),
        }
    };
    for (m, mut t) in &mut prev_q {
        let cur = if m.0 == 0 {
            session.p1_assist_cursor
        } else {
            session.p2_assist_cursor
        };
        let lock = if m.0 == 0 {
            &session.p1_assist_confirmed
        } else {
            &session.p2_assist_confirmed
        };
        let status = match lock {
            Some(Some(aid)) => format!("LOCKED: {aid}"),
            Some(None) => "LOCKED: No Assist".into(),
            None => "SELECTING...".into(),
        };
        **t = format!("P{} Assist: {}\nStatus: {status}", m.0 + 1, slot_label(cur));
    }

    if session.p1_assist_confirmed.is_some() && session.p2_assist_confirmed.is_some() {
        next_state.set(AppState::StageSelection);
    }
}

// ---------- 4. Stage Selection (Dynamic StageRegistry + Thumbnails) ----------

const STAGE_CARDS_PER_PAGE: usize = 8;

pub fn setup_stage_selection(
    mut commands: Commands,
    mut ui_assets: ResMut<UiAssetsResource>,
    asset_server: Res<AssetServer>,
    mut session: ResMut<MenuSelectionSession>,
    stage_reg: Option<Res<StageRegistryResource>>,
) {
    if let Some(sr) = stage_reg.as_ref() {
        session.build_stage_slots(&sr.0);
    } else {
        session.stage_slots.clear();
        session.stage_cursor = 0;
    }
    session.stage_page = session.stage_cursor / STAGE_CARDS_PER_PAGE;
    session.validation_banner = None;
    let bg_tex = ui_assets.get_texture("select_bg");

    let mut stage_cards = Vec::with_capacity(session.stage_slots.len());
    for (idx, slot) in session.stage_slots.iter().enumerate() {
        match slot {
            StageGridSlot::Random { label, preview_img } => {
                let thumb = preview_img.as_deref().and_then(|rel| {
                    let full = format!("imported/assets/{rel}");
                    ui_assets.get_or_load_image(&full, &asset_server)
                });
                stage_cards.push((
                    idx,
                    "random".to_string(),
                    label.clone(),
                    0usize,
                    0.0f32,
                    thumb,
                    true,
                ));
            }
            StageGridSlot::Playable {
                id,
                name,
                floors_len,
                width,
                preview_img,
                ..
            } => {
                let thumb = preview_img
                    .as_deref()
                    .and_then(|rel| {
                        let full = format!("imported/assets/{rel}");
                        ui_assets.get_or_load_image(&full, &asset_server)
                    })
                    .or_else(|| {
                        let full = format!("generated/stages/{id}/thumbnail.png");
                        ui_assets.get_or_load_image(&full, &asset_server)
                    });
                stage_cards.push((
                    idx,
                    id.clone(),
                    sanitize_ui_name(id, name),
                    *floors_len,
                    *width,
                    thumb,
                    false,
                ));
            }
        }
    }

    let cur_page = session.stage_page;
    let page_count = session
        .stage_slots
        .len()
        .div_ceil(STAGE_CARDS_PER_PAGE)
        .max(1);

    commands
        .spawn((
            screen_root_bundle(AppState::StageSelection),
            BackgroundColor(Color::srgb(0.06, 0.05, 0.14)),
        ))
        .with_children(|root| {
            if let Some(bg) = bg_tex {
                root.spawn((
                    ImageNode::new(bg),
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                ));
            }
            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(Val::Px(18.0)),
                row_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|col| {
                col.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.04, 0.05, 0.12, 0.88)),
                ))
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new("STAGE SELECTION (Arena & Geometry)"),
                        TextFont {
                            font_size: FontSize::Px(19.0),
                            ..default()
                        },
                        TextColor(Color::srgb(1.0, 0.86, 0.28)),
                    ));
                    hdr.spawn((
                        Text::new(
                            "WASD/Arrows: Select | Q/E: Page | J/Enter/Click: Start | Esc: Back",
                        ),
                        TextFont {
                            font_size: FontSize::Px(11.5),
                            ..default()
                        },
                        TextColor(Color::srgb(0.75, 0.82, 0.92)),
                    ));
                });

                // Pagination Bar
                col.spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(14.0),
                    ..default()
                })
                .with_children(|pbar| {
                    pbar.spawn((
                        Button,
                        Hovered::default(),
                        StagePageNavBtn(-1),
                        Node {
                            padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                            border: UiRect::all(Val::Px(2.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.10, 0.14, 0.26, 0.92)),
                        BorderColor::all(Color::srgb(0.36, 0.56, 0.86)),
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new("< Prev [Q]"),
                            TextFont {
                                font_size: FontSize::Px(12.0),
                                ..default()
                            },
                            TextColor(Color::WHITE),
                        ));
                    });
                    pbar.spawn((
                        StagePageText,
                        Text::new(format!(
                            "Page {} / {} ({} Playable + Random)",
                            cur_page + 1,
                            page_count,
                            stage_cards.iter().filter(|c| !c.6).count()
                        )),
                        TextFont {
                            font_size: FontSize::Px(13.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.92, 0.95, 1.0)),
                    ));
                    pbar.spawn((
                        Button,
                        Hovered::default(),
                        StagePageNavBtn(1),
                        Node {
                            padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                            border: UiRect::all(Val::Px(2.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.10, 0.14, 0.26, 0.92)),
                        BorderColor::all(Color::srgb(0.36, 0.56, 0.86)),
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new("Next [E] >"),
                            TextFont {
                                font_size: FontSize::Px(12.0),
                                ..default()
                            },
                            TextColor(Color::WHITE),
                        ));
                    });
                });

                // Paginated 4x2 Stage Grid (fits cleanly from 800x600 up to 2560x1440)
                col.spawn(Node {
                    width: Val::Percent(100.0),
                    max_width: Val::Px(760.0),
                    align_self: AlignSelf::Center,
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(10.0),
                    row_gap: Val::Px(10.0),
                    flex_wrap: FlexWrap::Wrap,
                    ..default()
                })
                .with_children(|row| {
                    for (idx, id, name, floors_len, width, thumb, is_random) in stage_cards {
                        let visible_now = idx / STAGE_CARDS_PER_PAGE == cur_page;
                        row.spawn((
                            Button,
                            Hovered::default(),
                            StageGridCard(idx),
                            Node {
                                display: if visible_now {
                                    Display::Flex
                                } else {
                                    Display::None
                                },
                                width: Val::Px(168.0),
                                padding: UiRect::all(Val::Px(6.0)),
                                border: UiRect::all(Val::Px(2.5)),
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                row_gap: Val::Px(4.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.07, 0.10, 0.20, 0.92)),
                            BorderColor::all(Color::srgb(0.32, 0.45, 0.72)),
                        ))
                        .with_children(|card| {
                            if let Some(img) = thumb {
                                card.spawn((
                                    ImageNode::new(img),
                                    Node {
                                        width: Val::Px(150.0),
                                        height: Val::Px(84.0),
                                        ..default()
                                    },
                                ));
                            }
                            let sub = if is_random {
                                "All Playable Arenas".to_string()
                            } else {
                                format!("{id} | {width:.0}px | Fl:{floors_len}")
                            };
                            card.spawn((
                                Text::new(format!("{name}\n{sub}")),
                                TextFont {
                                    font_size: FontSize::Px(11.0),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.95, 0.97, 1.0)),
                            ));
                        });
                    }
                });

                col.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::all(Val::Px(10.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.04, 0.05, 0.12, 0.90)),
                ))
                .with_children(|info| {
                    info.spawn((
                        StagePreviewPanelText,
                        Text::new("Select a stage to inspect geometry and BGM..."),
                        TextFont {
                            font_size: FontSize::Px(12.5),
                            ..default()
                        },
                        TextColor(Color::srgb(0.86, 0.92, 1.0)),
                    ));
                });
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_stage_selection(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut session: ResMut<MenuSelectionSession>,
    catalog: Res<AssetCatalogResource>,
    stage_reg: Option<Res<StageRegistryResource>>,
    assist_reg: Option<Res<AssistRegistryResource>>,
    mut loading: ResMut<MatchLoadingState>,
    audio_cfg: Res<AudioConfigResource>,
    audio_handles: Option<Res<AudioHandlesResource>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut card_q: Query<(
        Ref<Hovered>,
        Option<Ref<Pressed>>,
        &StageGridCard,
        &mut Node,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut nav_q: Query<
        (
            Ref<Hovered>,
            Option<Ref<Pressed>>,
            &StagePageNavBtn,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        Without<StageGridCard>,
    >,
    mut page_text_q: Query<&mut Text, (With<StagePageText>, Without<StagePreviewPanelText>)>,
    mut detail_q: Query<&mut Text, With<StagePreviewPanelText>>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
        next_state.set(AppState::AssistSelection);
        return;
    }
    let Some(stage_reg) = stage_reg.as_ref() else {
        return;
    };
    let len = session.stage_slots.len();
    if len == 0 {
        return;
    }
    let page_count = len.div_ceil(STAGE_CARDS_PER_PAGE).max(1);
    let mut moved = false;

    if keys.just_pressed(KeyCode::KeyA) || keys.just_pressed(KeyCode::ArrowLeft) {
        session.stage_cursor = (session.stage_cursor + len - 1) % len;
        moved = true;
    } else if keys.just_pressed(KeyCode::KeyD) || keys.just_pressed(KeyCode::ArrowRight) {
        session.stage_cursor = (session.stage_cursor + 1) % len;
        moved = true;
    } else if keys.just_pressed(KeyCode::KeyW) || keys.just_pressed(KeyCode::ArrowUp) {
        session.stage_cursor = if session.stage_cursor >= 4 {
            session.stage_cursor - 4
        } else {
            (session.stage_cursor + len.saturating_sub(4)).min(len - 1)
        };
        moved = true;
    } else if keys.just_pressed(KeyCode::KeyS) || keys.just_pressed(KeyCode::ArrowDown) {
        session.stage_cursor = (session.stage_cursor + 4) % len;
        moved = true;
    } else if keys.just_pressed(KeyCode::KeyQ)
        || keys.just_pressed(KeyCode::BracketLeft)
        || keys.just_pressed(KeyCode::PageUp)
    {
        let next_p = (session.stage_page + page_count - 1) % page_count;
        session.stage_cursor = (next_p * STAGE_CARDS_PER_PAGE).min(len - 1);
        moved = true;
    } else if keys.just_pressed(KeyCode::KeyE)
        || keys.just_pressed(KeyCode::BracketRight)
        || keys.just_pressed(KeyCode::PageDown)
    {
        let next_p = (session.stage_page + 1) % page_count;
        session.stage_cursor = (next_p * STAGE_CARDS_PER_PAGE).min(len - 1);
        moved = true;
    }

    for (hovered, pressed, nav, mut bg, mut border) in &mut nav_q {
        if was_pressed(pressed) {
            let next_p = if nav.0 < 0 {
                (session.stage_page + page_count - 1) % page_count
            } else {
                (session.stage_page + 1) % page_count
            };
            session.stage_cursor = (next_p * STAGE_CARDS_PER_PAGE).min(len - 1);
            moved = true;
        }
        apply_button_style(
            &mut bg,
            &mut border,
            MenuButtonRole::Standard,
            false,
            hovered.get(),
        );
    }

    if moved {
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
    }

    let mut confirmed = keys.just_pressed(KeyCode::KeyJ)
        || keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Space);

    session.stage_page = session.stage_cursor / STAGE_CARDS_PER_PAGE;
    let cur_page = session.stage_page;

    for (hovered, pressed, card, mut node, mut bg, mut border) in &mut card_q {
        node.display = if card.0 / STAGE_CARDS_PER_PAGE == cur_page {
            Display::Flex
        } else {
            Display::None
        };
        let is_hovered = hovered.get();
        if was_pressed(pressed) {
            session.stage_cursor = card.0;
            session.stage_page = card.0 / STAGE_CARDS_PER_PAGE;
            confirmed = true;
        } else if hover_newly_entered(hovered) && session.stage_cursor != card.0 {
            session.stage_cursor = card.0;
            session.stage_page = card.0 / STAGE_CARDS_PER_PAGE;
        }
        let sel = session.stage_cursor == card.0;
        apply_button_style(
            &mut bg,
            &mut border,
            MenuButtonRole::Standard,
            sel,
            is_hovered,
        );
    }

    for mut pt in &mut page_text_q {
        **pt = format!(
            "Page {} / {} ({} Playable + Random)",
            session.stage_page + 1,
            page_count,
            stage_reg.0.stages.len()
        );
    }

    if let Some(slot) = session.stage_slots.get(session.stage_cursor) {
        let mode_lbl = if session.mode == GameModeKind::Training {
            "Training"
        } else {
            "Versus"
        };
        let summary_str = match slot {
            StageGridSlot::Random { label, .. } => format!(
                "Selected Stage: {label} (random) | Picks deterministically among {} native arenas on Start | Matchup ({mode_lbl}): {} vs {}",
                stage_reg.0.stages.len(),
                session.p1_char_confirmed.as_deref().unwrap_or("?"),
                session.p2_char_confirmed.as_deref().unwrap_or("?"),
            ),
            StageGridSlot::Playable {
                id,
                name,
                floors_len,
                player_bottom,
                left,
                right,
                bgm,
                ..
            } => format!(
                "Selected Stage: {} ({}) | X Bounds: {:.0}..{:.0} | FloorY: {:.0} | Elevated Floors: {} | BGM: {} | Matchup ({mode_lbl}): {} vs {}",
                sanitize_ui_name(id, name),
                id,
                left,
                right,
                player_bottom,
                floors_len,
                bgm.as_deref().unwrap_or("default"),
                session.p1_char_confirmed.as_deref().unwrap_or("?"),
                session.p2_char_confirmed.as_deref().unwrap_or("?"),
            ),
        };
        for mut t in &mut detail_q {
            **t = format!(
                "{summary_str}{}",
                session
                    .validation_banner
                    .as_deref()
                    .map(|e| format!("\nERROR: {e}"))
                    .unwrap_or_default(),
            );
        }
    }

    if confirmed {
        let st_cursor = session.stage_cursor;
        let Some(resolved_stage_id) = session.resolve_stage_slot(st_cursor, &stage_reg.0) else {
            return;
        };
        let Some(ar) = assist_reg.as_ref() else {
            return;
        };
        let p1_char = session
            .p1_char_confirmed
            .clone()
            .unwrap_or_else(|| "ichigo".into());
        let p2_char = session
            .p2_char_confirmed
            .clone()
            .unwrap_or_else(|| "naruto".into());
        let p1_assist = session.p1_assist_confirmed.clone().unwrap_or(None);
        let p2_assist = session.p2_assist_confirmed.clone().unwrap_or(None);

        let mut mcfg = MatchConfig {
            mode: session.mode,
            p1_character_id: p1_char,
            p2_character_id: p2_char,
            p1_assist_id: p1_assist,
            p2_assist_id: p2_assist,
            stage_id: resolved_stage_id,
            round_rules: RoundRulesConfig::for_mode(session.mode),
            seed: session.seed_counter,
            ..Default::default()
        };
        match mcfg.validate_against_catalog(&catalog.char_summaries, &stage_reg.0, &ar.0) {
            Ok(summary) => {
                mcfg.asset_fingerprint = summary.expected_fingerprint;
                match loading.prepare_for_config(&mcfg, &catalog.char_summaries) {
                    Ok(()) => {
                        session.pending_match_config = mcfg;
                        play_ui_sfx(
                            &mut commands,
                            &audio_cfg,
                            audio_handles.as_deref(),
                            "menu_enter",
                        );
                        next_state.set(AppState::MatchLoading);
                    }
                    Err(err) => {
                        session.validation_banner = Some(err.to_string());
                    }
                }
            }
            Err(err) => {
                session.validation_banner = Some(err.to_string());
            }
        }
    }
}

// ---------- 5. Real Match Loading (`AppState::MatchLoading`) ----------

pub fn setup_match_loading(
    mut commands: Commands,
    ui_assets: Res<UiAssetsResource>,
    session: Res<MenuSelectionSession>,
    catalog: Res<AssetCatalogResource>,
    mut loading: ResMut<MatchLoadingState>,
) {
    if loading.steps.is_empty() && loading.error.is_none() {
        if let Err(err) =
            loading.prepare_for_config(&session.pending_match_config, &catalog.char_summaries)
        {
            loading.error = Some(err.to_string());
        }
    }
    let bg_tex = ui_assets.get_texture("loading_bg");

    commands
        .spawn((
            screen_root_bundle(AppState::MatchLoading),
            BackgroundColor(Color::srgb(0.04, 0.05, 0.09)),
        ))
        .with_children(|root| {
            if let Some(bg) = bg_tex {
                root.spawn((
                    ImageNode::new(bg),
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                ));
            }
            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(16.0),
                padding: UiRect::all(Val::Px(32.0)),
                ..default()
            })
            .with_children(|center| {
                center.spawn((
                    Text::new(format!(
                        "{} VS {}  @  {}",
                        session.pending_match_config.p1_character_id.to_uppercase(),
                        session.pending_match_config.p2_character_id.to_uppercase(),
                        session.pending_match_config.stage_id.to_uppercase(),
                    )),
                    TextFont {
                        font_size: FontSize::Px(22.0),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.86, 0.28)),
                ));

                center
                    .spawn((
                        Node {
                            width: Val::Px(460.0),
                            height: Val::Px(22.0),
                            border: UiRect::all(Val::Px(2.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.06, 0.08, 0.14, 0.92)),
                        BorderColor::all(Color::srgb(0.32, 0.72, 0.96)),
                    ))
                    .with_children(|bar| {
                        bar.spawn((
                            LoadingProgressFill,
                            Node {
                                width: Val::Percent(0.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.24, 0.84, 0.42)),
                        ));
                    });

                center.spawn((
                    LoadingStatusText,
                    Text::new("Loading match assets..."),
                    TextFont {
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.92, 0.95, 1.0)),
                ));

                center
                    .spawn((
                        Button,
                        Hovered::default(),
                        LoadingBackButton,
                        Node {
                            padding: UiRect::axes(Val::Px(16.0), Val::Px(8.0)),
                            border: UiRect::all(Val::Px(2.0)),
                            display: Display::None,
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.45, 0.12, 0.14, 0.94)),
                        BorderColor::all(Color::srgb(1.0, 0.42, 0.42)),
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new("BACK TO MAIN MENU (Esc)"),
                            TextFont {
                                font_size: FontSize::Px(13.0),
                                ..default()
                            },
                            TextColor(Color::WHITE),
                        ));
                    });
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_match_loading(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    asset_server: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
    mut session: ResMut<MenuSelectionSession>,
    mut loading: ResMut<MatchLoadingState>,
    asset_root: Option<Res<crate::asset_root::AssetRoot>>,
    stage_reg: Option<Res<StageRegistryResource>>,
    assist_reg: Option<Res<AssistRegistryResource>>,
    mut series: ResMut<MatchSeriesState>,
    mut sim_buf: ResMut<BufferedMatchInput>,
    mut training: ResMut<TrainingConfig>,
    mut next_state: ResMut<NextState<AppState>>,
    mut fill_q: Query<&mut Node, With<LoadingProgressFill>>,
    mut txt_q: Query<&mut Text, With<LoadingStatusText>>,
    mut back_q: Query<
        (Option<Ref<Pressed>>, &mut Node),
        (With<LoadingBackButton>, Without<LoadingProgressFill>),
    >,
) {
    if let Some(err) = &loading.error {
        for mut t in &mut txt_q {
            **t = format!("Asset Load / Validation Error:\n{err}");
        }
        for (pressed, mut node) in &mut back_q {
            node.display = Display::Flex;
            if pressed.as_ref().is_some_and(Ref::is_added) || keys.just_pressed(KeyCode::Escape) {
                loading.steps.clear();
                loading.error = None;
                next_state.set(AppState::MainMenu);
                return;
            }
        }
        if keys.just_pressed(KeyCode::Escape) {
            loading.steps.clear();
            loading.error = None;
            next_state.set(AppState::MainMenu);
        }
        return;
    }

    let (Some(stage_reg), Some(assist_reg)) = (stage_reg.as_ref(), assist_reg.as_ref()) else {
        loading.error = Some("Stage or Assist registry unavailable".into());
        return;
    };

    match loading.advance_one_step(
        &mut session.pending_match_config,
        &stage_reg.0,
        &assist_reg.0,
        &asset_server,
        &mut layouts,
        asset_root.as_deref(),
    ) {
        Ok(Some((char_reg, char_render, stage_render, assist_render, sim))) => {
            let hp0 = sim.fighters[0].hp;
            let hp1 = sim.fighters[1].hp;
            commands.insert_resource(CharacterRegistryResource(char_reg));
            commands.insert_resource(char_render);
            commands.insert_resource(stage_render);
            commands.insert_resource(assist_render);
            commands.insert_resource(session.pending_match_config.clone());
            commands.insert_resource(MatchRuntimeState { sim, paused: false });
            commands.insert_resource(DevClipPreviewState::default());
            series.reset_for_new_match(hp0, hp1);
            sim_buf.clear();
            sim_buf.p2_mode = if session.pending_match_config.mode == GameModeKind::Training {
                training.dummy_mode
            } else {
                crate::input::P2ControlMode::Human
            };
            if session.pending_match_config.mode == GameModeKind::Training {
                training.idle_recovery_ticks = [0, 0];
            }
            loading.steps.clear();
            next_state.set(AppState::InMatch);
            return;
        }
        Ok(None) => {}
        Err(err) => {
            loading.error = Some(err);
            return;
        }
    }

    let pct = loading.progress_ratio() * 100.0;
    for mut node in &mut fill_q {
        node.width = Val::Percent(pct);
    }
    for mut t in &mut txt_q {
        **t = format!(
            "{} ({}/{})",
            loading.current_label,
            loading.completed,
            loading.steps.len()
        );
    }
}

// ---------- 6. Pause Overlay (`AppState::Paused`, + Training Options) ----------

pub fn setup_pause_menu(
    mut commands: Commands,
    mut session: ResMut<MenuSelectionSession>,
    match_cfg: Option<Res<MatchConfig>>,
) {
    session.pause_menu_index = 0;
    let is_training = match_cfg
        .as_ref()
        .is_some_and(|c| c.mode == GameModeKind::Training);

    let items: Vec<&str> = if is_training {
        vec![
            "RESUME PRACTICE",
            "CYCLE DUMMY (Stand/Guard/Human)",
            "TOGGLE INFINITE QI/HP",
            "RESET POSITIONS & RESOURCES",
            "SETTINGS",
            "CHARACTER SELECT",
            "MAIN MENU",
        ]
    } else {
        vec![
            "RESUME MATCH",
            "RESTART MATCH",
            "SETTINGS",
            "CHARACTER SELECT",
            "MAIN MENU",
        ]
    };

    commands
        .spawn((
            DespawnOnExit(AppState::Paused),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.06, 0.72)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(380.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(20.0)),
                    row_gap: Val::Px(8.0),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.06, 0.08, 0.14, 0.96)),
                BorderColor::all(Color::srgb(0.95, 0.76, 0.26)),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new(if is_training {
                        "TRAINING PAUSED"
                    } else {
                        "PAUSED"
                    }),
                    TextFont {
                        font_size: FontSize::Px(22.0),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.86, 0.28)),
                ));

                panel.spawn((
                    PauseStatusText,
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.75, 0.85, 0.96)),
                ));

                for (idx, lbl) in items.iter().enumerate() {
                    panel
                        .spawn((
                            Button,
                            Hovered::default(),
                            PauseMenuItem(idx),
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.10, 0.14, 0.26, 0.92)),
                            BorderColor::all(Color::srgb(0.28, 0.44, 0.72)),
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(*lbl),
                                TextFont {
                                    font_size: FontSize::Px(14.0),
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));
                        });
                }
            });
        });
}

#[derive(SystemParam)]
pub struct MatchRegistriesParam<'w> {
    pub char_reg: Option<Res<'w, CharacterRegistryResource>>,
    pub stage_reg: Option<Res<'w, StageRegistryResource>>,
    pub assist_reg: Option<Res<'w, AssistRegistryResource>>,
}

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct CleanupEntitiesParam<'w, 's> {
    pub match_entities: Query<
        'w,
        's,
        Entity,
        Or<(
            With<crate::rendering::FighterSlotMarker>,
            With<crate::rendering::StageLayerMarker>,
            With<crate::rendering::ProjectileSpriteMarker>,
            With<crate::rendering::AssistSpriteMarker>,
            With<crate::rendering::NestedSpriteMarker>,
        )>,
    >,
    pub hud_entities: Query<'w, 's, Entity, With<crate::ui::BattleHudRoot>>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_pause_menu(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut session: ResMut<MenuSelectionSession>,
    match_cfg: Option<Res<MatchConfig>>,
    mut training: ResMut<TrainingConfig>,
    mut sim_buf: ResMut<BufferedMatchInput>,
    mut runtime: Option<ResMut<MatchRuntimeState>>,
    mut series: ResMut<MatchSeriesState>,
    regs: MatchRegistriesParam,
    audio_cfg: Res<AudioConfigResource>,
    audio_handles: Option<Res<AudioHandlesResource>>,
    cleanup_q: CleanupEntitiesParam,
    mut next_state: ResMut<NextState<AppState>>,
    mut btn_q: Query<(
        Ref<Hovered>,
        Option<Ref<Pressed>>,
        &PauseMenuItem,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut status_q: Query<&mut Text, With<PauseStatusText>>,
) {
    let is_training = match_cfg
        .as_ref()
        .is_some_and(|c| c.mode == GameModeKind::Training);
    let item_count = if is_training { 7 } else { 5 };

    if keys.just_pressed(KeyCode::Escape) {
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_confirm",
        );
        next_state.set(AppState::InMatch);
        return;
    }

    if keys.just_pressed(KeyCode::KeyW) || keys.just_pressed(KeyCode::ArrowUp) {
        session.pause_menu_index = (session.pause_menu_index + item_count - 1) % item_count;
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
    } else if keys.just_pressed(KeyCode::KeyS) || keys.just_pressed(KeyCode::ArrowDown) {
        session.pause_menu_index = (session.pause_menu_index + 1) % item_count;
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
    }

    let mut trigger: Option<usize> =
        if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::KeyJ) {
            Some(session.pause_menu_index)
        } else {
            None
        };

    for (hovered, pressed, item, mut bg, mut border) in &mut btn_q {
        let is_hovered = hovered.get();
        if was_pressed(pressed) {
            session.pause_menu_index = item.0;
            trigger = Some(item.0);
        } else if hover_newly_entered(hovered) && session.pause_menu_index != item.0 {
            session.pause_menu_index = item.0;
        }
        let sel = session.pause_menu_index == item.0;
        apply_button_style(
            &mut bg,
            &mut border,
            MenuButtonRole::Standard,
            sel,
            is_hovered,
        );
    }

    for mut t in &mut status_q {
        **t = if is_training {
            format!(
                "Dummy: {} | Regen/Inf: HP={} Qi={} Inf={}",
                training.dummy_mode.label(),
                training.recover_hp,
                training.recover_qi,
                training.infinite_resources
            )
        } else {
            format!("Round {} | Esc: Resume", series.round_number)
        };
    }

    let Some(idx) = trigger else {
        return;
    };

    let rebuild_match_sim = |rt: &mut MatchRuntimeState, ser: &mut MatchSeriesState| {
        if let (Some(cfg), Some(cr), Some(sr), Some(ar)) = (
            match_cfg.as_ref(),
            regs.char_reg.as_ref(),
            regs.stage_reg.as_ref(),
            regs.assist_reg.as_ref(),
        ) {
            if let Ok((p1_i, p2_i, st_i, a1_i, a2_i)) = cfg.validate_loaded(&cr.0, &sr.0, &ar.0) {
                let st_asset = sr.0.get(st_i);
                let stage_cfg = st_asset
                    .map(|s| StageSimConfig::from_stage(&s.stage, &s.floors))
                    .unwrap_or_else(StageSimConfig::default_sandbox);
                let mut sim = MatchSimState::new_match_configured(
                    p1_i,
                    p2_i,
                    stage_cfg,
                    a1_i,
                    a2_i,
                    &cr.0.variants,
                    &ar.0.assists,
                );
                sim.round_timer_secs = cfg.round_rules.round_time_secs;
                if cfg.mode == GameModeKind::Training {
                    for f in &mut sim.fighters {
                        f.qi = f.qi_max;
                    }
                }
                sim.asset_fingerprint = compute_match_asset_fingerprint_with_closures(
                    p1_i,
                    p2_i,
                    &cr.0.variants,
                    st_asset.map(|s| &s.stage),
                    a1_i.and_then(|i| ar.0.get(i)),
                    a2_i.and_then(|i| ar.0.get(i)),
                );
                ser.reset_for_new_match(sim.fighters[0].hp, sim.fighters[1].hp);
                rt.sim = sim;
                rt.paused = false;
            }
        }
    };

    if is_training {
        match idx {
            0 => next_state.set(AppState::InMatch),
            1 => {
                training.dummy_mode = training.dummy_mode.cycle();
                sim_buf.p2_mode = training.dummy_mode;
                play_ui_sfx(
                    &mut commands,
                    &audio_cfg,
                    audio_handles.as_deref(),
                    "menu_confirm",
                );
            }
            2 => {
                training.infinite_resources = !training.infinite_resources;
                training.recover_hp = true;
                training.recover_qi = true;
                play_ui_sfx(
                    &mut commands,
                    &audio_cfg,
                    audio_handles.as_deref(),
                    "menu_confirm",
                );
            }
            3 => {
                if let Some(ref mut rt) = runtime {
                    rebuild_match_sim(rt, &mut series);
                }
                next_state.set(AppState::InMatch);
            }
            4 => {
                session.settings_return_state = AppState::Paused;
                next_state.set(AppState::Settings);
            }
            5 => {
                cleanup_for_menu_return(
                    &mut commands,
                    &cleanup_q.match_entities,
                    &cleanup_q.hud_entities,
                    &mut sim_buf,
                );
                next_state.set(AppState::CharacterSelection);
            }
            6 => {
                cleanup_for_menu_return(
                    &mut commands,
                    &cleanup_q.match_entities,
                    &cleanup_q.hud_entities,
                    &mut sim_buf,
                );
                next_state.set(AppState::MainMenu);
            }
            _ => {}
        }
    } else {
        match idx {
            0 => next_state.set(AppState::InMatch),
            1 => {
                if let Some(ref mut rt) = runtime {
                    rebuild_match_sim(rt, &mut series);
                }
                next_state.set(AppState::InMatch);
            }
            2 => {
                session.settings_return_state = AppState::Paused;
                next_state.set(AppState::Settings);
            }
            3 => {
                cleanup_for_menu_return(
                    &mut commands,
                    &cleanup_q.match_entities,
                    &cleanup_q.hud_entities,
                    &mut sim_buf,
                );
                next_state.set(AppState::CharacterSelection);
            }
            4 => {
                cleanup_for_menu_return(
                    &mut commands,
                    &cleanup_q.match_entities,
                    &cleanup_q.hud_entities,
                    &mut sim_buf,
                );
                next_state.set(AppState::MainMenu);
            }
            _ => {}
        }
    }
}

#[allow(clippy::type_complexity)]
pub fn cleanup_for_menu_return(
    commands: &mut Commands,
    match_entities: &Query<
        Entity,
        Or<(
            With<crate::rendering::FighterSlotMarker>,
            With<crate::rendering::StageLayerMarker>,
            With<crate::rendering::ProjectileSpriteMarker>,
            With<crate::rendering::AssistSpriteMarker>,
            With<crate::rendering::NestedSpriteMarker>,
        )>,
    >,
    hud_entities: &Query<Entity, With<crate::ui::BattleHudRoot>>,
    sim_buf: &mut BufferedMatchInput,
) {
    for ent in match_entities.iter() {
        commands.entity(ent).despawn();
    }
    for ent in hud_entities.iter() {
        commands.entity(ent).despawn();
    }
    commands.remove_resource::<crate::ui::HudVisualState>();
    cleanup_loaded_match_resources(commands);
    sim_buf.clear();
}

// ---------- 7. Round Result & Match Result ----------

pub fn setup_round_result(mut commands: Commands, mut series: ResMut<MatchSeriesState>) {
    series.result_hold_ticks = 120; // 2 seconds at 60 Hz before next round
    let banner = match series.last_round_winner {
        Some(w) => format!(
            "K.O.! — PLAYER {} WINS ROUND {}",
            w + 1,
            series.round_number
        ),
        None => format!("DRAW GAME — ROUND {}", series.round_number),
    };
    commands
        .spawn((
            DespawnOnExit(AppState::RoundResult),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(28.0), Val::Px(18.0)),
                    border: UiRect::all(Val::Px(3.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(8.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.07, 0.14, 0.88)),
                BorderColor::all(Color::srgb(1.0, 0.82, 0.25)),
            ))
            .with_children(|box_| {
                box_.spawn((
                    Text::new(banner),
                    TextFont {
                        font_size: FontSize::Px(26.0),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.88, 0.30)),
                ));
                box_.spawn((
                    Text::new(format!(
                        "SCORE  P1 {} - {} P2  |  Preparing Next Round...",
                        series.p1_wins, series.p2_wins
                    )),
                    TextFont {
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
            });
        });
}

#[allow(clippy::too_many_arguments)]
pub fn update_round_result(
    keys: Res<ButtonInput<KeyCode>>,
    mut series: ResMut<MatchSeriesState>,
    match_cfg: Option<Res<MatchConfig>>,
    mut runtime: Option<ResMut<MatchRuntimeState>>,
    char_reg: Option<Res<CharacterRegistryResource>>,
    stage_reg: Option<Res<StageRegistryResource>>,
    assist_reg: Option<Res<AssistRegistryResource>>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    series.result_hold_ticks = series.result_hold_ticks.saturating_sub(1);
    let skip = keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::KeyJ);
    if series.result_hold_ticks > 0 && !skip {
        return;
    }

    series.round_number = series.round_number.saturating_add(1);
    if let (Some(ref mut rt), Some(cfg), Some(cr), Some(sr), Some(ar)) = (
        runtime.as_mut(),
        match_cfg.as_ref(),
        char_reg.as_ref(),
        stage_reg.as_ref(),
        assist_reg.as_ref(),
    ) {
        if let Ok((p1_i, p2_i, st_i, a1_i, a2_i)) = cfg.validate_loaded(&cr.0, &sr.0, &ar.0) {
            let st_asset = sr.0.get(st_i);
            let stage_cfg = st_asset
                .map(|s| StageSimConfig::from_stage(&s.stage, &s.floors))
                .unwrap_or_else(StageSimConfig::default_sandbox);
            let mut next_sim = MatchSimState::new_match_configured(
                p1_i,
                p2_i,
                stage_cfg,
                a1_i,
                a2_i,
                &cr.0.variants,
                &ar.0.assists,
            );
            next_sim.round_timer_secs = cfg.round_rules.round_time_secs;
            let hp_scale = cfg.round_rules.hp_scale_pct.max(1) as i32;
            for f in &mut next_sim.fighters {
                f.hp_max = (f.hp_max * hp_scale) / 100;
                f.hp = f.hp_max;
            }
            next_sim.asset_fingerprint = rt.sim.asset_fingerprint;
            rt.sim = next_sim;
            rt.paused = false;
            series.prev_p1_hp = rt.sim.fighters[0].hp;
            series.prev_p2_hp = rt.sim.fighters[1].hp;
            series.p1_combo_display = 0;
            series.p2_combo_display = 0;
        }
    }
    next_state.set(AppState::InMatch);
}

const RESULT_MENU_ITEMS: [&str; 3] = ["REMATCH", "CHARACTER SELECT", "MAIN MENU"];
const LAN_RESULT_MENU_ITEMS: [&str; 4] = [
    "REMATCH (NEEDS BOTH)",
    "RETURN TO ROOM LOBBY",
    "LEAVE ROOM",
    "MAIN MENU",
];
const INTERNET_RESULT_MENU_ITEMS: [&str; 2] = ["INTERNET P2P MENU (NEW INVITE)", "MAIN MENU"];

#[derive(Component)]
pub struct ResultLanVoteText;

#[derive(SystemParam)]
pub struct LanMatchResultParam<'w> {
    pub active_meta: Option<Res<'w, LanActiveRoomMeta>>,
    pub lobby_res: Option<ResMut<'w, LobbyRuntimeResource>>,
    pub mp_ui: Option<ResMut<'w, MultiplayerUiState>>,
    pub loading: Option<ResMut<'w, MatchLoadingState>>,
    pub regs: RegistriesSnapshotParam<'w>,
}

#[allow(clippy::too_many_arguments)]
pub fn setup_match_result(
    mut commands: Commands,
    mut session: ResMut<MenuSelectionSession>,
    series: Res<MatchSeriesState>,
    cfg: Option<Res<MatchConfig>>,
    active_meta: Option<Res<LanActiveRoomMeta>>,
    mut reclaimed: Option<ResMut<ReclaimedInternetTransport>>,
    mut lobby_res: Option<ResMut<LobbyRuntimeResource>>,
    mut mp_ui: Option<ResMut<MultiplayerUiState>>,
) {
    session.result_menu_index = 0;
    let is_internet_room = active_meta.as_ref().is_some_and(|m| m.is_encrypted);
    let is_lan_room = active_meta.as_ref().is_some_and(|m| !m.is_encrypted);
    let mut encrypted_rematch_ready = false;
    if is_lan_room {
        if let (Some(meta), Some(lr), Some(mu)) =
            (active_meta.as_ref(), lobby_res.as_mut(), mp_ui.as_mut())
        {
            setup_lan_post_match_on_result(meta, lr, mu);
        }
    } else if is_internet_room {
        if let (Some(meta), Some(ref mut rec), Some(lr), Some(mu)) = (
            active_meta.as_ref(),
            reclaimed.as_mut(),
            lobby_res.as_mut(),
            mp_ui.as_mut(),
        ) {
            encrypted_rematch_ready = setup_internet_post_match_on_result(meta, rec, lr, mu);
        } else if let Some(ref mut lr) = lobby_res {
            lr.0 = None;
        }
    }
    commands.remove_resource::<ReclaimedInternetTransport>();
    let headline = match series.match_winner {
        Some(w) => {
            let cid = cfg
                .as_ref()
                .map(|c| {
                    if w == 0 {
                        c.p1_character_id.as_str()
                    } else {
                        c.p2_character_id.as_str()
                    }
                })
                .unwrap_or("fighter");
            format!("PLAYER {} VICTORY! ({})", w + 1, cid.to_uppercase())
        }
        None => "MATCH COMPLETE — DRAW".to_string(),
    };

    commands
        .spawn((
            DespawnOnExit(AppState::MatchResult),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.07, 0.80)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(460.0),
                    padding: UiRect::all(Val::Px(22.0)),
                    border: UiRect::all(Val::Px(3.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(10.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.06, 0.08, 0.16, 0.96)),
                BorderColor::all(Color::srgb(1.0, 0.82, 0.25)),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new(headline),
                    TextFont {
                        font_size: FontSize::Px(22.0),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.86, 0.28)),
                ));
                let wins_req = cfg.as_ref().map(|c| c.round_rules.wins_to_win).unwrap_or(2);
                panel.spawn((
                    Text::new(format!(
                        "FINAL ROUND SCORE: P1 {} - {} P2 (First to {wins_req})",
                        series.p1_wins, series.p2_wins,
                    )),
                    TextFont {
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));

                if is_internet_room && encrypted_rematch_ready {
                    panel.spawn((
                        ResultLanVoteText,
                        Text::new("Encrypted Internet Session Preserved (Noise_XX + AEAD)\nVotes — You: Pending | Opponent: Pending"),
                        TextFont {
                            font_size: FontSize::Px(12.5),
                            ..default()
                        },
                        TextColor(Color::srgb(0.55, 0.96, 0.72)),
                    ));
                } else if is_internet_room {
                    panel.spawn((
                        Text::new("Internet P2P Rematch unavailable: transport could not be reclaimed safely.\nExchange a fresh Invite/Reply pair to play again (never downgrades to LAN)."),
                        TextFont {
                            font_size: FontSize::Px(12.5),
                            ..default()
                        },
                        TextColor(Color::srgb(0.98, 0.80, 0.35)),
                    ));
                } else if is_lan_room {
                    panel.spawn((
                        ResultLanVoteText,
                        Text::new("LAN Votes — You: Pending | Opponent: Pending"),
                        TextFont {
                            font_size: FontSize::Px(13.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.75, 0.92, 1.0)),
                    ));
                }

                let items: &[&str] = if is_internet_room && !encrypted_rematch_ready {
                    &INTERNET_RESULT_MENU_ITEMS
                } else if is_lan_room || (is_internet_room && encrypted_rematch_ready) {
                    &LAN_RESULT_MENU_ITEMS
                } else {
                    &RESULT_MENU_ITEMS
                };
                for (idx, lbl) in items.iter().enumerate() {
                    panel
                        .spawn((
                            Button,
                            Hovered::default(),
                            ResultMenuItem(idx),
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::axes(Val::Px(12.0), Val::Px(9.0)),
                                border: UiRect::all(Val::Px(2.0)),
                                justify_content: JustifyContent::Center,
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.10, 0.14, 0.26, 0.92)),
                            BorderColor::all(Color::srgb(0.28, 0.44, 0.72)),
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(*lbl),
                                TextFont {
                                    font_size: FontSize::Px(15.0),
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));
                        });
                }
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_match_result(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut session: ResMut<MenuSelectionSession>,
    match_cfg: Option<Res<MatchConfig>>,
    mut runtime: Option<ResMut<MatchRuntimeState>>,
    mut series: ResMut<MatchSeriesState>,
    mut sim_buf: ResMut<BufferedMatchInput>,
    audio_cfg: Res<AudioConfigResource>,
    audio_handles: Option<Res<AudioHandlesResource>>,
    mut audio_dedup: Option<ResMut<AudioEventDeduplicator>>,
    cleanup_q: CleanupEntitiesParam,
    mut lan: LanMatchResultParam,
    mut next_state: ResMut<NextState<AppState>>,
    mut btn_q: Query<(
        Ref<Hovered>,
        Option<Ref<Pressed>>,
        &ResultMenuItem,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut vote_text_q: Query<&mut Text, With<ResultLanVoteText>>,
) {
    let is_internet_room = lan.active_meta.as_ref().is_some_and(|m| m.is_encrypted);
    let is_lan_room = lan.active_meta.as_ref().is_some_and(|m| !m.is_encrypted);
    let encrypted_rematch_active = is_internet_room
        && lan
            .lobby_res
            .as_ref()
            .and_then(|lr| lr.0.as_ref())
            .is_some_and(|l| l.is_encrypted_transport());
    let consensus_post_match = is_lan_room || encrypted_rematch_active;
    let total = if is_internet_room && !encrypted_rematch_active {
        INTERNET_RESULT_MENU_ITEMS.len()
    } else if consensus_post_match {
        LAN_RESULT_MENU_ITEMS.len()
    } else {
        RESULT_MENU_ITEMS.len()
    };

    if consensus_post_match {
        if let (Some(ref mut lobby_res), Some(ref mut mp_ui)) =
            (lan.lobby_res.as_mut(), lan.mp_ui.as_mut())
        {
            match poll_lan_post_match(lobby_res, &lan.regs, mp_ui) {
                LanPostMatchOutcome::StartRematch { agreed, tuning } => {
                    if let (Some(ref mut lobby), Some(cat), Some(ref mut loading)) = (
                        lobby_res.0.as_mut(),
                        lan.regs.catalog.as_ref(),
                        lan.loading.as_mut(),
                    ) {
                        let sock = lobby.socket.take();
                        let role = lobby.role;
                        let timeout = lobby.connection_timeout;
                        handoff_lobby_to_match_loading(
                            &mut commands,
                            &mut session,
                            loading,
                            lobby,
                            sock,
                            role,
                            *agreed,
                            tuning,
                            timeout,
                            &cat.char_summaries,
                        );
                    }
                    lobby_res.0 = None;
                    cleanup_for_menu_return(
                        &mut commands,
                        &cleanup_q.match_entities,
                        &cleanup_q.hud_entities,
                        &mut sim_buf,
                    );
                    let hp0 = runtime
                        .as_ref()
                        .map(|r| r.sim.fighters[0].hp_max)
                        .unwrap_or(1000);
                    let hp1 = runtime
                        .as_ref()
                        .map(|r| r.sim.fighters[1].hp_max)
                        .unwrap_or(1000);
                    series.reset_for_new_match(hp0, hp1);
                    next_state.set(AppState::MatchLoading);
                    return;
                }
                LanPostMatchOutcome::ReturnToRoomLobby => {
                    cleanup_for_menu_return(
                        &mut commands,
                        &cleanup_q.match_entities,
                        &cleanup_q.hud_entities,
                        &mut sim_buf,
                    );
                    commands.remove_resource::<LanActiveRoomMeta>();
                    next_state.set(AppState::RoomLobby);
                    return;
                }
                LanPostMatchOutcome::PeerLeft(_) | LanPostMatchOutcome::None => {}
            }

            if let Some(ref lobby) = lobby_res.0 {
                let extra = mp_ui
                    .post_match_status
                    .as_deref()
                    .map(|s| format!("\n{s}"))
                    .unwrap_or_default();
                let scope_lbl = if is_internet_room {
                    "Encrypted Internet P2P Votes (Noise_XX)"
                } else {
                    "LAN Votes"
                };
                for mut t in &mut vote_text_q {
                    **t = format!(
                        "{scope_lbl} — You: {} | Opponent: {}{}",
                        format_post_match_vote_label(lobby.local_post_vote),
                        format_post_match_vote_label(lobby.remote_post_vote),
                        extra
                    );
                }
            }
        }
    }

    if keys.just_pressed(KeyCode::KeyW) || keys.just_pressed(KeyCode::ArrowUp) {
        session.result_menu_index = (session.result_menu_index + total - 1) % total;
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
    } else if keys.just_pressed(KeyCode::KeyS) || keys.just_pressed(KeyCode::ArrowDown) {
        session.result_menu_index = (session.result_menu_index + 1) % total;
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
    }
    let mut act = if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::KeyJ) {
        Some(session.result_menu_index)
    } else {
        None
    };

    for (hovered, pressed, item, mut bg, mut border) in &mut btn_q {
        let is_hovered = hovered.get();
        if was_pressed(pressed) {
            session.result_menu_index = item.0;
            act = Some(item.0);
        } else if hover_newly_entered(hovered) && session.result_menu_index != item.0 {
            session.result_menu_index = item.0;
        }
        let sel = session.result_menu_index == item.0;
        apply_button_style(
            &mut bg,
            &mut border,
            MenuButtonRole::Standard,
            sel,
            is_hovered,
        );
    }

    let Some(idx) = act else {
        return;
    };
    play_ui_sfx(
        &mut commands,
        &audio_cfg,
        audio_handles.as_deref(),
        "menu_confirm",
    );

    if is_internet_room && !encrypted_rematch_active {
        if let Some(ref mut lobby_res) = lan.lobby_res {
            lobby_res.0 = None;
        }
        commands.remove_resource::<LanActiveRoomMeta>();
        cleanup_for_menu_return(
            &mut commands,
            &cleanup_q.match_entities,
            &cleanup_q.hud_entities,
            &mut sim_buf,
        );
        match idx {
            0 => next_state.set(AppState::InternetP2pMenu),
            1 => next_state.set(AppState::MainMenu),
            _ => {}
        }
        return;
    }

    if consensus_post_match {
        let Some(ref meta) = lan.active_meta else {
            return;
        };
        let Some(ref mut lobby_res) = lan.lobby_res else {
            return;
        };
        match idx {
            0 => {
                if let Some(ref mut lobby) = lobby_res.0 {
                    lobby.submit_post_match_vote(meta.active_session_id, PostMatchChoice::Rematch);
                    if let Some(ref mut mp_ui) = lan.mp_ui {
                        mp_ui.post_match_status =
                            Some("Voted REMATCH — waiting for opponent agreement...".to_string());
                    }
                }
            }
            1 => {
                if let Some(ref mut lobby) = lobby_res.0 {
                    lobby.submit_post_match_vote(
                        meta.active_session_id,
                        PostMatchChoice::ReturnToRoom,
                    );
                    if let Some(ref mut mp_ui) = lan.mp_ui {
                        mp_ui.post_match_status = Some(
                            "Voted RETURN TO ROOM — waiting for opponent agreement...".to_string(),
                        );
                    }
                }
            }
            2 => {
                if let Some(ref mut lobby) = lobby_res.0 {
                    lobby.send_leave_notice("Left room after match");
                }
                lobby_res.0 = None;
                commands.remove_resource::<LanActiveRoomMeta>();
                cleanup_for_menu_return(
                    &mut commands,
                    &cleanup_q.match_entities,
                    &cleanup_q.hud_entities,
                    &mut sim_buf,
                );
                if is_internet_room {
                    next_state.set(AppState::InternetP2pMenu);
                } else {
                    next_state.set(AppState::MultiplayerMenu);
                }
            }
            3 => {
                if let Some(ref mut lobby) = lobby_res.0 {
                    lobby.send_leave_notice("Returned to Main Menu after match");
                }
                lobby_res.0 = None;
                commands.remove_resource::<LanActiveRoomMeta>();
                cleanup_for_menu_return(
                    &mut commands,
                    &cleanup_q.match_entities,
                    &cleanup_q.hud_entities,
                    &mut sim_buf,
                );
                next_state.set(AppState::MainMenu);
            }
            _ => {}
        }
        return;
    }

    match idx {
        0 => {
            // Rematch same MatchConfig (Local Versus / Training)
            if let (Some(ref mut rt), Some(cfg), Some(cr), Some(sr), Some(ar)) = (
                runtime.as_mut(),
                match_cfg.as_ref(),
                lan.regs.chars.as_ref(),
                lan.regs.stages.as_ref(),
                lan.regs.assists.as_ref(),
            ) {
                if let Ok((p1_i, p2_i, st_i, a1_i, a2_i)) = cfg.validate_loaded(&cr.0, &sr.0, &ar.0)
                {
                    let st_asset = sr.0.get(st_i);
                    let stage_cfg = st_asset
                        .map(|s| StageSimConfig::from_stage(&s.stage, &s.floors))
                        .unwrap_or_else(StageSimConfig::default_sandbox);
                    let mut next_sim = MatchSimState::new_match_configured(
                        p1_i,
                        p2_i,
                        stage_cfg,
                        a1_i,
                        a2_i,
                        &cr.0.variants,
                        &ar.0.assists,
                    );
                    next_sim.round_timer_secs = cfg.round_rules.round_time_secs;
                    let hp_scale = cfg.round_rules.hp_scale_pct.max(1) as i32;
                    for f in &mut next_sim.fighters {
                        f.hp_max = (f.hp_max * hp_scale) / 100;
                        f.hp = f.hp_max;
                    }
                    next_sim.asset_fingerprint = rt.sim.asset_fingerprint;
                    rt.sim = next_sim;
                    rt.paused = false;
                    if let Some(ref mut dedup) = audio_dedup {
                        dedup.clear();
                    }
                    series.reset_for_new_match(rt.sim.fighters[0].hp, rt.sim.fighters[1].hp);
                }
            }
            next_state.set(AppState::InMatch);
        }
        1 => {
            cleanup_for_menu_return(
                &mut commands,
                &cleanup_q.match_entities,
                &cleanup_q.hud_entities,
                &mut sim_buf,
            );
            next_state.set(AppState::CharacterSelection);
        }
        2 => {
            cleanup_for_menu_return(
                &mut commands,
                &cleanup_q.match_entities,
                &cleanup_q.hud_entities,
                &mut sim_buf,
            );
            next_state.set(AppState::MainMenu);
        }
        _ => {}
    }
}

// ---------- 8. Settings Screen (Display + Audio + Network + Diagnostics + Controls + XDG Save) ----------

const TOTAL_SETTINGS_ROWS: usize = 35;
// Rows:
// Display (0..4): 0: Display Mode, 1: Resolution, 2: VSync, 3: Pixel Filtering (Restart)
// Audio (4..8): 4: Master Vol, 5: BGM Vol, 6: SFX Vol, 7: Mute
// Network & Diagnostics (8..13):
//   8: Show Network Overlay, 9: Default Input Delay, 10: Default Pred Window,
//   11: Advanced Network / STUN Settings, 12: Connection Diagnostics
// P1 Controls (13..23): 10 actions
// P2 Controls (23..33): 10 actions
// Actions (33..35): 33: Restore Default Controls, 34: Save & Apply Back

pub fn setup_settings_menu(
    mut commands: Commands,
    mut session: ResMut<MenuSelectionSession>,
    mut text_focus: Option<ResMut<UiTextFocus>>,
) {
    if let Some(ref mut tf) = text_focus {
        tf.active = false;
    }
    session.settings_selected_row = 0;
    session.awaiting_rebind = None;

    commands
        .spawn((
            screen_root_bundle(AppState::Settings),
            BackgroundColor(BG_SCREEN),
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(5.0),
                ..default()
            })
            .with_children(|col| {
                col.spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new("SETTINGS — DISPLAY, AUDIO, NETWORK & CONTROLS"),
                        TextFont {
                            font_size: FontSize::Px(18.0),
                            ..default()
                        },
                        TextColor(ACCENT_GOLD),
                    ));
                    hdr.spawn((
                        Text::new(
                            "W/S: Row | A/D or Click: Adjust | Enter: Activate | Esc: Save & Back",
                        ),
                        TextFont {
                            font_size: FontSize::Px(11.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.75, 0.82, 0.92)),
                    ));
                });

                col.spawn((
                    SettingsBannerText,
                    Text::new(format!(
                        "Config Path: {}",
                        SettingsConfig::default_config_path().display()
                    )),
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.55, 0.90, 0.72)),
                ));

                // Split into Display+Audio+Network (Left), P1 Controls (Mid), P2 Controls + Save (Right)
                col.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    column_gap: Val::Px(10.0),
                    ..default()
                })
                .with_children(|body| {
                    body.spawn(Node {
                        width: Val::Percent(40.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(3.0),
                        ..default()
                    })
                    .with_children(|left| {
                        left.spawn((
                            Text::new("DISPLAY / AUDIO / NETWORK / DIAGNOSTICS"),
                            TextFont {
                                font_size: FontSize::Px(11.0),
                                ..default()
                            },
                            TextColor(ACCENT_GOLD),
                        ));
                        for r in 0..13 {
                            spawn_setting_row(left, r);
                        }
                    });

                    body.spawn(Node {
                        width: Val::Percent(29.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(3.0),
                        ..default()
                    })
                    .with_children(|mid| {
                        mid.spawn((
                            Text::new("PLAYER 1 CONTROLS"),
                            TextFont {
                                font_size: FontSize::Px(11.5),
                                ..default()
                            },
                            TextColor(ACCENT_CYAN),
                        ));
                        for r in 13..23 {
                            spawn_setting_row(mid, r);
                        }
                    });

                    body.spawn(Node {
                        width: Val::Percent(29.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(3.0),
                        ..default()
                    })
                    .with_children(|right| {
                        right.spawn((
                            Text::new("PLAYER 2 CONTROLS & ACTIONS"),
                            TextFont {
                                font_size: FontSize::Px(11.5),
                                ..default()
                            },
                            TextColor(ACCENT_CRIMSON),
                        ));
                        for r in (23..33).chain(33..35) {
                            spawn_setting_row(right, r);
                        }
                    });
                });
            });
        });
}

fn spawn_setting_row(parent: &mut ChildSpawnerCommands, row_idx: usize) {
    parent
        .spawn((
            Button,
            Hovered::default(),
            SettingsRowButton(row_idx),
            Node {
                width: Val::Percent(100.0),
                padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                border: UiRect::all(Val::Px(1.5)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.09, 0.13, 0.24, 0.92)),
            BorderColor::all(Color::srgb(0.26, 0.40, 0.68)),
        ))
        .with_children(|btn| {
            btn.spawn((
                SettingsRowText(row_idx),
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_settings_menu(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut session: ResMut<MenuSelectionSession>,
    mut settings: ResMut<SettingsConfig>,
    mut audio_cfg: ResMut<AudioConfigResource>,
    audio_handles: Option<Res<AudioHandlesResource>>,
    mut mp_ui: Option<ResMut<MultiplayerUiState>>,
    mut text_focus: Option<ResMut<UiTextFocus>>,
    mut window: Single<&mut Window>,
    mut next_state: ResMut<NextState<AppState>>,
    mut btn_q: Query<(
        Ref<Hovered>,
        Option<Ref<Pressed>>,
        &SettingsRowButton,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut txt_q: Query<(&SettingsRowText, &mut Text), Without<SettingsBannerText>>,
    mut banner_q: Query<&mut Text, (With<SettingsBannerText>, Without<SettingsRowText>)>,
) {
    if let Some(ref mut tf) = text_focus {
        tf.active = session.awaiting_rebind.is_some();
    }
    // Capture key when awaiting rebind
    if let Some((player_slot, action_idx)) = session.awaiting_rebind {
        if keys.just_pressed(KeyCode::Escape) {
            session.awaiting_rebind = None;
            session.settings_status = Some("Key rebind cancelled.".into());
            return;
        }
        if let Some(&pressed) = keys.get_just_pressed().next() {
            let action = ControlAction::ALL[action_idx];
            match settings.try_rebind(player_slot, action, pressed) {
                Ok(()) => {
                    session.awaiting_rebind = None;
                    session.settings_status = Some(format!(
                        "Bound P{} {:?} -> {}",
                        player_slot + 1,
                        action,
                        format_keycode(pressed)
                    ));
                    play_ui_sfx(
                        &mut commands,
                        &audio_cfg,
                        audio_handles.as_deref(),
                        "menu_confirm",
                    );
                }
                Err(err) => {
                    session.awaiting_rebind = None;
                    session.settings_status = Some(err);
                    play_ui_sfx(
                        &mut commands,
                        &audio_cfg,
                        audio_handles.as_deref(),
                        "menu_select",
                    );
                }
            }
        }
        return;
    }

    if keys.just_pressed(KeyCode::Escape) {
        let ret = session.settings_return_state;
        apply_settings_to_runtime(&settings, &mut audio_cfg, &mut window);
        let _ = settings.save_to_path(&SettingsConfig::default_config_path());
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_confirm",
        );
        next_state.set(ret);
        return;
    }

    if keys.just_pressed(KeyCode::KeyW) || keys.just_pressed(KeyCode::ArrowUp) {
        session.settings_selected_row =
            step_wrap(session.settings_selected_row, TOTAL_SETTINGS_ROWS, -1);
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
    } else if keys.just_pressed(KeyCode::KeyS) || keys.just_pressed(KeyCode::ArrowDown) {
        session.settings_selected_row =
            step_wrap(session.settings_selected_row, TOTAL_SETTINGS_ROWS, 1);
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_select",
        );
    }

    let left_adj = keys.just_pressed(KeyCode::KeyA) || keys.just_pressed(KeyCode::ArrowLeft);
    let right_adj = keys.just_pressed(KeyCode::KeyD) || keys.just_pressed(KeyCode::ArrowRight);
    let mut confirm_row = if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::KeyJ) {
        Some(session.settings_selected_row)
    } else {
        None
    };

    for (hovered, pressed, btn, mut bg, mut border) in &mut btn_q {
        let is_hovered = hovered.get();
        if was_pressed(pressed) {
            session.settings_selected_row = btn.0;
            confirm_row = Some(btn.0);
        } else if hover_newly_entered(hovered) && session.settings_selected_row != btn.0 {
            session.settings_selected_row = btn.0;
        }
        let sel = session.settings_selected_row == btn.0;
        apply_button_style(
            &mut bg,
            &mut border,
            if btn.0 == 34 {
                MenuButtonRole::Primary
            } else {
                MenuButtonRole::Standard
            },
            sel,
            is_hovered,
        );
    }

    let delta_dir: i32 = if right_adj {
        1
    } else if left_adj {
        -1
    } else {
        0
    };
    let active_row = confirm_row.unwrap_or(session.settings_selected_row);
    if confirm_row.is_some() || delta_dir != 0 {
        let dir = if delta_dir != 0 { delta_dir } else { 1 };
        match active_row {
            0 => {
                settings.display_mode = settings.display_mode.toggle();
            }
            1 => {
                let pos = RESOLUTION_PRESETS
                    .iter()
                    .position(|r| *r == settings.resolution)
                    .unwrap_or(0);
                let next = (pos as isize + dir as isize)
                    .rem_euclid(RESOLUTION_PRESETS.len() as isize)
                    as usize;
                settings.resolution = RESOLUTION_PRESETS[next];
            }
            2 => settings.vsync = !settings.vsync,
            3 => settings.pixel_art_filtering = !settings.pixel_art_filtering,
            4 => {
                settings.master_volume =
                    (settings.master_volume + 0.05 * dir as f32).clamp(0.0, 1.0);
            }
            5 => {
                settings.bgm_volume = (settings.bgm_volume + 0.05 * dir as f32).clamp(0.0, 1.0);
            }
            6 => {
                settings.sfx_volume = (settings.sfx_volume + 0.05 * dir as f32).clamp(0.0, 1.0);
            }
            7 => settings.muted = !settings.muted,
            8 => {
                settings.network.show_network_overlay = !settings.network.show_network_overlay;
            }
            9 => {
                let presets = [0usize, 2, 4];
                let pos = presets
                    .iter()
                    .position(|&x| x == settings.network.input_delay)
                    .unwrap_or(1);
                let next = ((pos as i32 + dir).rem_euclid(presets.len() as i32)) as usize;
                settings.network.input_delay = presets[next];
            }
            10 => {
                let presets = [4usize, 6, 8];
                let pos = presets
                    .iter()
                    .position(|&x| x == settings.network.max_prediction_window)
                    .unwrap_or(2);
                let next = ((pos as i32 + dir).rem_euclid(presets.len() as i32)) as usize;
                settings.network.max_prediction_window = presets[next];
            }
            11 if confirm_row.is_some() => {
                if let Some(ref mut mp) = mp_ui {
                    mp.return_from_net_settings = AppState::Settings;
                }
                let _ = settings.save_to_path(&SettingsConfig::default_config_path());
                next_state.set(AppState::NetworkSettings);
                return;
            }
            12 if confirm_row.is_some() => {
                if let Some(ref mut mp) = mp_ui {
                    mp.return_from_diagnostics = AppState::Settings;
                }
                next_state.set(AppState::ConnectionDiagnostics);
                return;
            }
            13..=22 if confirm_row.is_some() => {
                let act = active_row - 13;
                session.awaiting_rebind = Some((0, act));
                session.settings_status = Some(format!(
                    "Press new key for P1 {:?} (Esc cancels)...",
                    ControlAction::ALL[act]
                ));
            }
            23..=32 if confirm_row.is_some() => {
                let act = active_row - 23;
                session.awaiting_rebind = Some((1, act));
                session.settings_status = Some(format!(
                    "Press new key for P2 {:?} (Esc cancels)...",
                    ControlAction::ALL[act]
                ));
            }
            33 if confirm_row.is_some() => {
                settings.restore_default_controls();
                session.settings_status = Some("Restored default P1 & P2 controls.".into());
            }
            34 if confirm_row.is_some() => {
                apply_settings_to_runtime(&settings, &mut audio_cfg, &mut window);
                match settings.save_to_path(&SettingsConfig::default_config_path()) {
                    Ok(()) => {
                        session.settings_status = Some("Settings saved cleanly.".into());
                        let ret = session.settings_return_state;
                        next_state.set(ret);
                        return;
                    }
                    Err(e) => {
                        session.settings_status = Some(format!("Save warning: {e}"));
                    }
                }
            }
            _ => {}
        }
        apply_settings_to_runtime(&settings, &mut audio_cfg, &mut window);
        play_ui_sfx(
            &mut commands,
            &audio_cfg,
            audio_handles.as_deref(),
            "menu_confirm",
        );
    }

    for (m, mut t) in &mut txt_q {
        let label = match m.0 {
            0 => format!("Display Mode: {}", settings.display_mode.label()),
            1 => format!(
                "Resolution: {}x{}",
                settings.resolution[0], settings.resolution[1]
            ),
            2 => format!("VSync: {}", if settings.vsync { "ON" } else { "OFF" }),
            3 => format!(
                "Pixel-Art Filter (Restart): {}",
                if settings.pixel_art_filtering {
                    "Nearest (Crisp)"
                } else {
                    "Smooth"
                }
            ),
            4 => format!("Master Volume: {:.0}%", settings.master_volume * 100.0),
            5 => format!("BGM Volume: {:.0}%", settings.bgm_volume * 100.0),
            6 => format!("SFX Volume: {:.0}%", settings.sfx_volume * 100.0),
            7 => format!(
                "Mute All Audio: {}",
                if settings.muted { "YES" } else { "NO" }
            ),
            8 => format!(
                "Network Overlay In Match: {}",
                if settings.network.show_network_overlay {
                    "ON"
                } else {
                    "OFF"
                }
            ),
            9 => format!("Default Input Delay: {}f", settings.network.input_delay),
            10 => format!(
                "Default Prediction Window: {}f",
                settings.network.max_prediction_window
            ),
            11 => "OPEN NETWORK & STUN SETTINGS ->".into(),
            12 => "OPEN CONNECTION DIAGNOSTICS ->".into(),
            13..=22 => {
                let a = ControlAction::ALL[m.0 - 13];
                format!("{:?}: {}", a, format_keycode(settings.p1_bindings.get(a)))
            }
            23..=32 => {
                let a = ControlAction::ALL[m.0 - 23];
                format!("{:?}: {}", a, format_keycode(settings.p2_bindings.get(a)))
            }
            33 => "RESTORE DEFAULT CONTROLS".into(),
            34 => "SAVE TO DISK & RETURN".into(),
            _ => String::new(),
        };
        **t = label;
    }

    for mut t in &mut banner_q {
        **t = session.settings_status.clone().unwrap_or_else(|| {
            format!(
                "Config: {}",
                SettingsConfig::default_config_path().display()
            )
        });
    }
}

pub fn apply_settings_to_runtime(
    settings: &SettingsConfig,
    audio_cfg: &mut AudioConfigResource,
    window: &mut Window,
) {
    audio_cfg.master_volume = settings.master_volume;
    audio_cfg.bgm_volume = settings.bgm_volume;
    audio_cfg.sfx_volume = settings.sfx_volume;
    audio_cfg.muted = settings.muted;

    window.mode = match settings.display_mode {
        WindowDisplayMode::Windowed => WindowMode::Windowed,
        WindowDisplayMode::BorderlessFullscreen => {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        }
        WindowDisplayMode::Fullscreen => {
            WindowMode::Fullscreen(MonitorSelection::Current, VideoModeSelection::Current)
        }
    };
    window.present_mode = if settings.vsync {
        PresentMode::AutoVsync
    } else {
        PresentMode::AutoNoVsync
    };
    if settings.display_mode == WindowDisplayMode::Windowed {
        window.resolution = WindowResolution::new(settings.resolution[0], settings.resolution[1]);
    }
}
