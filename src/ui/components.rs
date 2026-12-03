//! Reusable BVN UI building blocks built atop `crate::ui::theme`.

use crate::ui::theme::{
    ACCENT_BORDER_BLUE, ACCENT_GOLD, ACCENT_GREEN, ACCENT_WARN, BG_PANEL, BG_PANEL_DARK,
    BTN_BORDER_PX, BTN_DISABLED_BG, BTN_DISABLED_BORDER, BTN_NORMAL_BG, BTN_NORMAL_BORDER,
    BTN_PRIMARY_BG, BTN_PRIMARY_BORDER, FONT_BODY, FONT_HEADING, FONT_SMALL, FONT_TINY,
    PANEL_BORDER_PX, TEXT_DISABLED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::Button;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionButtonKind {
    Standard,
    Primary,
    Secondary,
    Danger,
    Disabled,
}

/// Non-intrusive backdrop image covering the full viewport (falls back cleanly to `BackgroundColor`).
pub fn spawn_backdrop_image(root: &mut ChildSpawnerCommands, bg_tex: Option<Handle<Image>>) {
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
}

/// Centered responsive container capped at `max_width_px` so 800x600 never clips horizontally.
pub fn spawn_panel_card<'a>(
    parent: &'a mut ChildSpawnerCommands,
    max_width_px: f32,
    border_color: Color,
    padding_px: f32,
    row_gap_px: f32,
) -> EntityCommands<'a> {
    parent.spawn((
        Node {
            width: Val::Percent(96.0),
            max_width: Val::Px(max_width_px),
            padding: UiRect::all(Val::Px(padding_px)),
            border: UiRect::all(Val::Px(PANEL_BORDER_PX)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(row_gap_px),
            ..default()
        },
        BackgroundColor(BG_PANEL),
        BorderColor::all(border_color),
    ))
}

pub fn spawn_section_header(parent: &mut ChildSpawnerCommands, title: &str) {
    parent.spawn((
        Text::new(title),
        TextFont {
            font_size: FontSize::Px(FONT_TINY),
            ..default()
        },
        TextColor(ACCENT_GOLD),
    ));
}

pub fn spawn_action_button(
    parent: &mut ChildSpawnerCommands,
    marker: impl Component,
    label: &str,
    subtitle: Option<&str>,
    kind: ActionButtonKind,
    full_width: bool,
) {
    let (bg, border, txt_col) = match kind {
        ActionButtonKind::Primary => (BTN_PRIMARY_BG, BTN_PRIMARY_BORDER, TEXT_PRIMARY),
        ActionButtonKind::Danger => (
            Color::srgba(0.54, 0.14, 0.16, 0.95),
            Color::srgb(1.0, 0.42, 0.42),
            TEXT_PRIMARY,
        ),
        ActionButtonKind::Disabled => (BTN_DISABLED_BG, BTN_DISABLED_BORDER, TEXT_DISABLED),
        ActionButtonKind::Standard | ActionButtonKind::Secondary => {
            (BTN_NORMAL_BG, BTN_NORMAL_BORDER, TEXT_PRIMARY)
        }
    };
    parent
        .spawn((
            Button,
            Hovered::default(),
            marker,
            Node {
                width: if full_width {
                    Val::Percent(100.0)
                } else {
                    Val::Auto
                },
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                border: UiRect::all(Val::Px(BTN_BORDER_PX)),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(1.0),
                ..default()
            },
            BackgroundColor(bg),
            BorderColor::all(border),
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(FONT_BODY),
                    ..default()
                },
                TextColor(txt_col),
            ));
            if let Some(sub) = subtitle {
                b.spawn((
                    Text::new(sub),
                    TextFont {
                        font_size: FontSize::Px(FONT_TINY),
                        ..default()
                    },
                    TextColor(if kind == ActionButtonKind::Disabled {
                        TEXT_DISABLED
                    } else {
                        TEXT_SECONDARY
                    }),
                ));
            }
        });
}

/// Render an honest step-based progress indicator bar (highlighted current step, no fake percentage).
pub fn spawn_step_progress_bar(
    parent: &mut ChildSpawnerCommands,
    steps: &[&str],
    active_idx: usize,
) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|row| {
            for (idx, step) in steps.iter().enumerate() {
                let done = idx < active_idx;
                let current = idx == active_idx;
                let (bg, border, txt_col) = if current {
                    (
                        Color::srgba(0.72, 0.38, 0.08, 0.94),
                        ACCENT_GOLD,
                        TEXT_PRIMARY,
                    )
                } else if done {
                    (
                        Color::srgba(0.12, 0.42, 0.20, 0.90),
                        ACCENT_GREEN,
                        TEXT_PRIMARY,
                    )
                } else {
                    (BG_PANEL_DARK, ACCENT_BORDER_BLUE, TEXT_SECONDARY)
                };
                row.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                        border: UiRect::all(Val::Px(1.5)),
                        ..default()
                    },
                    BackgroundColor(bg),
                    BorderColor::all(border),
                ))
                .with_children(|pill| {
                    pill.spawn((
                        Text::new(format!("{}. {step}", idx + 1)),
                        TextFont {
                            font_size: FontSize::Px(FONT_TINY),
                            ..default()
                        },
                        TextColor(txt_col),
                    ));
                });
            }
        });
}

pub fn spawn_status_banner(
    parent: &mut ChildSpawnerCommands,
    marker: impl Component,
    initial_text: &str,
    is_warn: bool,
) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.5)),
                ..default()
            },
            BackgroundColor(BG_PANEL_DARK),
            BorderColor::all(if is_warn {
                ACCENT_WARN
            } else {
                ACCENT_BORDER_BLUE
            }),
        ))
        .with_children(|b| {
            b.spawn((
                marker,
                Text::new(initial_text),
                TextFont {
                    font_size: FontSize::Px(FONT_SMALL),
                    ..default()
                },
                TextColor(if is_warn { ACCENT_WARN } else { TEXT_PRIMARY }),
            ));
        });
}

pub fn spawn_tooltip_footer(parent: &mut ChildSpawnerCommands, legend: &str) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                ..default()
            },
            BackgroundColor(BG_PANEL_DARK),
        ))
        .with_children(|ftr| {
            ftr.spawn((
                Text::new(legend),
                TextFont {
                    font_size: FontSize::Px(FONT_SMALL),
                    ..default()
                },
                TextColor(TEXT_SECONDARY),
            ));
        });
}

pub fn spawn_title_banner(parent: &mut ChildSpawnerCommands, title: &str, subtitle: Option<&str>) {
    parent.spawn((
        Text::new(title),
        TextFont {
            font_size: FontSize::Px(FONT_HEADING + 4.0),
            ..default()
        },
        TextColor(ACCENT_GOLD),
    ));
    if let Some(sub) = subtitle {
        parent.spawn((
            Text::new(sub),
            TextFont {
                font_size: FontSize::Px(FONT_SMALL),
                ..default()
            },
            TextColor(TEXT_SECONDARY),
        ));
    }
}
