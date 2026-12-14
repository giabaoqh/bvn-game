//! Deterministic 30 FPS animation player driven by 60 Hz simulation ticks,
//! categorized AnimationEvent dispatching, and SWF <-> Bevy coordinate conversion.

use crate::assets::{
    AnimationClipData, AtlasFrameEntry, ConditionExpr, RawAnimationEvent, RectI32,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Two 60 Hz simulation ticks equal one 30 FPS animation frame (`GameConfig.FPS_GAME / 30`).
pub const TICKS_PER_ANIM_FRAME: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventCategory {
    Simulation,
    AnimationControl,
    Visual,
    Audio,
    Unsupported,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimationPlayerState {
    pub clip_index: usize,
    pub frame_cursor: usize,
    pub tick_in_frame: u32,
    pub elapsed_ticks: u64,
    pub completed_count: u64,
    /// Mirrors `FighterMC._renderMainAnimate`: false holds static pose frames (e.g. Idle, Jump, Fall).
    pub playing: bool,
    pub finished: bool,
    #[serde(default)]
    pub pending_enter_frame0: bool,
    #[serde(default)]
    pub pending_stopped_entry: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttackerCommandAction {
    GotoAndPlay {
        label: String,
    },
    GotoAndStop {
        label: String,
    },
    Stop,
    RemoveSelf,
    StopFollowTarget,
    SetCrossMap(bool),
    MoveToTarget {
        dx_fp: Option<i32>,
        dy_fp: Option<i32>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypedAnimationEvent {
    // Simulation events (movement / gravity / dash)
    Dash {
        speed_mult_fp: i32,
    },
    DashStop {
        damping_rate_fp: i32,
    },
    Move {
        vx_fp: i32,
        vy_fp: i32,
    },
    MovePercent {
        px_fp: i32,
        py_fp: i32,
    },
    Damping {
        dx_fp: i32,
        dy_fp: i32,
    },
    DampingPercent {
        px_fp: i32,
        py_fp: i32,
    },
    StopMove,
    SetApplyG(bool),
    AddQi(i32),
    DoWanKai {
        target_frame: i32,
    },
    SetCancelWindow {
        kind: String,
        target: Option<String>,
    },
    // Phase 4C/4D projectile, attacker, hyper-armor, targeting & cutscene freeze events
    FireProjectile {
        projectile_id: String,
        params_json: String,
    },
    SpawnAttacker {
        source_frame: u32,
        attacker_id: String,
        params_json: String,
    },
    EndWanKai,
    SetSteelBody {
        enabled: bool,
        is_super: bool,
    },
    SetHitTarget {
        checker: String,
        target_clip: String,
    },
    SetTouchFloor {
        target_clip: String,
        break_act: bool,
    },
    SetCross(bool),
    SetDirectToTarget,
    MoveToTarget {
        dx_fp: Option<i32>,
        dy_fp: Option<i32>,
        fix_side: bool,
    },
    MoveOnce {
        dx_fp: i32,
        dy_fp: i32,
    },
    MoveTarget {
        follow_mc: Option<String>,
        x_fp: Option<i32>,
        y_fp: Option<i32>,
        has_speed: bool,
        speed_x_fp: i32,
        speed_y_fp: i32,
    },
    ClearMoveTarget,
    SetActionSlot {
        slot: String,
        value: Option<String>,
    },
    JustHit {
        hit_id: String,
        check_defense: bool,
    },
    JustHitToPlay {
        hit_id: String,
        target_clip: String,
        else_idle: bool,
        check_defense: bool,
    },
    GetTargetState,
    TargetInRange {
        x_min_fp: Option<i32>,
        x_max_fp: Option<i32>,
        y_min_fp: Option<i32>,
        y_max_fp: Option<i32>,
    },
    SetBishaAir {
        target: String,
        qi: i32,
    },
    SetHitVoField {
        hit_id: String,
        field: String,
        value: i32,
    },
    SetHurtAction {
        target_clip: String,
    },
    AddHpPercent {
        /// Fractional percentage in parts-per-million (`0.005` -> `5_000` ppm).
        percent_ppm: i32,
    },
    LoseHp {
        amount: i32,
    },
    LoseEnergy {
        amount_fp: i32,
    },
    AddEnergy {
        amount_fp: i32,
    },
    SetTargetApplyG(bool),
    SetTargetVelocity {
        vx_fp: i32,
        vy_fp: i32,
    },
    SetTargetDamping {
        dx_fp: i32,
        dy_fp: i32,
    },
    HurtFly {
        vx_fp: i32,
        vy_fp: i32,
    },
    SetAllAct,
    SpeedUp {
        delta_fp: i32,
        duration_ticks: u16,
    },
    AddTargetQi {
        delta: i32,
    },
    TransferTargetQiToSelf,
    DefineHitVo {
        hit_id: String,
        power: Option<i32>,
        hit_type: Option<i32>,
        hit_x_fp: Option<i32>,
        hit_y_fp: Option<i32>,
        hurt_time: Option<i32>,
        hurt_type: Option<i32>,
        is_break_def: Option<bool>,
    },
    SetTimelineVar {
        name: String,
        value: i32,
    },
    AddTimelineVar {
        name: String,
        delta: i32,
    },
    MoveOnceScaledVar {
        var_name: String,
        num: i32,
        den: i32,
        dy_fp: i32,
    },
    BindAttackerAlias {
        alias: String,
        attacker_name: String,
    },
    AttackerControl {
        attacker_name: String,
        alias: Option<String>,
        action: AttackerCommandAction,
    },
    Conditional {
        condition: ConditionExpr,
        event: Box<TypedAnimationEvent>,
    },
    SlowDown {
        duration_ms: u32,
    },
    BishaFreeze {
        is_super: bool,
        face_id: String,
    },
    EndBisha,
    SwitchInternalStance {
        target_root_frame: u16,
    },
    SetBeHitFlag(bool),
    SetDefense,
    SetMove,

    // Animation control events
    Loop {
        target: String,
    },
    Idle,
    EndAct,
    Stop,
    GotoAndPlay {
        target: String,
    },
    GotoAndStop {
        target: String,
    },

    // Visual & Audio events
    VisualEffect {
        name: String,
        args: Vec<String>,
    },
    AudioCue {
        name: String,
    },

    // Deferred to Phase 4C+
    Unsupported {
        controller: String,
        method: String,
        args: Vec<String>,
    },
}

fn parse_fp256(arg: Option<&String>, default_fp: i32) -> i32 {
    arg.and_then(|s| s.parse::<f64>().ok())
        .map(|v| (v * 256.0).round() as i32)
        .unwrap_or(default_fp)
}

fn parse_range_arg_fp(arg: Option<&String>) -> (Option<i32>, Option<i32>) {
    let Some(raw) = arg.map(|s| s.trim()) else {
        return (None, None);
    };
    if raw.is_empty() || raw == "null" {
        return (None, None);
    }
    let stripped = raw.trim_start_matches('[').trim_end_matches(']');
    let mut parts = stripped.split(',').filter_map(|p| {
        p.trim()
            .parse::<f64>()
            .ok()
            .map(|v| (v * 256.0).round() as i32)
    });
    match (parts.next(), parts.next()) {
        (Some(lo), Some(hi)) => (Some(lo), Some(hi)),
        _ => (None, None),
    }
}

impl TypedAnimationEvent {
    pub fn from_raw(raw: &RawAnimationEvent) -> Self {
        let base = Self::from_raw_unconditional(raw);
        if let Some(cond) = raw.condition.as_ref() {
            Self::Conditional {
                condition: cond.clone(),
                event: Box::new(base),
            }
        } else {
            base
        }
    }

    fn from_raw_unconditional(raw: &RawAnimationEvent) -> Self {
        match (raw.controller.as_str(), raw.method.as_str()) {
            ("mc_ctrler", "dash") => Self::Dash {
                speed_mult_fp: parse_fp256(raw.args.first(), 3 * 256),
            },
            ("mc_ctrler", "dashStop") => Self::DashStop {
                damping_rate_fp: parse_fp256(raw.args.first(), 128), // default 0.5
            },
            ("mc_ctrler", "move") => Self::Move {
                vx_fp: parse_fp256(raw.args.first(), 0),
                vy_fp: parse_fp256(raw.args.get(1), 0),
            },
            ("mc_ctrler", "movePercent") => Self::MovePercent {
                px_fp: parse_fp256(raw.args.first(), 0),
                py_fp: parse_fp256(raw.args.get(1), 0),
            },
            ("mc_ctrler", "damping") => Self::Damping {
                dx_fp: parse_fp256(raw.args.first(), 0),
                dy_fp: parse_fp256(raw.args.get(1), 0),
            },
            ("mc_ctrler", "dampingPercent") => Self::DampingPercent {
                px_fp: parse_fp256(raw.args.first(), 0),
                py_fp: parse_fp256(raw.args.get(1), 0),
            },
            ("mc_ctrler", "stopMove") => Self::StopMove,
            ("mc_ctrler", "isApplyG") => {
                Self::SetApplyG(raw.args.first().map(|s| s != "false").unwrap_or(true))
            }
            ("mc_ctrler", "addQi") => Self::AddQi(
                raw.args
                    .first()
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(0),
            ),
            ("fighter_ctrler", "doWanKai") => Self::DoWanKai {
                target_frame: raw
                    .args
                    .first()
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(0),
            },
            ("mc_ctrler", "fire") => Self::FireProjectile {
                projectile_id: raw.args.first().cloned().unwrap_or_default(),
                params_json: raw.args.get(1).cloned().unwrap_or_else(|| "{}".to_string()),
            },
            ("mc_ctrler", "addAttacker") => Self::SpawnAttacker {
                source_frame: raw.frame,
                attacker_id: raw.args.first().cloned().unwrap_or_default(),
                params_json: raw.args.get(1).cloned().unwrap_or_else(|| "{}".to_string()),
            },
            ("mc_ctrler", "endWanKai") => Self::EndWanKai,
            ("mc_ctrler", "setSteelBody") => Self::SetSteelBody {
                enabled: raw.args.first().map(|s| s != "false").unwrap_or(true),
                is_super: raw.args.get(1).map(|s| s == "true").unwrap_or(false),
            },
            ("mc_ctrler", "setHitTarget") => Self::SetHitTarget {
                checker: raw.args.first().cloned().unwrap_or_default(),
                target_clip: raw.args.get(1).cloned().unwrap_or_default(),
            },
            ("mc_ctrler", "setTouchFloor") => Self::SetTouchFloor {
                target_clip: raw
                    .args
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "落地".to_string()),
                break_act: raw.args.get(1).map(|s| s != "false").unwrap_or(true),
            },
            ("fighter_ctrler", "setCross") => {
                Self::SetCross(raw.args.first().map(|s| s != "false").unwrap_or(true))
            }
            ("fighter_ctrler", "setDirectToTarget") => Self::SetDirectToTarget,
            ("fighter_ctrler", "moveToTarget") => {
                let parse_opt = |idx: usize| -> Option<i32> {
                    let s = raw.args.get(idx)?.as_str();
                    if s == "null" || s == "NaN" {
                        None
                    } else {
                        s.parse::<f64>().ok().map(|v| (v * 256.0).round() as i32)
                    }
                };
                Self::MoveToTarget {
                    dx_fp: parse_opt(0),
                    dy_fp: parse_opt(1),
                    fix_side: raw.args.get(2).map(|s| s != "false").unwrap_or(true),
                }
            }
            ("fighter_ctrler", "moveOnce") => Self::MoveOnce {
                dx_fp: parse_fp256(raw.args.first(), 0),
                dy_fp: parse_fp256(raw.args.get(1), 0),
            },
            ("mc_ctrler", "moveTarget") => {
                let raw0 = raw.args.first().map(|s| s.trim()).unwrap_or("");
                if raw0.is_empty() || raw0 == "null" {
                    Self::ClearMoveTarget
                } else if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw0) {
                    if let Some(obj) = val.as_object() {
                        let follow_mc = obj
                            .get("followmc")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .map(str::to_string);
                        let x_fp = if follow_mc.is_none() {
                            Some(
                                obj.get("x")
                                    .and_then(|v| v.as_f64())
                                    .map(|v| (v * 256.0).round() as i32)
                                    .unwrap_or(0),
                            )
                        } else {
                            None
                        };
                        let y_fp = if follow_mc.is_none() {
                            Some(
                                obj.get("y")
                                    .and_then(|v| v.as_f64())
                                    .map(|v| (v * 256.0).round() as i32)
                                    .unwrap_or(0),
                            )
                        } else {
                            None
                        };
                        let (has_speed, speed_x_fp, speed_y_fp) = match obj.get("speed") {
                            Some(sp) if sp.is_f64() || sp.is_i64() || sp.is_u64() => {
                                let v = sp.as_f64().unwrap_or(0.0);
                                let fp = (v * 256.0).round() as i32;
                                (v != 0.0, fp, fp)
                            }
                            Some(sp) if sp.is_object() => {
                                let sx = sp
                                    .get("x")
                                    .and_then(|v| v.as_f64())
                                    .map(|v| (v * 256.0).round() as i32)
                                    .unwrap_or(0);
                                let sy = sp
                                    .get("y")
                                    .and_then(|v| v.as_f64())
                                    .map(|v| (v * 256.0).round() as i32)
                                    .unwrap_or(0);
                                (true, sx, sy)
                            }
                            _ => (false, 0, 0),
                        };
                        Self::MoveTarget {
                            follow_mc,
                            x_fp,
                            y_fp,
                            has_speed,
                            speed_x_fp,
                            speed_y_fp,
                        }
                    } else {
                        Self::Unsupported {
                            controller: raw.controller.clone(),
                            method: raw.method.clone(),
                            args: raw.args.clone(),
                        }
                    }
                } else {
                    Self::Unsupported {
                        controller: raw.controller.clone(),
                        method: raw.method.clone(),
                        args: raw.args.clone(),
                    }
                }
            }
            ("mc_ctrler", "setActionSlot") => Self::SetActionSlot {
                slot: raw.args.first().cloned().unwrap_or_default(),
                value: raw
                    .args
                    .get(1)
                    .filter(|s| s.as_str() != "null" && !s.is_empty())
                    .cloned(),
            },
            ("fighter_ctrler", "justHit") => Self::JustHit {
                hit_id: raw.args.first().cloned().unwrap_or_default(),
                check_defense: raw.args.get(1).map(|s| s == "true").unwrap_or(false),
            },
            ("mc_ctrler", "justHitToPlay") => Self::JustHitToPlay {
                hit_id: raw.args.first().cloned().unwrap_or_default(),
                target_clip: raw.args.get(1).cloned().unwrap_or_default(),
                else_idle: raw.args.get(2).map(|s| s == "true").unwrap_or(false),
                check_defense: raw.args.get(3).map(|s| s == "true").unwrap_or(false),
            },
            ("fighter_ctrler", "getTargetState") => Self::GetTargetState,
            ("fighter_ctrler", "targetInRange") => {
                let (x_min_fp, x_max_fp) = parse_range_arg_fp(raw.args.first());
                let (y_min_fp, y_max_fp) = parse_range_arg_fp(raw.args.get(1));
                Self::TargetInRange {
                    x_min_fp,
                    x_max_fp,
                    y_min_fp,
                    y_max_fp,
                }
            }
            ("mc_ctrler", "setBishaAIR") => Self::SetBishaAir {
                target: raw
                    .args
                    .first()
                    .cloned()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "空中必杀".to_string()),
                qi: raw
                    .args
                    .get(1)
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(100),
            },
            ("fighter_ctrler", "setHitVoField") => Self::SetHitVoField {
                hit_id: raw.args.first().cloned().unwrap_or_default(),
                field: raw.args.get(1).cloned().unwrap_or_default(),
                value: raw
                    .args
                    .get(2)
                    .and_then(|s| match s.as_str() {
                        "true" => Some(1),
                        "false" => Some(0),
                        _ => s.parse::<i32>().ok(),
                    })
                    .unwrap_or(0),
            },
            ("mc_ctrler", "setHurtAction") => Self::SetHurtAction {
                target_clip: raw.args.first().cloned().unwrap_or_default(),
            },
            ("fighter_ctrler", "addHpPercent") => Self::AddHpPercent {
                percent_ppm: raw
                    .args
                    .first()
                    .and_then(|s| s.parse::<f64>().ok())
                    .map(|v| (v * 1_000_000.0).round() as i32)
                    .unwrap_or(0),
            },
            ("fighter_ctrler", "loseHp") => Self::LoseHp {
                amount: raw
                    .args
                    .first()
                    .and_then(|s| s.parse::<f64>().ok())
                    .map(|v| v.round() as i32)
                    .unwrap_or(0),
            },
            ("fighter_ctrler", "loseEnergy") => Self::LoseEnergy {
                amount_fp: parse_fp256(raw.args.first(), 0),
            },
            ("fighter_ctrler", "addEnergy") => Self::AddEnergy {
                amount_fp: parse_fp256(raw.args.first(), 0),
            },
            ("fighter_ctrler", "setTargetApplyG") => {
                Self::SetTargetApplyG(raw.args.first().map(|s| s != "false").unwrap_or(true))
            }
            ("fighter_ctrler", "setTargetVelocity") => Self::SetTargetVelocity {
                vx_fp: parse_fp256(raw.args.first(), 0),
                vy_fp: parse_fp256(raw.args.get(1), 0),
            },
            ("fighter_ctrler", "setTargetDamping") => Self::SetTargetDamping {
                dx_fp: parse_fp256(raw.args.first(), 0),
                dy_fp: parse_fp256(raw.args.get(1), 0),
            },
            ("mc_ctrler", "hurtFly") => Self::HurtFly {
                vx_fp: parse_fp256(raw.args.first(), 0),
                vy_fp: parse_fp256(raw.args.get(1), 0),
            },
            ("mc_ctrler", "setAllAct") => Self::SetAllAct,
            ("buff_ctrler", "speedUp") => {
                let delta_fp = parse_fp256(raw.args.first(), 0);
                let hold_secs = raw
                    .args
                    .get(1)
                    .and_then(|s| s.parse::<f64>().ok())
                    .unwrap_or(5.0);
                let duration_ticks = (hold_secs.max(0.0) * 60.0).round().clamp(1.0, 65535.0) as u16;
                Self::SpeedUp {
                    delta_fp,
                    duration_ticks,
                }
            }
            ("fighter_ctrler", "addTargetQi") => Self::AddTargetQi {
                delta: raw
                    .args
                    .first()
                    .and_then(|s| s.parse::<f64>().ok())
                    .map(|v| v.round() as i32)
                    .unwrap_or(0),
            },
            ("fighter_ctrler", "transferTargetQiToSelf") => Self::TransferTargetQiToSelf,
            ("fighter_ctrler", "defineAction") => {
                let hit_id = raw.args.first().cloned().unwrap_or_default();
                let mut power = None;
                let mut hit_type = None;
                let mut hit_x_fp = None;
                let mut hit_y_fp = None;
                let mut hurt_time = None;
                let mut hurt_type = None;
                let mut is_break_def = None;
                if let Some(raw_obj) = raw.args.get(1) {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw_obj) {
                        if let Some(obj) = val.as_object() {
                            power = obj
                                .get("power")
                                .and_then(|v| v.as_f64())
                                .map(|n| n.round() as i32);
                            hit_type = obj
                                .get("hitType")
                                .and_then(|v| v.as_f64())
                                .map(|n| n.round() as i32);
                            hit_x_fp = obj
                                .get("hitx")
                                .and_then(|v| v.as_f64())
                                .map(|n| (n * 256.0).round() as i32);
                            hit_y_fp = obj
                                .get("hity")
                                .and_then(|v| v.as_f64())
                                .map(|n| (n * 256.0).round() as i32);
                            hurt_time = obj
                                .get("hurtTime")
                                .and_then(|v| v.as_f64())
                                .map(|n| n.round() as i32);
                            hurt_type = obj
                                .get("hurtType")
                                .and_then(|v| v.as_f64())
                                .map(|n| n.round() as i32);
                            is_break_def = obj.get("isBreakDef").and_then(|v| v.as_bool());
                        }
                    }
                }
                Self::DefineHitVo {
                    hit_id,
                    power,
                    hit_type,
                    hit_x_fp,
                    hit_y_fp,
                    hurt_time,
                    hurt_type,
                    is_break_def,
                }
            }
            ("timeline", "setTimelineVar") => Self::SetTimelineVar {
                name: raw.args.first().cloned().unwrap_or_default(),
                value: raw
                    .args
                    .get(1)
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(0),
            },
            ("timeline", "addTimelineVar") => Self::AddTimelineVar {
                name: raw.args.first().cloned().unwrap_or_default(),
                delta: raw
                    .args
                    .get(1)
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(0),
            },
            ("fighter_ctrler", "moveOnceScaledVar") => Self::MoveOnceScaledVar {
                var_name: raw.args.first().cloned().unwrap_or_default(),
                num: raw
                    .args
                    .get(1)
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(1),
                den: raw
                    .args
                    .get(2)
                    .and_then(|s| s.parse::<i32>().ok())
                    .filter(|&d| d != 0)
                    .unwrap_or(1),
                dy_fp: parse_fp256(raw.args.get(3), 0),
            },
            ("mc_ctrler", "bindAttackerAlias") => Self::BindAttackerAlias {
                alias: raw.args.first().cloned().unwrap_or_default(),
                attacker_name: raw.args.get(1).cloned().unwrap_or_default(),
            },
            ("mc_ctrler", "attackerControl") => {
                let attacker_name = raw.args.first().cloned().unwrap_or_default();
                let alias = raw.args.get(1).filter(|s| !s.is_empty()).cloned();
                let cmd = raw.args.get(2).map(|s| s.as_str()).unwrap_or("");
                let action = match cmd {
                    "gotoAndPlay" => Some(AttackerCommandAction::GotoAndPlay {
                        label: raw.args.get(3).cloned().unwrap_or_default(),
                    }),
                    "gotoAndStop" => Some(AttackerCommandAction::GotoAndStop {
                        label: raw.args.get(3).cloned().unwrap_or_default(),
                    }),
                    "stop" => Some(AttackerCommandAction::Stop),
                    "removeSelf" => Some(AttackerCommandAction::RemoveSelf),
                    "stopFollowTarget" => Some(AttackerCommandAction::StopFollowTarget),
                    "setCrossMap" => Some(AttackerCommandAction::SetCrossMap(
                        raw.args.get(3).map(|s| s != "false").unwrap_or(true),
                    )),
                    "moveToTarget" => {
                        let parse_opt = |idx: usize| -> Option<i32> {
                            let s = raw.args.get(idx)?.as_str();
                            if s == "null" || s == "NaN" {
                                None
                            } else {
                                s.parse::<f64>().ok().map(|v| (v * 256.0).round() as i32)
                            }
                        };
                        Some(AttackerCommandAction::MoveToTarget {
                            dx_fp: parse_opt(3),
                            dy_fp: parse_opt(4),
                        })
                    }
                    _ => None,
                };
                if let Some(action) = action {
                    Self::AttackerControl {
                        attacker_name,
                        alias,
                        action,
                    }
                } else {
                    Self::Unsupported {
                        controller: raw.controller.clone(),
                        method: raw.method.clone(),
                        args: raw.args.clone(),
                    }
                }
            }
            ("effect_ctrler", "slowDown") => {
                let duration_ms = raw
                    .args
                    .first()
                    .and_then(|s| s.parse::<f64>().ok())
                    .map(|v| (v.max(0.0) * 1000.0).round() as u32)
                    .unwrap_or(1000);
                Self::SlowDown { duration_ms }
            }
            ("effect_ctrler", "bisha") => Self::BishaFreeze {
                is_super: raw.args.first().map(|s| s == "true").unwrap_or(false),
                face_id: raw.args.get(1).cloned().unwrap_or_default(),
            },
            ("effect_ctrler", "endBisha") => Self::EndBisha,
            ("main_mc", "gotoAndStop") => {
                if let Some(frame) = raw.args.first().and_then(|s| s.parse::<u16>().ok()) {
                    if frame >= 1 {
                        Self::SwitchInternalStance {
                            target_root_frame: frame,
                        }
                    } else {
                        Self::Unsupported {
                            controller: raw.controller.clone(),
                            method: raw.method.clone(),
                            args: raw.args.clone(),
                        }
                    }
                } else {
                    Self::Unsupported {
                        controller: raw.controller.clone(),
                        method: raw.method.clone(),
                        args: raw.args.clone(),
                    }
                }
            }
            ("mc_ctrler", "setBeHit") => Self::SetBeHitFlag(
                raw.args
                    .first()
                    .map(|s| s != "false" && s != "0")
                    .unwrap_or(true),
            ),
            ("mc_ctrler", "setDefense") => Self::SetDefense,
            ("mc_ctrler", "setMove") => Self::SetMove,
            ("mc_ctrler", m)
                if matches!(
                    m,
                    "setAttack"
                        | "setSkill1"
                        | "setSkill2"
                        | "setZhao1"
                        | "setZhao2"
                        | "setZhao3"
                        | "setCatch1"
                        | "setCatch2"
                        | "setDash"
                        | "setJump"
                        | "setAirMove"
                        | "setBisha"
                        | "setBishaUP"
                        | "setBishaSUPER"
                        | "setAttackAIR"
                        | "setSkillAIR"
                ) =>
            {
                Self::SetCancelWindow {
                    kind: m.to_string(),
                    target: raw.args.first().cloned(),
                }
            }
            ("mc_ctrler", "loop") => Self::Loop {
                target: raw.args.first().cloned().unwrap_or_default(),
            },
            ("mc_ctrler", "idle") => Self::Idle,
            ("mc_ctrler", "endAct") => Self::EndAct,
            ("mc_ctrler", "stop") | ("timeline", "stop") => Self::Stop,
            ("mc_ctrler", "gotoAndPlay") | ("timeline", "gotoAndPlay") => Self::GotoAndPlay {
                target: raw.args.first().cloned().unwrap_or_default(),
            },
            ("mc_ctrler", "gotoAndStop") | ("timeline", "gotoAndStop") => Self::GotoAndStop {
                target: raw.args.first().cloned().unwrap_or_default(),
            },
            ("effect_ctrler", "endWanKai") | ("effect_ctrler", "startShake") => {
                Self::VisualEffect {
                    name: raw.method.clone(),
                    args: raw.args.clone(),
                }
            }
            ("effect_ctrler", m) => Self::VisualEffect {
                name: m.to_string(),
                args: raw.args.clone(),
            },
            ("voice_ctrler", m) => Self::AudioCue {
                name: m.to_string(),
            },
            _ => Self::Unsupported {
                controller: raw.controller.clone(),
                method: raw.method.clone(),
                args: raw.args.clone(),
            },
        }
    }

    pub fn category(&self) -> EventCategory {
        match self {
            Self::Dash { .. }
            | Self::DashStop { .. }
            | Self::Move { .. }
            | Self::MovePercent { .. }
            | Self::Damping { .. }
            | Self::DampingPercent { .. }
            | Self::StopMove
            | Self::SetApplyG(_)
            | Self::AddQi(_)
            | Self::DoWanKai { .. }
            | Self::SetCancelWindow { .. }
            | Self::FireProjectile { .. }
            | Self::SpawnAttacker { .. }
            | Self::EndWanKai
            | Self::SetSteelBody { .. }
            | Self::SetHitTarget { .. }
            | Self::SetTouchFloor { .. }
            | Self::SetCross(_)
            | Self::SetDirectToTarget
            | Self::MoveToTarget { .. }
            | Self::MoveOnce { .. }
            | Self::MoveTarget { .. }
            | Self::ClearMoveTarget
            | Self::SetActionSlot { .. }
            | Self::JustHit { .. }
            | Self::JustHitToPlay { .. }
            | Self::GetTargetState
            | Self::TargetInRange { .. }
            | Self::SetBishaAir { .. }
            | Self::SetHitVoField { .. }
            | Self::SetHurtAction { .. }
            | Self::AddHpPercent { .. }
            | Self::LoseHp { .. }
            | Self::LoseEnergy { .. }
            | Self::AddEnergy { .. }
            | Self::SetTargetApplyG(_)
            | Self::SetTargetVelocity { .. }
            | Self::SetTargetDamping { .. }
            | Self::HurtFly { .. }
            | Self::SetAllAct
            | Self::SpeedUp { .. }
            | Self::AddTargetQi { .. }
            | Self::TransferTargetQiToSelf
            | Self::DefineHitVo { .. }
            | Self::SetTimelineVar { .. }
            | Self::AddTimelineVar { .. }
            | Self::MoveOnceScaledVar { .. }
            | Self::BindAttackerAlias { .. }
            | Self::AttackerControl { .. }
            | Self::SlowDown { .. }
            | Self::BishaFreeze { .. }
            | Self::EndBisha
            | Self::SwitchInternalStance { .. }
            | Self::SetBeHitFlag(_)
            | Self::SetDefense
            | Self::SetMove => EventCategory::Simulation,
            Self::Conditional { condition, event } => {
                if condition.contains_unsupported() || event.is_unsupported() {
                    EventCategory::Unsupported
                } else {
                    event.category()
                }
            }
            Self::Loop { .. }
            | Self::Idle
            | Self::EndAct
            | Self::Stop
            | Self::GotoAndPlay { .. }
            | Self::GotoAndStop { .. } => EventCategory::AnimationControl,
            Self::VisualEffect { .. } => EventCategory::Visual,
            Self::AudioCue { .. } => EventCategory::Audio,
            Self::Unsupported { .. } => EventCategory::Unsupported,
        }
    }

    pub fn is_unsupported(&self) -> bool {
        matches!(self.category(), EventCategory::Unsupported)
    }

    pub fn summary_ascii(&self) -> String {
        match self {
            Self::Dash { speed_mult_fp } => {
                format!("sim:dash({:.2})", *speed_mult_fp as f32 / 256.0)
            }
            Self::DashStop { damping_rate_fp } => {
                format!("sim:dashStop({:.2})", *damping_rate_fp as f32 / 256.0)
            }
            Self::Move { vx_fp, vy_fp } => {
                format!(
                    "sim:move({:.1},{:.1})",
                    *vx_fp as f32 / 256.0,
                    *vy_fp as f32 / 256.0
                )
            }
            Self::MovePercent { .. } => "sim:movePercent".to_string(),
            Self::Damping { .. } => "sim:damping".to_string(),
            Self::DampingPercent { .. } => "sim:dampingPercent".to_string(),
            Self::StopMove => "sim:stopMove".to_string(),
            Self::SetApplyG(v) => format!("sim:isApplyG({v})"),
            Self::AddQi(q) => format!("sim:addQi({q})"),
            Self::DoWanKai { target_frame } => format!("sim:doWanKai({target_frame})"),
            Self::SetCancelWindow { kind, .. } => format!("sim:{kind}"),
            Self::FireProjectile { projectile_id, .. } => format!("sim:fire({projectile_id})"),
            Self::SpawnAttacker { attacker_id, .. } => format!("sim:addAttacker({attacker_id})"),
            Self::EndWanKai => "sim:endWanKai".to_string(),
            Self::SetSteelBody { enabled, is_super } => {
                format!("sim:steel({enabled},{is_super})")
            }
            Self::SetHitTarget {
                checker,
                target_clip,
            } => format!(
                "sim:hitTarget({checker}->{})",
                ascii_label_hint(target_clip)
            ),
            Self::SetTouchFloor { target_clip, .. } => {
                format!("sim:touchFloor({})", ascii_label_hint(target_clip))
            }
            Self::SetCross(v) => format!("sim:cross({v})"),
            Self::SetDirectToTarget => "sim:directToTarget".to_string(),
            Self::MoveToTarget { .. } => "sim:moveToTarget".to_string(),
            Self::MoveOnce { dx_fp, dy_fp } => format!("sim:moveOnce({dx_fp},{dy_fp})"),
            Self::MoveTarget { follow_mc, .. } => {
                format!("sim:moveTarget({})", follow_mc.as_deref().unwrap_or("xy"))
            }
            Self::ClearMoveTarget => "sim:clearMoveTarget".to_string(),
            Self::SetActionSlot { slot, value } => format!(
                "sim:setActionSlot({slot}={})",
                value.as_deref().map(ascii_label_hint).unwrap_or("null")
            ),
            Self::JustHit { hit_id, .. } => format!("sim:justHit({hit_id})"),
            Self::JustHitToPlay {
                hit_id,
                target_clip,
                ..
            } => format!(
                "sim:justHitToPlay({hit_id}->{})",
                ascii_label_hint(target_clip)
            ),
            Self::GetTargetState => "sim:getTargetState".to_string(),
            Self::TargetInRange { .. } => "sim:targetInRange".to_string(),
            Self::SetBishaAir { target, qi } => {
                format!("sim:setBishaAIR({},{qi})", ascii_label_hint(target))
            }
            Self::SetHitVoField {
                hit_id,
                field,
                value,
            } => format!("sim:setHitVO({hit_id}.{field}={value})"),
            Self::SetHurtAction { target_clip } => {
                format!("sim:setHurtAction({})", ascii_label_hint(target_clip))
            }
            Self::AddHpPercent { percent_ppm } => format!("sim:addHpPercent({percent_ppm}ppm)"),
            Self::LoseHp { amount } => format!("sim:loseHp({amount})"),
            Self::LoseEnergy { amount_fp } => format!("sim:loseEnergy({amount_fp})"),
            Self::AddEnergy { amount_fp } => format!("sim:addEnergy({amount_fp})"),
            Self::SetTargetApplyG(v) => format!("sim:targetApplyG({v})"),
            Self::SetTargetVelocity { vx_fp, vy_fp } => {
                format!("sim:setTargetVelocity({vx_fp},{vy_fp})")
            }
            Self::SetTargetDamping { dx_fp, dy_fp } => {
                format!("sim:setTargetDamping({dx_fp},{dy_fp})")
            }
            Self::HurtFly { vx_fp, vy_fp } => format!("sim:hurtFly({vx_fp},{vy_fp})"),
            Self::SetAllAct => "sim:setAllAct".to_string(),
            Self::SpeedUp {
                delta_fp,
                duration_ticks,
            } => format!("sim:speedUp({delta_fp},{duration_ticks}t)"),
            Self::AddTargetQi { delta } => format!("sim:addTargetQi({delta})"),
            Self::TransferTargetQiToSelf => "sim:transferTargetQiToSelf".to_string(),
            Self::DefineHitVo { hit_id, .. } => format!("sim:defineAction({hit_id})"),
            Self::SetTimelineVar { name, value } => format!("sim:setVar({name}={value})"),
            Self::AddTimelineVar { name, delta } => format!("sim:addVar({name}+={delta})"),
            Self::MoveOnceScaledVar { var_name, .. } => {
                format!("sim:moveOnceVar({var_name})")
            }
            Self::BindAttackerAlias {
                alias,
                attacker_name,
            } => format!("sim:bindAttacker({alias}={attacker_name})"),
            Self::AttackerControl {
                attacker_name,
                alias,
                ..
            } => format!(
                "sim:attackerControl({})",
                alias.as_deref().unwrap_or(attacker_name)
            ),
            Self::Conditional { event, .. } => format!("if:{}", event.summary_ascii()),
            Self::SlowDown { duration_ms } => format!("sim:slowDown({duration_ms}ms)"),
            Self::BishaFreeze { is_super, .. } => format!("sim:bishaFreeze({is_super})"),
            Self::EndBisha => "sim:endBisha".to_string(),
            Self::SwitchInternalStance { target_root_frame } => {
                format!("sim:switchStance({target_root_frame})")
            }
            Self::SetBeHitFlag(v) => format!("sim:setBeHit({v})"),
            Self::SetDefense => "sim:setDefense".to_string(),
            Self::SetMove => "sim:setMove".to_string(),
            Self::Loop { target } => format!("anim:loop({})", ascii_label_hint(target)),
            Self::Idle => "anim:idle".to_string(),
            Self::EndAct => "anim:endAct".to_string(),
            Self::Stop => "anim:stop".to_string(),
            Self::GotoAndPlay { target } => format!("anim:gotoPlay({})", ascii_label_hint(target)),
            Self::GotoAndStop { target } => format!("anim:gotoStop({})", ascii_label_hint(target)),
            Self::VisualEffect { name, .. } => format!("vfx:{name}"),
            Self::AudioCue { name } => format!("sfx:{name}"),
            Self::Unsupported {
                controller, method, ..
            } => format!("UNSUPPORTED:{controller}.{method}"),
        }
    }
}

fn ascii_label_hint(label: &str) -> &str {
    match label {
        "站立" => "idle",
        "走" => "walk",
        "瞬步" => "dash",
        "起跳" => "jump_start",
        "跳" => "jump",
        "跳中" => "jump_mid",
        "落" => "fall",
        "落地" => "land",
        _ if label.is_ascii() => label,
        _ => "label",
    }
}

/// Tracks dispatched animation events across simulation ticks without silently dropping unsupported ones.
#[derive(Clone, Debug, Default)]
pub struct AnimationEventDispatcher {
    pub unsupported_seen: BTreeSet<String>,
    pub recent_events: Vec<String>,
}

impl AnimationEventDispatcher {
    pub fn dispatch(&mut self, events: &[TypedAnimationEvent]) -> Vec<String> {
        let mut newly_unsupported = Vec::new();
        for ev in events {
            let label = ev.summary_ascii();
            if let TypedAnimationEvent::Unsupported {
                controller,
                method,
                args,
            } = ev
            {
                let key = format!("{controller}.{method}({})", args.join(","));
                if self.unsupported_seen.insert(key.clone()) {
                    newly_unsupported.push(key);
                }
            }
            self.recent_events.push(label);
            if self.recent_events.len() > 6 {
                self.recent_events.remove(0);
            }
        }
        newly_unsupported
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnimationStepOutput {
    pub entered_source_frame: Option<u32>,
    pub triggered_events: Vec<TypedAnimationEvent>,
    pub completed_clip_label: Option<String>,
}

impl AnimationPlayerState {
    /// Switch clip like `FighterMC.goFrame(label, play)`:
    /// resets cursor only if changing clip or `force` is true.
    pub fn go_frame(&mut self, clip_index: usize, play: bool, force: bool) {
        if self.clip_index != clip_index || force {
            self.clip_index = clip_index;
            self.frame_cursor = 0;
            self.tick_in_frame = 0;
            self.finished = false;
            self.pending_enter_frame0 = play;
            self.pending_stopped_entry = !play;
        } else if play && !self.playing && self.frame_cursor == 0 && self.tick_in_frame == 0 {
            self.pending_enter_frame0 = true;
            self.pending_stopped_entry = false;
        } else if play {
            self.pending_stopped_entry = false;
        }
        if !play {
            self.pending_enter_frame0 = false;
        }
        self.playing = play;
    }

    pub fn current_source_frame(&self, clips: &[AnimationClipData]) -> Option<u32> {
        let clip = clips.get(self.clip_index)?;
        clip.frames.get(self.frame_cursor).copied()
    }

    /// Advance one animation frame immediately (developer debug frame-step).
    pub fn step_one_debug_frame(&mut self, clips: &[AnimationClipData]) -> AnimationStepOutput {
        self.playing = true;
        self.tick_in_frame = TICKS_PER_ANIM_FRAME - 1;
        self.step_60hz_tick(clips)
    }

    /// Advance 1 deterministic 60 Hz tick at normal 30 FPS animation cadence (`2` ticks/frame).
    pub fn step_60hz_tick(&mut self, clips: &[AnimationClipData]) -> AnimationStepOutput {
        self.step_60hz_tick_with_cadence(clips, TICKS_PER_ANIM_FRAME as u8)
    }

    /// Advance 1 deterministic 60 Hz tick with configurable ticks-per-animation-frame cadence
    /// (`2` normally at 30 FPS; `3` during `EffectCtrl.slowDown(1.5)` at 20 FPS).
    pub fn step_60hz_tick_with_cadence(
        &mut self,
        clips: &[AnimationClipData],
        ticks_per_anim_frame: u8,
    ) -> AnimationStepOutput {
        let mut out = AnimationStepOutput::default();
        let Some(clip) = clips.get(self.clip_index) else {
            return out;
        };
        if clip.frames.is_empty() {
            return out;
        }

        if self.playing && !self.finished && self.pending_enter_frame0 {
            self.pending_enter_frame0 = false;
            let f0 = clip.frames[self.frame_cursor];
            out.entered_source_frame = Some(f0);
            out.triggered_events = collect_frame_events(clip, f0);
        }

        self.elapsed_ticks += 1;
        self.tick_in_frame += 1;
        let cadence = ticks_per_anim_frame.max(1) as u32;
        if self.tick_in_frame < cadence {
            return out;
        }
        self.tick_in_frame = 0;

        if !self.playing || self.finished {
            return out;
        }

        if self.frame_cursor + 1 < clip.frames.len() {
            self.frame_cursor += 1;
            let f = clip.frames[self.frame_cursor];
            out.entered_source_frame = Some(f);
            out.triggered_events.extend(collect_frame_events(clip, f));
            return out;
        }

        // End of clip segment
        self.completed_count += 1;
        out.completed_clip_label = Some(clip.label.clone());
        match clip.loop_behavior.as_str() {
            "loop" => {
                let target_idx = clip
                    .loop_target
                    .as_deref()
                    .and_then(|lbl| clips.iter().position(|c| c.label == lbl))
                    .unwrap_or(self.clip_index);
                self.clip_index = target_idx;
                self.frame_cursor = 0;
                self.pending_enter_frame0 = true;
            }
            "end_to_idle" => {
                let idle_idx = clips.iter().position(|c| c.label == "站立").unwrap_or(0);
                self.clip_index = idle_idx;
                self.frame_cursor = 0;
                self.playing = false;
            }
            "stop_at_end" => {
                self.finished = true;
                self.playing = false;
            }
            _ => {
                self.frame_cursor = 0;
            }
        }

        if !self.finished && self.playing && !self.pending_enter_frame0 {
            if let Some(next_clip) = clips.get(self.clip_index) {
                if let Some(f) = next_clip.frames.get(self.frame_cursor).copied() {
                    out.entered_source_frame = Some(f);
                    out.triggered_events = collect_frame_events(next_clip, f);
                }
            }
        }
        out
    }
}

pub fn collect_frame_events(
    clip: &AnimationClipData,
    source_frame: u32,
) -> Vec<TypedAnimationEvent> {
    clip.events
        .iter()
        .filter(|e| e.frame == source_frame)
        .map(TypedAnimationEvent::from_raw)
        .collect()
}

/// Convert SWF top-left-relative trimmed sprite bounds into Bevy center offset relative to character origin.
/// SWF Y points down; Bevy Y points up.
pub fn swf_sprite_center_offset(frame: &AtlasFrameEntry, facing_right: bool) -> (f32, f32) {
    let half_w = frame.w as f32 * 0.5;
    let half_h = frame.h as f32 * 0.5;
    let cx = if facing_right {
        frame.offset_x as f32 + half_w
    } else {
        -(frame.offset_x as f32 + half_w)
    };
    let cy = -(frame.offset_y as f32 + half_h);
    (cx, cy)
}

/// Convert SWF collision rectangle (origin-relative, Y-down) into Bevy center offset (Y-up).
pub fn swf_rect_center_offset(rect: &RectI32, facing_right: bool) -> (f32, f32) {
    let half_w = rect.w as f32 * 0.5;
    let half_h = rect.h as f32 * 0.5;
    let cx = if facing_right {
        rect.x as f32 + half_w
    } else {
        -(rect.x as f32 + half_w)
    };
    let cy = -(rect.y as f32 + half_h);
    (cx, cy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categorizes_simulation_animation_visual_and_unsupported_events() {
        let dash = TypedAnimationEvent::from_raw(&RawAnimationEvent {
            frame: 35,
            controller: "mc_ctrler".into(),
            method: "dash".into(),
            args: vec!["2.3".into()],
            condition: None,
        });
        assert_eq!(dash.category(), EventCategory::Simulation);

        let lp = TypedAnimationEvent::from_raw(&RawAnimationEvent {
            frame: 26,
            controller: "mc_ctrler".into(),
            method: "loop".into(),
            args: vec!["走".into()],
            condition: None,
        });
        assert_eq!(lp.category(), EventCategory::AnimationControl);

        let vfx = TypedAnimationEvent::from_raw(&RawAnimationEvent {
            frame: 12,
            controller: "effect_ctrler".into(),
            method: "walk".into(),
            args: vec![],
            condition: None,
        });
        assert_eq!(vfx.category(), EventCategory::Visual);

        let cancel = TypedAnimationEvent::from_raw(&RawAnimationEvent {
            frame: 134,
            controller: "mc_ctrler".into(),
            method: "setAttack".into(),
            args: vec!["砍2".into()],
            condition: None,
        });
        assert_eq!(cancel.category(), EventCategory::Simulation);

        let fire = TypedAnimationEvent::from_raw(&RawAnimationEvent {
            frame: 110,
            controller: "mc_ctrler".into(),
            method: "fire".into(),
            args: vec!["tzatm".into()],
            condition: None,
        });
        assert_eq!(fire.category(), EventCategory::Simulation);

        let add_att = TypedAnimationEvent::from_raw(&RawAnimationEvent {
            frame: 110,
            controller: "mc_ctrler".into(),
            method: "addAttacker".into(),
            args: vec!["fenshen".into()],
            condition: None,
        });
        assert_eq!(add_att.category(), EventCategory::Simulation);

        let unsup = TypedAnimationEvent::from_raw(&RawAnimationEvent {
            frame: 110,
            controller: "mc_ctrler".into(),
            method: "unknownFutureHook".into(),
            args: vec!["dummy".into()],
            condition: None,
        });
        assert_eq!(unsup.category(), EventCategory::Unsupported);
    }

    #[test]
    fn animation_30fps_static_pose_does_not_advance_when_playing_false() {
        let clips = vec![AnimationClipData {
            label: "站立".into(),
            start_frame: 1,
            end_frame: 9,
            frame_count: 9,
            fps: 30,
            duration_ticks_60hz: 18,
            loop_behavior: "none".into(),
            loop_target: None,
            frames: (1..=9).collect(),
            events: vec![],
            follow_anchors: Default::default(),
        }];
        let mut p = AnimationPlayerState::default();
        p.go_frame(0, false, true);
        for _ in 0..10 {
            p.step_60hz_tick(&clips);
        }
        assert_eq!(p.current_source_frame(&clips), Some(1));
    }

    #[test]
    fn pivot_and_horizontal_mirror_math_preserves_origin() {
        let frame = AtlasFrameEntry {
            empty: false,
            hash: None,
            w: 69,
            h: 46,
            pivot_x: 30,
            pivot_y: 23,
            offset_x: -30,
            offset_y: -23,
            page: Some(0),
            x: 0,
            y: 0,
        };
        assert_eq!(swf_sprite_center_offset(&frame, true), (4.5, 0.0));
        assert_eq!(swf_sprite_center_offset(&frame, false), (-4.5, 0.0));
    }
}
