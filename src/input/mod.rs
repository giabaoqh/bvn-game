//! Two-player input sampling matching BVN 3.5 ConfigVO defaults,
//! isolated from fixed-timestep simulation stepping and developer controls.

use crate::app_state::AppState;
use crate::config::{PlayerBindings, SettingsConfig};
use crate::simulation::FighterInput;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum P2ControlMode {
    #[default]
    Human,
    DummyStand,
    DummyGuard,
}

impl P2ControlMode {
    pub fn cycle(self) -> Self {
        match self {
            Self::Human => Self::DummyStand,
            Self::DummyStand => Self::DummyGuard,
            Self::DummyGuard => Self::Human,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Human => "Human",
            Self::DummyStand => "Dummy(Stand)",
            Self::DummyGuard => "Dummy(Guard)",
        }
    }
}

#[derive(Resource, Default, Debug)]
pub struct BufferedMatchInput {
    pub p2_mode: P2ControlMode,
    pub p1: FighterInput,
    pub p2: FighterInput,
}

impl BufferedMatchInput {
    pub fn drain_for_tick(&mut self) -> [FighterInput; 2] {
        let p1 = self.p1;
        let p2 = match self.p2_mode {
            P2ControlMode::Human => self.p2,
            P2ControlMode::DummyStand => FighterInput::default(),
            P2ControlMode::DummyGuard => FighterInput {
                down: true,
                ..Default::default()
            },
        };
        for f in [&mut self.p1, &mut self.p2] {
            f.jump_just_pressed = false;
            f.dash_just_pressed = false;
            f.attack_just_pressed = false;
            f.skill_just_pressed = false;
            f.bisha_just_pressed = false;
            f.assist_just_pressed = false;
        }
        [p1, p2]
    }

    pub fn clear(&mut self) {
        self.p1 = FighterInput::default();
        self.p2 = FighterInput::default();
    }
}

#[derive(Resource, Default, Debug)]
pub struct AppControlInput {
    pub toggle_debug: bool,
    pub toggle_collision: bool,
    pub toggle_pause: bool,
    pub step_one_frame: bool,
    pub prev_dev_clip: bool,
    pub next_dev_clip: bool,
    pub exit_dev_clip_mode: bool,
    pub debug_switch_p1_variant: bool,
    pub debug_switch_p2_variant: bool,
    pub debug_switch_stage: bool,
    pub debug_switch_p1_assist: bool,
    pub cycle_p2_mode: bool,
    pub reset_match: bool,
    pub debug_grant_p1_qi: bool,
    pub toggle_mute: bool,
    pub volume_down: bool,
    pub volume_up: bool,
    pub toggle_fullscreen: bool,
    pub exit_requested: bool,
}

fn is_bound(key: KeyCode, p1: &PlayerBindings, p2: &PlayerBindings) -> bool {
    p1.all_keys().contains(&key) || p2.all_keys().contains(&key)
}

#[allow(clippy::too_many_arguments)]
pub fn sample_keyboard_input(
    keys: Res<ButtonInput<KeyCode>>,
    app_state: Option<Res<State<AppState>>>,
    settings: Option<Res<SettingsConfig>>,
    text_focus: Option<Res<crate::ui::navigation::UiTextFocus>>,
    mut sim_buf: ResMut<BufferedMatchInput>,
    mut app_ctrl: ResMut<AppControlInput>,
) {
    let default_p1 = PlayerBindings::default_p1();
    let default_p2 = PlayerBindings::default_p2();
    let (p1b, p2b) = match settings.as_deref() {
        Some(cfg) => (&cfg.p1_bindings, &cfg.p2_bindings),
        None => (&default_p1, &default_p2),
    };

    let typing_active = text_focus.as_ref().is_some_and(|tf| tf.active);
    let in_match = app_state
        .as_ref()
        .is_none_or(|s| *s.get() == AppState::InMatch);
    if !in_match {
        sim_buf.clear();
    } else {
        // Player 1 (`SettingsConfig.p1_bindings`, defaults match `ConfigVO.as`)
        sim_buf.p1.left = keys.pressed(p1b.left);
        sim_buf.p1.right = keys.pressed(p1b.right);
        sim_buf.p1.up = keys.pressed(p1b.up);
        sim_buf.p1.down = keys.pressed(p1b.down);
        let p1_jmp_alt = !is_bound(KeyCode::Space, p1b, p2b) && keys.pressed(KeyCode::Space);
        sim_buf.p1.wankai_pressed =
            keys.pressed(p1b.attack) && (keys.pressed(p1b.jump) || p1_jmp_alt);
        if keys.just_pressed(p1b.jump)
            || (!is_bound(KeyCode::Space, p1b, p2b) && keys.just_pressed(KeyCode::Space))
        {
            sim_buf.p1.jump_just_pressed = true;
        }
        if keys.just_pressed(p1b.dash)
            || (!is_bound(KeyCode::ShiftLeft, p1b, p2b) && keys.just_pressed(KeyCode::ShiftLeft))
        {
            sim_buf.p1.dash_just_pressed = true;
        }
        if keys.just_pressed(p1b.attack) {
            sim_buf.p1.attack_just_pressed = true;
        }
        if keys.just_pressed(p1b.skill) {
            sim_buf.p1.skill_just_pressed = true;
        }
        if keys.just_pressed(p1b.bisha) {
            sim_buf.p1.bisha_just_pressed = true;
        }
        if keys.just_pressed(p1b.assist) {
            sim_buf.p1.assist_just_pressed = true;
        }
        sim_buf.p1.assist_held = keys.pressed(p1b.assist);

        // Player 2 (`SettingsConfig.p2_bindings`, defaults Arrows+Num1..6 + non-conflicting laptop fallbacks)
        sim_buf.p2.left = keys.pressed(p2b.left);
        sim_buf.p2.right = keys.pressed(p2b.right);
        sim_buf.p2.up = keys.pressed(p2b.up);
        sim_buf.p2.down = keys.pressed(p2b.down);
        let p2_atk_down = keys.pressed(p2b.attack)
            || (!is_bound(KeyCode::Slash, p1b, p2b) && keys.pressed(KeyCode::Slash));
        let p2_jmp_down = keys.pressed(p2b.jump)
            || (!is_bound(KeyCode::ShiftRight, p1b, p2b) && keys.pressed(KeyCode::ShiftRight));
        sim_buf.p2.wankai_pressed = p2_atk_down && p2_jmp_down;
        if keys.just_pressed(p2b.jump)
            || (!is_bound(KeyCode::ShiftRight, p1b, p2b) && keys.just_pressed(KeyCode::ShiftRight))
        {
            sim_buf.p2.jump_just_pressed = true;
        }
        if keys.just_pressed(p2b.dash)
            || (!is_bound(KeyCode::Semicolon, p1b, p2b) && keys.just_pressed(KeyCode::Semicolon))
        {
            sim_buf.p2.dash_just_pressed = true;
        }
        if keys.just_pressed(p2b.attack)
            || (!is_bound(KeyCode::Slash, p1b, p2b) && keys.just_pressed(KeyCode::Slash))
        {
            sim_buf.p2.attack_just_pressed = true;
        }
        if keys.just_pressed(p2b.skill)
            || (!is_bound(KeyCode::Comma, p1b, p2b) && keys.just_pressed(KeyCode::Comma))
        {
            sim_buf.p2.skill_just_pressed = true;
        }
        if keys.just_pressed(p2b.bisha)
            || (!is_bound(KeyCode::Period, p1b, p2b) && keys.just_pressed(KeyCode::Period))
        {
            sim_buf.p2.bisha_just_pressed = true;
        }
        if keys.just_pressed(p2b.assist)
            || (!is_bound(KeyCode::Backslash, p1b, p2b) && keys.just_pressed(KeyCode::Backslash))
        {
            sim_buf.p2.assist_just_pressed = true;
        }
        sim_buf.p2.assist_held = keys.pressed(p2b.assist)
            || (!is_bound(KeyCode::Backslash, p1b, p2b) && keys.pressed(KeyCode::Backslash));
    }

    // Developer, Audio & App controls (isolated via Function keys & unbound check — never fire while typing in UI fields!)
    if !typing_active {
        if !is_bound(KeyCode::KeyM, p1b, p2b) && keys.just_pressed(KeyCode::KeyM) {
            app_ctrl.toggle_mute = true;
        }
        if !is_bound(KeyCode::Minus, p1b, p2b) && keys.just_pressed(KeyCode::Minus) {
            app_ctrl.volume_down = true;
        }
        if !is_bound(KeyCode::Equal, p1b, p2b) && keys.just_pressed(KeyCode::Equal) {
            app_ctrl.volume_up = true;
        }
    }
    if in_match {
        if !is_bound(KeyCode::BracketLeft, p1b, p2b) && keys.just_pressed(KeyCode::BracketLeft) {
            app_ctrl.prev_dev_clip = true;
        }
        if !is_bound(KeyCode::BracketRight, p1b, p2b) && keys.just_pressed(KeyCode::BracketRight) {
            app_ctrl.next_dev_clip = true;
        }
    }
    if keys.just_pressed(KeyCode::F1) {
        app_ctrl.toggle_debug = true;
    }
    if keys.just_pressed(KeyCode::F2) {
        app_ctrl.debug_switch_p1_variant = true;
    }
    if keys.just_pressed(KeyCode::F3) {
        app_ctrl.toggle_collision = true;
    }
    if keys.just_pressed(KeyCode::F4) {
        app_ctrl.cycle_p2_mode = true;
    }
    if keys.just_pressed(KeyCode::F5) {
        app_ctrl.reset_match = true;
    }
    if keys.just_pressed(KeyCode::F6) {
        app_ctrl.debug_grant_p1_qi = true;
    }
    if keys.just_pressed(KeyCode::F7) {
        app_ctrl.debug_switch_p2_variant = true;
    }
    if keys.just_pressed(KeyCode::F8) {
        app_ctrl.debug_switch_stage = true;
    }
    if keys.just_pressed(KeyCode::F9) {
        app_ctrl.debug_switch_p1_assist = true;
    }
    if keys.just_pressed(KeyCode::F10) {
        app_ctrl.step_one_frame = true;
    }
    if keys.just_pressed(KeyCode::F11) {
        app_ctrl.toggle_fullscreen = true;
    }
    if keys.just_pressed(KeyCode::Escape) {
        app_ctrl.toggle_pause = true;
    }
}
