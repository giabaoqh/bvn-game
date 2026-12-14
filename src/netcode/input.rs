//! Fixed-size deterministic network input bitmask and rollback-safe edge derivation.

use crate::simulation::FighterInput;
use bytemuck::{Pod, Zeroable};
use ggrs::InputStatus;
use serde::{Deserialize, Serialize};

pub const BTN_LEFT: u16 = 1 << 0;
pub const BTN_RIGHT: u16 = 1 << 1;
pub const BTN_UP: u16 = 1 << 2;
pub const BTN_DOWN: u16 = 1 << 3;
pub const BTN_JUMP: u16 = 1 << 4;
pub const BTN_DASH: u16 = 1 << 5;
pub const BTN_ATTACK: u16 = 1 << 6;
pub const BTN_SKILL: u16 = 1 << 7;
pub const BTN_BISHA: u16 = 1 << 8;
pub const BTN_WANKAI: u16 = 1 << 9;
pub const BTN_ASSIST: u16 = 1 << 10;

/// Compact 2-byte network input representing held button states only.
///
/// Edge-triggered flags (`*_just_pressed`) are intentionally NOT transmitted over
/// the network; instead they are derived deterministically inside the rollback
/// simulation from `prev_buttons` vs `cur_buttons`.
#[repr(C)]
#[derive(
    Copy, Clone, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize, Pod, Zeroable,
)]
pub struct NetInput {
    pub buttons: u16,
}

impl NetInput {
    pub const fn from_bits(buttons: u16) -> Self {
        Self { buttons }
    }

    pub const fn is_held(self, mask: u16) -> bool {
        (self.buttons & mask) != 0
    }

    /// Encode a local `FighterInput` into a held-only `NetInput` bitmask.
    pub fn from_fighter_input(input: &FighterInput) -> Self {
        let mut bits = 0u16;
        if input.left {
            bits |= BTN_LEFT;
        }
        if input.right {
            bits |= BTN_RIGHT;
        }
        if input.up {
            bits |= BTN_UP;
        }
        if input.down {
            bits |= BTN_DOWN;
        }
        if input.jump_just_pressed {
            bits |= BTN_JUMP;
        }
        if input.dash_just_pressed {
            bits |= BTN_DASH;
        }
        if input.attack_just_pressed {
            bits |= BTN_ATTACK;
        }
        if input.skill_just_pressed {
            bits |= BTN_SKILL;
        }
        if input.bisha_just_pressed {
            bits |= BTN_BISHA;
        }
        if input.wankai_pressed {
            bits |= BTN_WANKAI;
        }
        if input.assist_just_pressed || input.assist_held {
            bits |= BTN_ASSIST;
        }
        Self { buttons: bits }
    }

    /// Derive a simulation `FighterInput` from current and previous held bitmasks.
    ///
    /// If `ggrs` predicts a repeated held button across multiple frames, `just_pressed`
    /// only fires on the rising edge (`!prev & cur`), preventing duplicate single-press
    /// actions during prediction or rollback.
    pub const fn to_fighter_input(self, prev: Self) -> FighterInput {
        let rising = (!prev.buttons) & self.buttons;
        FighterInput {
            left: (self.buttons & BTN_LEFT) != 0,
            right: (self.buttons & BTN_RIGHT) != 0,
            up: (self.buttons & BTN_UP) != 0,
            down: (self.buttons & BTN_DOWN) != 0,
            jump_just_pressed: (rising & BTN_JUMP) != 0,
            dash_just_pressed: (rising & BTN_DASH) != 0,
            attack_just_pressed: (rising & BTN_ATTACK) != 0,
            skill_just_pressed: (rising & BTN_SKILL) != 0,
            bisha_just_pressed: (rising & BTN_BISHA) != 0,
            wankai_pressed: (self.buttons & BTN_WANKAI) != 0,
            assist_just_pressed: (rising & BTN_ASSIST) != 0,
            assist_held: (self.buttons & BTN_ASSIST) != 0,
        }
    }

    /// Sanitize input according to GGRS `InputStatus`.
    pub fn from_ggrs_input(input: Self, status: InputStatus) -> Self {
        match status {
            InputStatus::Confirmed | InputStatus::Predicted => input,
            InputStatus::Disconnected => Self::default(),
        }
    }
}
