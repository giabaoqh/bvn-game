//! Unified navigation helpers, button styling, hover-vs-keyboard deconfliction, and text focus guards.

use crate::ui::theme::{
    BTN_DANGER_BG, BTN_DANGER_BORDER, BTN_DISABLED_BG, BTN_DISABLED_BORDER, BTN_HOVER_BG,
    BTN_NORMAL_BG, BTN_NORMAL_BORDER, BTN_PRIMARY_BG, BTN_PRIMARY_BORDER, BTN_PRIMARY_SELECTED_BG,
    BTN_SELECTED_BG, BTN_SELECTED_BORDER,
};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::Pressed;

/// Global resource marking whether an active text-input box is capturing typing keys.
/// Prevents global hotkeys (`M`, `-`, `=`, `[`, `]`) from firing while typing Room Names or STUN servers.
#[derive(Resource, Default, Clone, Debug)]
pub struct UiTextFocus {
    pub active: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuButtonRole {
    #[default]
    Standard,
    Primary,
    Secondary,
    Danger,
    Disabled,
}

/// True only on the frame the pointer newly enters a hovered button, so a stationary cursor
/// never steals selection back from W/S or Up/Down keyboard navigation.
pub fn hover_newly_entered(hovered: Ref<Hovered>) -> bool {
    hovered.is_changed() && hovered.get()
}

pub fn was_pressed(pressed: Option<Ref<Pressed>>) -> bool {
    pressed.as_ref().is_some_and(Ref::is_added)
}

pub fn step_wrap(current: usize, len: usize, delta: isize) -> usize {
    if len == 0 {
        return 0;
    }
    ((current as isize + delta).rem_euclid(len as isize)) as usize
}

/// Apply consistent BVN button background & border colors based on role and interaction state.
pub fn apply_button_style(
    bg: &mut BackgroundColor,
    border: &mut BorderColor,
    role: MenuButtonRole,
    selected: bool,
    hovered: bool,
) {
    match role {
        MenuButtonRole::Disabled => {
            *bg = BackgroundColor(BTN_DISABLED_BG);
            *border = BorderColor::all(if selected {
                Color::srgb(0.45, 0.46, 0.54)
            } else {
                BTN_DISABLED_BORDER
            });
        }
        MenuButtonRole::Primary => {
            *bg = BackgroundColor(if selected || hovered {
                BTN_PRIMARY_SELECTED_BG
            } else {
                BTN_PRIMARY_BG
            });
            *border = BorderColor::all(if selected {
                BTN_SELECTED_BORDER
            } else {
                BTN_PRIMARY_BORDER
            });
        }
        MenuButtonRole::Danger => {
            *bg = BackgroundColor(if selected || hovered {
                Color::srgba(0.74, 0.20, 0.22, 0.98)
            } else {
                BTN_DANGER_BG
            });
            *border = BorderColor::all(if selected {
                BTN_SELECTED_BORDER
            } else {
                BTN_DANGER_BORDER
            });
        }
        MenuButtonRole::Secondary | MenuButtonRole::Standard => {
            *bg = BackgroundColor(if selected {
                BTN_SELECTED_BG
            } else if hovered {
                BTN_HOVER_BG
            } else {
                BTN_NORMAL_BG
            });
            *border = BorderColor::all(if selected {
                BTN_SELECTED_BORDER
            } else {
                BTN_NORMAL_BORDER
            });
        }
    }
}
