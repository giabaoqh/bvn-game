//! Deterministic 60 Hz match and fighter simulation porting BVN 3.5 physics and combat rules.
//!
//! All state uses fixed-point Q24.8 (`FP_SCALE = 256`) and deterministic ordering
//! so `MatchSimState` supports rollback snapshots, versioned serialization, and stable hashes.

use crate::animation::{AnimationPlayerState, AnimationStepOutput, TypedAnimationEvent};
use crate::assets::{
    AnimationClipData, AttackerSpawnParams, CmpOp, ConditionExpr, LoadedCharacterAssets,
    MovementStats, ProjectilesFile, RectI32, SkillDef, STAGE_WIDTH,
};
use crate::assist::LoadedAssistAssets;
use crate::combat::{
    resolve_active_hitboxes_for_stance, resolve_hurtboxes, resolve_projectile_hit_rect,
    ActiveHitbox, WorldRect,
};
use crate::stage::{FloorsFile, StageDef};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MATCH_STATE_VERSION: u32 = 15;
pub const SIMULATION_HZ: u32 = 60;
pub const FP_SCALE: i32 = 256;
pub const MAX_CONDITION_EVAL_DEPTH: usize = 16;

/// Stable 64-bit FNV-1a hash of a character variant ID (`character.id`).
/// Keeping character identity in state_hash invariant to CharacterRegistry load order
/// prevents adding unrelated characters from altering match hashes or replay determinism.
#[inline]
pub fn stable_character_id_hash(id: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in id.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatchStateError {
    VersionMismatch { found: u32, expected: u32 },
    FingerprintMismatch { found: u64, expected: u64 },
    ParseError(String),
}

impl std::fmt::Display for MatchStateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::VersionMismatch { found, expected } => {
                write!(f, "snapshot version {found} != expected {expected}")
            }
            Self::FingerprintMismatch { found, expected } => {
                write!(
                    f,
                    "asset compatibility fingerprint {found:#x} != local {expected:#x}"
                )
            }
            Self::ParseError(e) => write!(f, "snapshot deserialize error: {e}"),
        }
    }
}

impl std::error::Error for MatchStateError {}

pub const SPEED_PLUS_FP: i32 = 128; // 0.5 at 60 Hz
pub const G_MAX_FP: i32 = 12 * FP_SCALE;
pub const G_ADD_TICK_FP: i32 = 154; // round(1.2 * 0.5 * 256)
pub const G_ON_FLOOR_FP: i32 = 4 * FP_SCALE;
pub const JUMP_DAMPING_Y_FP: i32 = 128; // 0.5
pub const FLOOR_SNAP_MARGIN_FP: i32 = 12 * FP_SCALE;
pub const FLOOR_VO_MARGIN_FP: i32 = 5 * FP_SCALE; // `10 * SPEED_PLUS_DEFAULT` in `GameLogic.isInAir`
pub const FLOOR_SWF_Y_FP: i32 = 150 * FP_SCALE;
pub const STAGE_LEFT_FP: i32 = -(STAGE_WIDTH / 2 - 10) * FP_SCALE;
pub const STAGE_RIGHT_FP: i32 = (STAGE_WIDTH / 2 - 10) * FP_SCALE;

pub const DEFAULT_HP_MAX: i32 = 1000;
pub const DEFAULT_ENERGY_MAX_FP: i32 = 100 * FP_SCALE;
pub const DEFAULT_QI_MAX: i32 = 300;
pub const DEFAULT_FZQI_MAX_FP: i32 = 100 * FP_SCALE;
pub const FZQI_REGEN_PER_ANIMATE_FP: i32 = 51; // `0.2 * 256` at 30 FPS (`FighterMain.renderFzQi`)
pub const DEFAULT_ROUND_TIME_SECS: i32 = 60;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageFloorFp {
    pub x_from_fp: i32,
    pub x_to_fp: i32,
    pub y_fp: i32,
}

impl StageFloorFp {
    /// Exact fixed-point port of `FloorVO.hitTest(x, y, margin)`.
    pub fn hit_test(&self, x_fp: i32, y_fp: i32, margin_fp: i32) -> bool {
        y_fp > self.y_fp - margin_fp
            && y_fp < self.y_fp + margin_fp
            && x_fp > self.x_from_fp
            && x_fp < self.x_to_fp
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageSimConfig {
    pub stage_id: String,
    pub left_fp: i32,
    pub right_fp: i32,
    pub player_bottom_fp: i32,
    pub p1_spawn_x_fp: i32,
    pub p1_spawn_y_fp: i32,
    pub p2_spawn_x_fp: i32,
    pub p2_spawn_y_fp: i32,
    pub floors: Vec<StageFloorFp>,
}

impl StageSimConfig {
    pub fn default_sandbox() -> Self {
        Self {
            stage_id: "default".to_string(),
            left_fp: -(STAGE_WIDTH / 2) * FP_SCALE,
            right_fp: (STAGE_WIDTH / 2) * FP_SCALE,
            player_bottom_fp: FLOOR_SWF_Y_FP,
            p1_spawn_x_fp: -160 * FP_SCALE,
            p1_spawn_y_fp: FLOOR_SWF_Y_FP,
            p2_spawn_x_fp: 160 * FP_SCALE,
            p2_spawn_y_fp: FLOOR_SWF_Y_FP,
            floors: Vec::new(),
        }
    }

    pub fn from_stage(stage: &StageDef, floors_file: &FloorsFile) -> Self {
        let to_fp = |v: f32| (v * FP_SCALE as f32).round() as i32;
        Self {
            stage_id: stage.id.clone(),
            left_fp: to_fp(stage.left),
            right_fp: to_fp(stage.right),
            player_bottom_fp: to_fp(stage.player_bottom),
            p1_spawn_x_fp: to_fp(stage.p1_spawn.x),
            p1_spawn_y_fp: to_fp(stage.p1_spawn.y),
            p2_spawn_x_fp: to_fp(stage.p2_spawn.x),
            p2_spawn_y_fp: to_fp(stage.p2_spawn.y),
            floors: floors_file
                .floors
                .iter()
                .map(|fl| StageFloorFp {
                    x_from_fp: to_fp(fl.x_from),
                    x_to_fp: to_fp(fl.x_to),
                    y_fp: to_fp(fl.y),
                })
                .collect(),
        }
    }

    #[inline]
    pub fn wall_left_fp(&self) -> i32 {
        self.left_fp + 10 * FP_SCALE
    }

    #[inline]
    pub fn wall_right_fp(&self) -> i32 {
        self.right_fp - 10 * FP_SCALE
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchPhase {
    Fighting,
    RoundOver { winner: Option<usize> },
}

/// Verified subset of `FighterActionState` + Phase 4A movement states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CharacterMoveState {
    Idle,
    Walking,
    Dashing,
    JumpStartup,
    Ascending,
    Falling,
    Landing,
    Defending,
    Attacking,
    Skill,
    Hurt,
    HurtFlying,
    HurtDown,
    WanKai,
    Dead,
}

impl CharacterMoveState {
    pub fn is_attacking(self) -> bool {
        matches!(self, Self::Attacking | Self::Skill)
    }

    pub fn is_hurting(self) -> bool {
        matches!(self, Self::Hurt | Self::HurtFlying | Self::HurtDown)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HitVoOverride {
    #[serde(default)]
    pub power: Option<i32>,
    #[serde(default)]
    pub hit_type: Option<i32>,
    #[serde(default)]
    pub hit_x_fp: Option<i32>,
    #[serde(default)]
    pub hit_y_fp: Option<i32>,
    #[serde(default)]
    pub hurt_time: Option<i32>,
    pub hurt_type: Option<i32>,
    pub is_break_def: Option<bool>,
}

impl HitVoOverride {
    fn apply_to(&self, skill: &mut SkillDef) {
        if let Some(p) = self.power {
            skill.power = p;
        }
        if let Some(ht) = self.hit_type {
            skill.hit_type = ht;
        }
        if let Some(hx) = self.hit_x_fp {
            skill.hit_x_fp = hx;
        }
        if let Some(hy) = self.hit_y_fp {
            skill.hit_y_fp = hy;
        }
        if let Some(htime) = self.hurt_time {
            skill.hurt_time = htime;
        }
        if let Some(ht) = self.hurt_type {
            skill.hurt_type = ht;
        }
        if let Some(bd) = self.is_break_def {
            skill.is_break_def = bd;
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CancelWindows {
    pub attack: Option<String>,
    pub skill1: Option<String>,
    pub skill2: Option<String>,
    pub zhao1: bool,
    pub zhao2: bool,
    pub zhao3: bool,
    #[serde(default)]
    pub catch1: Option<String>,
    #[serde(default)]
    pub catch2: Option<String>,
    pub bisha: Option<String>,
    pub bisha_up: Option<String>,
    pub bisha_super: Option<String>,
    #[serde(default)]
    pub bisha_air: Option<(String, i32)>,
    pub attack_air: Option<String>,
    pub skill_air: Option<String>,
    pub dash: bool,
    pub jump: bool,
    pub air_move: bool,
    #[serde(default = "default_true_bool")]
    pub defense: bool,
    #[serde(default)]
    pub move_cancel: bool,
}

impl CancelWindows {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn arm_default_catches(&mut self) {
        self.catch1 = Some("摔1".to_string());
        self.catch2 = Some("摔2".to_string());
        self.defense = true;
    }
}

fn default_true_bool() -> bool {
    true
}

/// Active continuous opponent positioning state (`FighterMcCtrler.moveTarget` / `MoveTargetParamVO.as`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveTargetState {
    pub target_idx: u8,
    pub follow_mc: Option<String>,
    pub x_fp: Option<i32>,
    pub y_fp: Option<i32>,
    pub has_speed: bool,
    pub speed_x_fp: i32,
    pub speed_y_fp: i32,
    #[serde(default = "default_true_bool")]
    pub prev_target_apply_g: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FighterInput {
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub jump_just_pressed: bool,
    pub dash_just_pressed: bool,
    pub attack_just_pressed: bool,
    pub skill_just_pressed: bool,
    pub bisha_just_pressed: bool,
    pub assist_just_pressed: bool,
    /// Assist key level state: `FighterKeyCtrl.specailSkill()` reads `GameInputer.special(type, 0)`,
    /// i.e. "is down" (not just-down), so holding the key summons as soon as it becomes legal.
    #[serde(default)]
    pub assist_held: bool,
    /// `J+K` (`attack && jump` in `GameKeyInput.wankai`).
    pub wankai_pressed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NestedChildRuntimeState {
    pub sprite_id: u32,
    pub frame: u32,
    pub tick_in_frame: u8,
    pub stopped: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectileHitSpec {
    pub id: String,
    pub power: i32,
    pub hit_type: i32,
    pub hit_x_fp: i32,
    pub hit_y_fp: i32,
    pub hurt_time: i32,
    pub hurt_type: i32,
    pub is_break_def: bool,
    pub slow_down_ms: u32,
}

impl From<&SkillDef> for ProjectileHitSpec {
    fn from(s: &SkillDef) -> Self {
        Self {
            id: s.id.clone(),
            power: s.power,
            hit_type: s.hit_type,
            hit_x_fp: s.hit_x_fp,
            hit_y_fp: s.hit_y_fp,
            hurt_time: s.hurt_time,
            hurt_type: s.hurt_type,
            is_break_def: s.is_break_def,
            slow_down_ms: s.slow_down_ms,
        }
    }
}

impl ProjectileHitSpec {
    fn to_skill_def(&self) -> SkillDef {
        SkillDef {
            id: self.id.clone(),
            power: self.power,
            hit_type: self.hit_type,
            hit_x_fp: self.hit_x_fp,
            hit_y_fp: self.hit_y_fp,
            hurt_time: self.hurt_time,
            hurt_type: self.hurt_type,
            is_break_def: self.is_break_def,
            slow_down_ms: self.slow_down_ms,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkillEntityKind {
    #[default]
    Projectile,
    Attacker,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillEntityState {
    pub entity_id: u32,
    pub owner_fighter_id: u8,
    pub owner_variant_index: usize,
    pub kind: SkillEntityKind,
    pub projectile_id: String,
    pub sprite_id: u32,
    pub facing_right: bool,
    pub x_fp: i32,
    pub y_fp: i32,
    pub vx_fp: i32,
    pub vy_fp: i32,
    pub ax_fp: i32,
    pub ay_fp: i32,
    pub max_vx_fp: i32,
    pub min_vx_fp: i32,
    pub max_vy_fp: i32,
    pub min_vy_fp: i32,
    pub damping_x_fp: i32,
    pub damping_y_fp: i32,
    pub g_fp: i32,
    pub is_apply_g: bool,
    pub is_in_air: bool,
    pub scale_x_fp: i32,
    pub scale_y_fp: i32,
    pub hold_ticks_left: i32,
    pub hits_left: i32,
    pub hp: i32,
    pub hp_max: i32,
    pub hit_able: bool,
    pub is_hit: bool,
    pub timed_out: bool,
    pub anim_frame: u32,
    pub anim_tick: u8,
    pub total_frames: u32,
    pub loop_start_frame: u32,
    pub loop_trigger_frame: Option<u32>,
    pub timeout_label_frame: Option<u32>,
    pub hit_label_frame: u32,
    pub local_hit_area: RectI32,
    pub skill: ProjectileHitSpec,
    pub hit_cooldown: u8,
    pub remove_requested: bool,
    #[serde(default)]
    pub follow_target_x: bool,
    #[serde(default)]
    pub follow_target_y: bool,
    #[serde(default)]
    pub spawn_offset_x_fp: i32,
    #[serde(default)]
    pub spawn_offset_y_fp: i32,
    #[serde(default)]
    pub hit_target_checker: Option<String>,
    #[serde(default)]
    pub hit_target_action: Option<String>,
    #[serde(default = "default_true_bool")]
    pub playing: bool,
    #[serde(default)]
    pub allow_cross_x: bool,
    #[serde(default)]
    pub allow_cross_bottom: bool,
    #[serde(default)]
    pub owner_stance_frame: u16,
    #[serde(default)]
    pub is_touch_floor: bool,
    #[serde(default)]
    pub touch_floor_action: Option<String>,
    #[serde(default)]
    pub owner_assist_index: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistHitRecord {
    pub target_fighter_id: u8,
    pub hit_vo_id: String,
    pub guarded: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistEntityState {
    pub entity_id: u32,
    pub owner_fighter_id: u8,
    pub assist_index: usize,
    pub assist_id: String,
    pub sprite_id: u16,
    pub facing_right: bool,
    pub x_fp: i32,
    pub y_fp: i32,
    pub vx_fp: i32,
    pub vy_fp: i32,
    pub damping_x_fp: i32,
    pub damping_y_fp: i32,
    pub g_fp: i32,
    pub is_apply_g: bool,
    pub is_in_air: bool,
    pub is_attacking: bool,
    pub anim_frame: u32,
    pub anim_tick: u8,
    pub total_frames: u32,
    pub hit_cooldown: u8,
    pub remove_requested: bool,
    #[serde(default)]
    pub follow_target_x: bool,
    #[serde(default)]
    pub follow_target_y: bool,
    #[serde(default)]
    pub spawn_offset_x_fp: i32,
    #[serde(default)]
    pub spawn_offset_y_fp: i32,
    #[serde(default)]
    pub hit_target_checker: Option<String>,
    #[serde(default)]
    pub hit_target_action: Option<String>,
    #[serde(default)]
    pub hit_records: Vec<AssistHitRecord>,
}

impl AssistEntityState {
    fn record_hit(&mut self, target_fighter_id: u8, hit_vo_id: &str, guarded: bool) {
        if let Some(existing) = self
            .hit_records
            .iter_mut()
            .find(|r| r.target_fighter_id == target_fighter_id && r.hit_vo_id == hit_vo_id)
        {
            existing.guarded = guarded;
        } else {
            self.hit_records.push(AssistHitRecord {
                target_fighter_id,
                hit_vo_id: hit_vo_id.to_string(),
                guarded,
            });
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioCueKind {
    StartSound,
    Footstep,
    HitImpact,
    GuardBlock,
    HurtVoice,
    HurtFlyVoice,
    DieVoice,
    ProjectileSpawn,
    ProjectileHit,
    BishaFreeze,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioCueEvent {
    pub tick: u64,
    pub seq: u16,
    pub fighter_id: u8,
    pub kind: AudioCueKind,
    pub swf_sound_id: Option<u32>,
    pub sound_key: String,
}

impl AudioCueEvent {
    pub fn dedup_id(&self) -> (u64, u8, u16, &str) {
        (self.tick, self.fighter_id, self.seq, &self.sound_key)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FighterSimState {
    pub id: u8,
    pub variant_index: usize,
    #[serde(default)]
    pub variant_id_hash: u64,
    pub assist_index: Option<usize>,
    pub assist_id: Option<String>,
    pub state: CharacterMoveState,
    pub hp: i32,
    pub hp_max: i32,
    pub energy_fp: i32,
    pub energy_max_fp: i32,
    pub energy_overload: bool,
    pub energy_add_gap: u8,
    pub qi: i32,
    pub qi_max: i32,
    pub fzqi_fp: i32,
    pub fzqi_max_fp: i32,
    pub buff_attack_bonus_pct: i32,
    pub buff_attack_ticks_left: u16,
    #[serde(default)]
    pub buff_defense_bonus_pct: i32,
    #[serde(default)]
    pub buff_defense_ticks_left: u16,
    #[serde(default)]
    pub hp_frac_fp: u16,
    pub x_fp: i32,
    pub y_fp: i32,
    pub vx_fp: i32,
    pub vy_fp: i32,
    pub damping_x_fp: i32,
    pub damping_y_fp: i32,
    pub g_fp: i32,
    pub is_apply_g: bool,
    pub is_in_air: bool,
    pub is_touch_floor: bool,
    pub is_touch_bottom: bool,
    pub current_floor_idx: Option<usize>,
    pub is_allow_be_hit: bool,
    pub is_defense_hitting: bool,
    pub is_steel_body: bool,
    pub is_super_steel_body: bool,
    pub is_cross: bool,
    pub facing_right: bool,
    pub jump_times_left: u8,
    pub air_hit_times_left: u8,
    pub jump_delay_frames: u8,
    pub be_hit_gap: u8,
    pub hurt_hold_frames: i32,
    pub defense_hold_frames: i32,
    pub hurt_fly_state: u8, // 0=none, 1=flying, 2=falling, 3=bounce, 4=down
    pub hurt_fly_frame: i32,
    pub hurt_down_frame: i32,
    pub active_skill_id: Option<String>,
    pub last_hurt_hit_id: Option<String>,
    pub last_defense_hit_id: Option<String>,
    pub hit_target_checker: Option<String>,
    pub hit_target_action: Option<String>,
    pub touch_floor_action: Option<String>,
    pub touch_floor_break_act: bool,
    #[serde(default)]
    pub hurt_action: Option<String>,
    pub cancel_windows: CancelWindows,
    #[serde(default)]
    pub hit_vo_overrides: BTreeMap<String, HitVoOverride>,
    #[serde(default)]
    pub move_target: Option<MoveTargetState>,
    #[serde(default)]
    pub speed_buff_delta_fp: i32,
    #[serde(default)]
    pub speed_buff_ticks_left: u16,
    #[serde(default)]
    pub speed_buff_active: bool,
    #[serde(default)]
    pub timeline_vars: BTreeMap<String, i32>,
    #[serde(default)]
    pub attacker_aliases: BTreeMap<String, u32>,
    #[serde(default)]
    pub active_stance_frame: u16,
    #[serde(default)]
    pub stance_be_hit: bool,
    pub nested_children: Vec<NestedChildRuntimeState>,
    pub anim: AnimationPlayerState,
}

impl FighterSimState {
    pub fn new(id: u8, variant_index: usize, x_fp: i32, facing_right: bool) -> Self {
        Self::new_at(
            id,
            variant_index,
            None,
            None,
            x_fp,
            FLOOR_SWF_Y_FP,
            facing_right,
        )
    }

    pub fn new_at(
        id: u8,
        variant_index: usize,
        assist_index: Option<usize>,
        assist_id: Option<String>,
        x_fp: i32,
        y_fp: i32,
        facing_right: bool,
    ) -> Self {
        Self {
            id,
            variant_index,
            variant_id_hash: variant_index as u64,
            assist_index,
            assist_id,
            state: CharacterMoveState::Idle,
            hp: DEFAULT_HP_MAX,
            hp_max: DEFAULT_HP_MAX,
            energy_fp: DEFAULT_ENERGY_MAX_FP,
            energy_max_fp: DEFAULT_ENERGY_MAX_FP,
            energy_overload: false,
            energy_add_gap: 0,
            qi: 0,
            qi_max: DEFAULT_QI_MAX,
            fzqi_fp: DEFAULT_FZQI_MAX_FP,
            fzqi_max_fp: DEFAULT_FZQI_MAX_FP,
            buff_attack_bonus_pct: 0,
            buff_attack_ticks_left: 0,
            buff_defense_bonus_pct: 0,
            buff_defense_ticks_left: 0,
            hp_frac_fp: 0,
            x_fp,
            y_fp,
            vx_fp: 0,
            vy_fp: 0,
            damping_x_fp: 0,
            damping_y_fp: 0,
            g_fp: G_ON_FLOOR_FP,
            is_apply_g: true,
            is_in_air: false,
            is_touch_floor: true,
            is_touch_bottom: true,
            current_floor_idx: None,
            is_allow_be_hit: true,
            is_defense_hitting: false,
            is_steel_body: false,
            is_super_steel_body: false,
            is_cross: false,
            facing_right,
            jump_times_left: 2,
            air_hit_times_left: 1,
            jump_delay_frames: 0,
            be_hit_gap: 0,
            hurt_hold_frames: 0,
            defense_hold_frames: 0,
            hurt_fly_state: 0,
            hurt_fly_frame: 0,
            hurt_down_frame: 0,
            active_skill_id: None,
            last_hurt_hit_id: None,
            last_defense_hit_id: None,
            hit_target_checker: None,
            hit_target_action: None,
            touch_floor_action: None,
            touch_floor_break_act: false,
            hurt_action: None,
            cancel_windows: {
                let mut cw = CancelWindows::default();
                cw.arm_default_catches();
                cw
            },
            hit_vo_overrides: BTreeMap::new(),
            move_target: None,
            speed_buff_delta_fp: 0,
            speed_buff_ticks_left: 0,
            speed_buff_active: false,
            timeline_vars: BTreeMap::new(),
            attacker_aliases: BTreeMap::new(),
            active_stance_frame: 0,
            stance_be_hit: false,
            nested_children: Vec::new(),
            anim: AnimationPlayerState::default(),
        }
    }

    pub fn effective_speed_fp(&self, stats: &MovementStats) -> i32 {
        (stats.speed + self.speed_buff_delta_fp).max(FP_SCALE)
    }

    /// Exact AS3 `FighterActionState` integer mapping for `getTargetState()`.
    pub fn as3_action_state(&self) -> i32 {
        if self.hurt_action.is_some()
            && !self.state.is_hurting()
            && self.state != CharacterMoveState::Dead
            && self.state != CharacterMoveState::WanKai
        {
            return 16; // `FighterActionState.HURT_ACT_ING` (`setHurtAction`)
        }
        match self.state {
            CharacterMoveState::Idle
            | CharacterMoveState::Walking
            | CharacterMoveState::Landing => 0,
            CharacterMoveState::Attacking => 10,
            CharacterMoveState::Skill => match self.active_skill_id.as_deref() {
                Some("超必杀") => 13,
                Some(s)
                    if s.starts_with("必杀")
                        || s.starts_with("上必杀")
                        || s.starts_with("空中必杀") =>
                {
                    12
                }
                _ => 11,
            },
            CharacterMoveState::JumpStartup
            | CharacterMoveState::Ascending
            | CharacterMoveState::Falling => 14,
            CharacterMoveState::Dashing => 15,
            CharacterMoveState::Defending => 20,
            CharacterMoveState::Hurt => 21,
            CharacterMoveState::HurtFlying => 22,
            CharacterMoveState::HurtDown => {
                if self.hurt_fly_state == 4 {
                    24
                } else {
                    23
                }
            }
            CharacterMoveState::Dead => 30,
            CharacterMoveState::WanKai => 50,
        }
    }

    pub fn bevy_pos_pixels(&self) -> (f32, f32) {
        (
            self.x_fp as f32 / FP_SCALE as f32,
            -(self.y_fp as f32 / FP_SCALE as f32),
        )
    }

    pub fn has_energy(&self, cost_fp: i32, allow_overload: bool) -> bool {
        if self.energy_fp >= cost_fp {
            return true;
        }
        allow_overload && !self.energy_overload
    }

    pub fn use_energy(&mut self, cost_fp: i32) {
        self.energy_fp -= cost_fp;
        self.energy_add_gap = 24; // `0.8 * 30` anim frames (`FighterMain.useEnergy`)
        if self.energy_fp < 0 {
            self.energy_fp = 0;
            self.energy_overload = true;
        }
    }

    pub fn add_qi(&mut self, amount: i32) {
        self.qi = (self.qi + amount).min(self.qi_max);
    }

    pub fn use_qi(&mut self, cost: i32) -> bool {
        if self.qi < cost {
            return false;
        }
        self.qi -= cost;
        true
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchSimState {
    pub version: u32,
    pub tick: u64,
    pub phase: MatchPhase,
    pub round_timer_secs: i32,
    pub timer_anim_counter: u8,
    pub next_entity_id: u32,
    pub freeze_owner: Option<u8>,
    pub freeze_face_id: Option<String>,
    /// Remaining 60 Hz ticks of `EffectCtrl.slowDown` global time dilation (`0` = normal 1.0x).
    pub slow_down_ticks: u16,
    /// Time dilation factor in Q24.8 (`0`/`256` = normal; `384` = 1.5x slower matching `GameCtrl.slow(1.5)`).
    pub slow_down_rate_fp: i32,
    pub stage: StageSimConfig,
    pub asset_fingerprint: u64,
    pub fighters: [FighterSimState; 2],
    pub projectiles: Vec<SkillEntityState>,
    pub assists: Vec<AssistEntityState>,
    #[serde(skip, default)]
    pub tick_audio_events: Vec<AudioCueEvent>,
    #[serde(skip, default)]
    next_audio_seq: u16,
}

impl Default for MatchSimState {
    fn default() -> Self {
        Self::new_match(0, 1)
    }
}

/// Compute a deterministic 64-bit asset compatibility fingerprint for rollback & future P2P negotiation,
/// hashing each selected fighter together with its transitive transformation dependency closure.
pub fn compute_match_asset_fingerprint_with_closures(
    p1_idx: usize,
    p2_idx: usize,
    variants: &[LoadedCharacterAssets],
    stage: Option<&StageDef>,
    p1_assist: Option<&LoadedAssistAssets>,
    p2_assist: Option<&LoadedAssistAssets>,
) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= b as u64;
            *h = h.wrapping_mul(0x100000001b3);
        }
    };
    let hash_closure = |h: &mut u64, root_idx: usize| {
        if let Some(root) = variants.get(root_idx) {
            let mut visited: Vec<String> = Vec::new();
            let mut queue: Vec<usize> = vec![root_idx];
            while let Some(cur) = queue.pop() {
                let c = &variants[cur];
                if visited.iter().any(|x| x == &c.character.id) {
                    continue;
                }
                visited.push(c.character.id.clone());
                mix(h, c.character.id.as_bytes());
                mix(h, c.character.gameplay_fingerprint_sha256.as_bytes());
                for st in &c.character.internal_stances {
                    mix(h, b":stance:");
                    mix(h, &st.root_frame.to_le_bytes());
                    mix(h, &st.sprite_id.to_le_bytes());
                    mix(h, st.gameplay_fingerprint_sha256.as_bytes());
                }
                mix(h, b",");
                for tr in &c.character.transformations {
                    if let Some(tid) = tr.target_character_id.as_deref() {
                        if let Some(tidx) = variants.iter().position(|v| v.character.id == tid) {
                            if !visited.iter().any(|x| x == tid) {
                                queue.push(tidx);
                            }
                        }
                    }
                }
            }
            let _ = root;
        }
    };
    hash_closure(&mut h, p1_idx);
    mix(&mut h, b"|");
    hash_closure(&mut h, p2_idx);
    mix(&mut h, b"|");
    if let Some(s) = stage {
        mix(&mut h, s.id.as_bytes());
        mix(&mut h, s.gameplay_fingerprint_sha256.as_bytes());
    }
    mix(&mut h, b"|");
    if let Some(a) = p1_assist {
        mix(&mut h, a.assist.id.as_bytes());
        mix(&mut h, a.assist.gameplay_fingerprint_sha256.as_bytes());
    }
    mix(&mut h, b"|");
    if let Some(a) = p2_assist {
        mix(&mut h, a.assist.id.as_bytes());
        mix(&mut h, a.assist.gameplay_fingerprint_sha256.as_bytes());
    }
    h
}

/// Compute a deterministic 64-bit asset compatibility fingerprint for rollback & future P2P negotiation.
pub fn compute_match_asset_fingerprint(
    p1: Option<&LoadedCharacterAssets>,
    p2: Option<&LoadedCharacterAssets>,
    stage: Option<&StageDef>,
    p1_assist: Option<&LoadedAssistAssets>,
    p2_assist: Option<&LoadedAssistAssets>,
) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    };
    if let Some(c) = p1 {
        mix(c.character.id.as_bytes());
        mix(c.character.gameplay_fingerprint_sha256.as_bytes());
        for st in &c.character.internal_stances {
            mix(&st.root_frame.to_le_bytes());
            mix(st.gameplay_fingerprint_sha256.as_bytes());
        }
    }
    mix(b"|");
    if let Some(c) = p2 {
        mix(c.character.id.as_bytes());
        mix(c.character.gameplay_fingerprint_sha256.as_bytes());
        for st in &c.character.internal_stances {
            mix(&st.root_frame.to_le_bytes());
            mix(st.gameplay_fingerprint_sha256.as_bytes());
        }
    }
    mix(b"|");
    if let Some(s) = stage {
        mix(s.id.as_bytes());
        mix(s.gameplay_fingerprint_sha256.as_bytes());
    }
    mix(b"|");
    if let Some(a) = p1_assist {
        mix(a.assist.id.as_bytes());
        mix(a.assist.gameplay_fingerprint_sha256.as_bytes());
    }
    mix(b"|");
    if let Some(a) = p2_assist {
        mix(a.assist.id.as_bytes());
        mix(a.assist.gameplay_fingerprint_sha256.as_bytes());
    }
    h
}

impl MatchSimState {
    pub fn new_match(p1_variant: usize, p2_variant: usize) -> Self {
        Self::new_match_configured(
            p1_variant,
            p2_variant,
            StageSimConfig::default_sandbox(),
            None,
            None,
            &[],
            &[],
        )
    }

    pub fn new_match_configured(
        p1_variant: usize,
        p2_variant: usize,
        stage: StageSimConfig,
        p1_assist_index: Option<usize>,
        p2_assist_index: Option<usize>,
        variants: &[LoadedCharacterAssets],
        assists: &[LoadedAssistAssets],
    ) -> Self {
        let p1_aid = p1_assist_index.and_then(|i| assists.get(i).map(|a| a.assist.id.clone()));
        let p2_aid = p2_assist_index.and_then(|i| assists.get(i).map(|a| a.assist.id.clone()));
        let p1_x = stage.p1_spawn_x_fp;
        let p1_y = stage.p1_spawn_y_fp;
        let p2_x = stage.p2_spawn_x_fp;
        let p2_y = stage.p2_spawn_y_fp;
        let fp = compute_match_asset_fingerprint_with_closures(
            p1_variant,
            p2_variant,
            variants,
            None,
            p1_assist_index.and_then(|i| assists.get(i)),
            p2_assist_index.and_then(|i| assists.get(i)),
        );
        let mut f1 =
            FighterSimState::new_at(0, p1_variant, p1_assist_index, p1_aid, p1_x, p1_y, true);
        if let Some(v) = variants.get(p1_variant) {
            f1.variant_id_hash = stable_character_id_hash(&v.character.id);
        }
        let mut f2 =
            FighterSimState::new_at(1, p2_variant, p2_assist_index, p2_aid, p2_x, p2_y, false);
        if let Some(v) = variants.get(p2_variant) {
            f2.variant_id_hash = stable_character_id_hash(&v.character.id);
        }
        Self {
            version: MATCH_STATE_VERSION,
            tick: 0,
            phase: MatchPhase::Fighting,
            round_timer_secs: DEFAULT_ROUND_TIME_SECS,
            timer_anim_counter: 0,
            next_entity_id: 1,
            freeze_owner: None,
            freeze_face_id: None,
            slow_down_ticks: 0,
            slow_down_rate_fp: 0,
            stage,
            asset_fingerprint: fp,
            fighters: [f1, f2],
            projectiles: Vec::new(),
            assists: Vec::new(),
            tick_audio_events: Vec::new(),
            next_audio_seq: 0,
        }
    }

    pub fn restore_checked(
        &mut self,
        snap: Self,
        expected_fingerprint: Option<u64>,
    ) -> Result<(), MatchStateError> {
        if snap.version != MATCH_STATE_VERSION {
            return Err(MatchStateError::VersionMismatch {
                found: snap.version,
                expected: MATCH_STATE_VERSION,
            });
        }
        if let Some(exp) = expected_fingerprint {
            if snap.asset_fingerprint != exp {
                return Err(MatchStateError::FingerprintMismatch {
                    found: snap.asset_fingerprint,
                    expected: exp,
                });
            }
        }
        *self = snap;
        Ok(())
    }

    pub fn snapshot(&self) -> Self {
        self.clone()
    }

    pub fn restore(&mut self, snap: Self) -> Result<(), MatchStateError> {
        if snap.version != MATCH_STATE_VERSION {
            return Err(MatchStateError::VersionMismatch {
                found: snap.version,
                expected: MATCH_STATE_VERSION,
            });
        }
        *self = snap;
        Ok(())
    }

    pub fn from_json_checked(raw: &str) -> Result<Self, MatchStateError> {
        let val: serde_json::Value =
            serde_json::from_str(raw).map_err(|e| MatchStateError::ParseError(e.to_string()))?;
        let ver =
            val.get("version").and_then(|v| v.as_u64()).ok_or_else(|| {
                MatchStateError::ParseError("missing snapshot version".to_string())
            })? as u32;
        if ver != MATCH_STATE_VERSION {
            return Err(MatchStateError::VersionMismatch {
                found: ver,
                expected: MATCH_STATE_VERSION,
            });
        }
        serde_json::from_value(val).map_err(|e| MatchStateError::ParseError(e.to_string()))
    }

    pub fn state_hash(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        let mut mix = |bytes: &[u8]| {
            for &b in bytes {
                h ^= b as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
        };
        mix(&self.version.to_le_bytes());
        mix(&self.tick.to_le_bytes());
        mix(&self.round_timer_secs.to_le_bytes());
        mix(&[self.timer_anim_counter]);
        mix(&self.next_entity_id.to_le_bytes());
        mix(&self.asset_fingerprint.to_le_bytes());
        mix(self.stage.stage_id.as_bytes());
        mix(&self.stage.left_fp.to_le_bytes());
        mix(&self.stage.right_fp.to_le_bytes());
        mix(&self.stage.player_bottom_fp.to_le_bytes());
        match self.freeze_owner {
            None => mix(&[255]),
            Some(id) => mix(&[id]),
        }
        mix(&self.slow_down_ticks.to_le_bytes());
        mix(&self.slow_down_rate_fp.to_le_bytes());
        match self.phase {
            MatchPhase::Fighting => mix(&[0]),
            MatchPhase::RoundOver { winner: None } => mix(&[1, 255]),
            MatchPhase::RoundOver { winner: Some(w) } => mix(&[1, w as u8]),
        }
        for f in &self.fighters {
            mix(&[f.id, f.state as u8]);
            mix(&f.variant_id_hash.to_le_bytes());
            mix(&f.hp.to_le_bytes());
            mix(&f.energy_fp.to_le_bytes());
            mix(&[f.energy_overload as u8, f.energy_add_gap]);
            mix(&f.qi.to_le_bytes());
            mix(&f.fzqi_fp.to_le_bytes());
            mix(&f.buff_attack_bonus_pct.to_le_bytes());
            mix(&f.buff_attack_ticks_left.to_le_bytes());
            mix(&f.buff_defense_bonus_pct.to_le_bytes());
            mix(&f.buff_defense_ticks_left.to_le_bytes());
            mix(&f.hp_frac_fp.to_le_bytes());
            mix(&f.speed_buff_delta_fp.to_le_bytes());
            mix(&f.speed_buff_ticks_left.to_le_bytes());
            mix(&[f.speed_buff_active as u8]);
            match f.current_floor_idx {
                None => mix(&[255]),
                Some(idx) => mix(&[idx as u8]),
            }
            mix(&f.x_fp.to_le_bytes());
            mix(&f.y_fp.to_le_bytes());
            mix(&f.vx_fp.to_le_bytes());
            mix(&f.vy_fp.to_le_bytes());
            mix(&f.damping_x_fp.to_le_bytes());
            mix(&f.damping_y_fp.to_le_bytes());
            mix(&f.g_fp.to_le_bytes());
            mix(&[
                f.is_apply_g as u8,
                f.is_in_air as u8,
                f.is_touch_floor as u8,
                f.is_touch_bottom as u8,
                f.is_allow_be_hit as u8,
                f.is_defense_hitting as u8,
                f.is_steel_body as u8,
                f.is_super_steel_body as u8,
                f.is_cross as u8,
                f.facing_right as u8,
                f.jump_times_left,
                f.air_hit_times_left,
                f.jump_delay_frames,
                f.be_hit_gap,
                f.hurt_fly_state,
            ]);
            mix(&f.hurt_hold_frames.to_le_bytes());
            mix(&f.defense_hold_frames.to_le_bytes());
            mix(&f.hurt_fly_frame.to_le_bytes());
            mix(&f.hurt_down_frame.to_le_bytes());
            let mix_opt_str = |m: &mut dyn FnMut(&[u8]), s: &Option<String>| match s {
                None => m(&[0]),
                Some(v) => {
                    m(&[1]);
                    m(&(v.len() as u32).to_le_bytes());
                    m(v.as_bytes());
                }
            };
            mix_opt_str(&mut mix, &f.active_skill_id);
            mix_opt_str(&mut mix, &f.last_hurt_hit_id);
            mix_opt_str(&mut mix, &f.last_defense_hit_id);
            mix_opt_str(&mut mix, &f.hit_target_checker);
            mix_opt_str(&mut mix, &f.hit_target_action);
            mix_opt_str(&mut mix, &f.touch_floor_action);
            mix_opt_str(&mut mix, &f.hurt_action);
            mix_opt_str(&mut mix, &f.cancel_windows.attack);
            mix_opt_str(&mut mix, &f.cancel_windows.skill1);
            mix_opt_str(&mut mix, &f.cancel_windows.skill2);
            mix_opt_str(&mut mix, &f.cancel_windows.catch1);
            mix_opt_str(&mut mix, &f.cancel_windows.catch2);
            mix_opt_str(&mut mix, &f.cancel_windows.bisha);
            mix_opt_str(&mut mix, &f.cancel_windows.bisha_up);
            mix_opt_str(&mut mix, &f.cancel_windows.bisha_super);
            match &f.cancel_windows.bisha_air {
                None => mix(&[0]),
                Some((lbl, qi)) => {
                    mix(&[1]);
                    mix(&(lbl.len() as u32).to_le_bytes());
                    mix(lbl.as_bytes());
                    mix(&qi.to_le_bytes());
                }
            }
            mix_opt_str(&mut mix, &f.cancel_windows.attack_air);
            mix_opt_str(&mut mix, &f.cancel_windows.skill_air);
            mix(&(f.hit_vo_overrides.len() as u32).to_le_bytes());
            for (k, ov) in &f.hit_vo_overrides {
                mix(&(k.len() as u32).to_le_bytes());
                mix(k.as_bytes());
                mix(&[
                    ov.power.is_some() as u8,
                    ov.hit_type.is_some() as u8,
                    ov.hit_x_fp.is_some() as u8,
                    ov.hit_y_fp.is_some() as u8,
                    ov.hurt_time.is_some() as u8,
                    ov.hurt_type.is_some() as u8,
                    ov.is_break_def.is_some() as u8,
                ]);
                for v in [
                    ov.power,
                    ov.hit_type,
                    ov.hit_x_fp,
                    ov.hit_y_fp,
                    ov.hurt_time,
                    ov.hurt_type,
                ]
                .into_iter()
                .flatten()
                {
                    mix(&v.to_le_bytes());
                }
                if let Some(bd) = ov.is_break_def {
                    mix(&[bd as u8]);
                }
            }
            mix(&(f.timeline_vars.len() as u32).to_le_bytes());
            for (k, v) in &f.timeline_vars {
                mix(&(k.len() as u32).to_le_bytes());
                mix(k.as_bytes());
                mix(&v.to_le_bytes());
            }
            mix(&(f.attacker_aliases.len() as u32).to_le_bytes());
            for (k, eid) in &f.attacker_aliases {
                mix(&(k.len() as u32).to_le_bytes());
                mix(k.as_bytes());
                mix(&eid.to_le_bytes());
            }
            match &f.move_target {
                None => mix(&[0]),
                Some(mt) => {
                    mix(&[
                        1,
                        mt.target_idx,
                        mt.has_speed as u8,
                        mt.prev_target_apply_g as u8,
                    ]);
                    mix_opt_str(&mut mix, &mt.follow_mc);
                    mix(&mt.x_fp.unwrap_or(i32::MIN).to_le_bytes());
                    mix(&mt.y_fp.unwrap_or(i32::MIN).to_le_bytes());
                    mix(&mt.speed_x_fp.to_le_bytes());
                    mix(&mt.speed_y_fp.to_le_bytes());
                }
            }
            mix(&[
                f.touch_floor_break_act as u8,
                f.cancel_windows.zhao1 as u8,
                f.cancel_windows.zhao2 as u8,
                f.cancel_windows.zhao3 as u8,
                f.cancel_windows.dash as u8,
                f.cancel_windows.jump as u8,
                f.cancel_windows.air_move as u8,
                f.cancel_windows.defense as u8,
                f.cancel_windows.move_cancel as u8,
                f.stance_be_hit as u8,
            ]);
            mix(&f.active_stance_frame.to_le_bytes());
            mix(&(f.anim.clip_index as u64).to_le_bytes());
            mix(&(f.anim.frame_cursor as u64).to_le_bytes());
            mix(&f.anim.tick_in_frame.to_le_bytes());
            mix(&f.anim.elapsed_ticks.to_le_bytes());
            mix(&[
                f.anim.playing as u8,
                f.anim.pending_enter_frame0 as u8,
                f.anim.pending_stopped_entry as u8,
            ]);
            mix(&(f.nested_children.len() as u32).to_le_bytes());
            for nc in &f.nested_children {
                mix(&nc.sprite_id.to_le_bytes());
                mix(&nc.frame.to_le_bytes());
                mix(&[nc.tick_in_frame, nc.stopped as u8]);
            }
        }
        mix(&(self.projectiles.len() as u32).to_le_bytes());
        for p in &self.projectiles {
            mix(&p.entity_id.to_le_bytes());
            mix(&[
                p.owner_fighter_id,
                p.kind as u8,
                p.facing_right as u8,
                p.hit_able as u8,
                p.is_hit as u8,
                p.timed_out as u8,
                p.anim_tick,
            ]);
            mix(&p.sprite_id.to_le_bytes());
            mix(&p.x_fp.to_le_bytes());
            mix(&p.y_fp.to_le_bytes());
            mix(&p.vx_fp.to_le_bytes());
            mix(&p.vy_fp.to_le_bytes());
            mix(&p.hp.to_le_bytes());
            mix(&p.hits_left.to_le_bytes());
            mix(&p.hold_ticks_left.to_le_bytes());
            mix(&p.anim_frame.to_le_bytes());
            mix(&[
                p.follow_target_x as u8,
                p.follow_target_y as u8,
                p.playing as u8,
                p.allow_cross_x as u8,
                p.allow_cross_bottom as u8,
            ]);
            mix(&p.owner_stance_frame.to_le_bytes());
            mix(&[p.is_touch_floor as u8]);
            let mix_opt_str = |m: &mut dyn FnMut(&[u8]), s: &Option<String>| match s {
                None => m(&[0]),
                Some(v) => {
                    m(&[1]);
                    m(&(v.len() as u32).to_le_bytes());
                    m(v.as_bytes());
                }
            };
            mix_opt_str(&mut mix, &p.hit_target_checker);
            mix_opt_str(&mut mix, &p.hit_target_action);
            match p.owner_assist_index {
                None => mix(&[0]),
                Some(ai) => {
                    mix(&[1]);
                    mix(&(ai as u32).to_le_bytes());
                }
            }
            mix_opt_str(&mut mix, &p.touch_floor_action);
        }
        mix(&(self.assists.len() as u32).to_le_bytes());
        for a in &self.assists {
            mix(&a.entity_id.to_le_bytes());
            mix(&[
                a.owner_fighter_id,
                a.facing_right as u8,
                a.is_apply_g as u8,
                a.is_in_air as u8,
                a.is_attacking as u8,
                a.anim_tick,
            ]);
            mix(&a.x_fp.to_le_bytes());
            mix(&a.y_fp.to_le_bytes());
            mix(&a.vx_fp.to_le_bytes());
            mix(&a.vy_fp.to_le_bytes());
            mix(&a.anim_frame.to_le_bytes());
            let mix_opt_str = |m: &mut dyn FnMut(&[u8]), s: &Option<String>| match s {
                None => m(&[0]),
                Some(v) => {
                    m(&[1]);
                    m(&(v.len() as u32).to_le_bytes());
                    m(v.as_bytes());
                }
            };
            mix_opt_str(&mut mix, &a.hit_target_checker);
            mix_opt_str(&mut mix, &a.hit_target_action);
            mix(&(a.hit_records.len() as u32).to_le_bytes());
            for rec in &a.hit_records {
                mix(&[rec.target_fighter_id, rec.guarded as u8]);
                mix(&(rec.hit_vo_id.len() as u32).to_le_bytes());
                mix(rec.hit_vo_id.as_bytes());
            }
        }
        h
    }

    fn emit_audio(
        &mut self,
        fighter_id: u8,
        kind: AudioCueKind,
        swf_sound_id: Option<u32>,
        sound_key: impl Into<String>,
    ) {
        let seq = self.next_audio_seq;
        self.next_audio_seq = self.next_audio_seq.saturating_add(1);
        self.tick_audio_events.push(AudioCueEvent {
            tick: self.tick,
            seq,
            fighter_id,
            kind,
            swf_sound_id,
            sound_key: sound_key.into(),
        });
    }

    /// Advance 1 deterministic 60 Hz match tick without assist assets loaded.
    pub fn step(
        &mut self,
        inputs: [FighterInput; 2],
        variants: &[LoadedCharacterAssets],
    ) -> [AnimationStepOutput; 2] {
        self.step_with_assists(inputs, variants, &[])
    }

    /// Activate deterministic `EffectCtrl.I.slowDown(rate_fp, duration_ms)`.
    /// Mirrors `EffectCtrl.as:949-966`: ignores requests weaker than active `slowRate`.
    pub fn trigger_slow_down(&mut self, rate_fp: i32, duration_ms: u32) {
        if self.slow_down_ticks > 0 && self.slow_down_rate_fp > rate_fp {
            return;
        }
        let ticks =
            ((duration_ms as u64 * SIMULATION_HZ as u64) / 1000).min(u16::MAX as u64) as u16;
        if ticks > 0 && rate_fp > FP_SCALE {
            self.slow_down_rate_fp = rate_fp;
            self.slow_down_ticks = ticks;
        }
    }

    /// Active physics integration multiplier (`SPEED_PLUS_FP = 128` normally; `128 / 1.5 = 85` during slowDown).
    pub fn speed_plus_fp(&self) -> i32 {
        if self.slow_down_ticks > 0 && self.slow_down_rate_fp > FP_SCALE {
            ((SPEED_PLUS_FP as i64 * FP_SCALE as i64) / self.slow_down_rate_fp as i64) as i32
        } else {
            SPEED_PLUS_FP
        }
    }

    /// Active 60 Hz ticks per 30 FPS animation step (`2` normally; `ceil(60 / (30 / 1.5)) = 3` during `slowDown(1.5)`).
    pub fn anim_ticks_per_frame(&self) -> u8 {
        if self.slow_down_ticks > 0 && self.slow_down_rate_fp > FP_SCALE {
            ((2 * self.slow_down_rate_fp + FP_SCALE - 1) / FP_SCALE).clamp(2, 10) as u8
        } else {
            2
        }
    }

    /// Advance 1 deterministic 60 Hz match tick with loaded character and assist registries.
    pub fn step_with_assists(
        &mut self,
        inputs: [FighterInput; 2],
        variants: &[LoadedCharacterAssets],
        assists: &[LoadedAssistAssets],
    ) -> [AnimationStepOutput; 2] {
        self.tick_audio_events.clear();
        self.next_audio_seq = 0;
        let mut outputs = [
            AnimationStepOutput::default(),
            AnimationStepOutput::default(),
        ];

        if self.phase != MatchPhase::Fighting {
            self.tick += 1;
            return outputs;
        }

        // Tick down active buffs cleanly
        for f in &mut self.fighters {
            if f.buff_attack_ticks_left > 0 {
                f.buff_attack_ticks_left -= 1;
                if f.buff_attack_ticks_left == 0 {
                    f.buff_attack_bonus_pct = 0;
                }
            }
            if f.buff_defense_ticks_left > 0 {
                f.buff_defense_ticks_left -= 1;
                if f.buff_defense_ticks_left == 0 {
                    f.buff_defense_bonus_pct = 0;
                }
            }
        }

        // During `EffectCtrl.bisha` freeze-frame, only the caster advances
        let active_indices: [Option<usize>; 2] = match self.freeze_owner {
            Some(owner) => [Some((owner as usize).min(1)), None],
            None => [Some(0), Some(1)],
        };

        let speed_plus_fp = self.speed_plus_fp();
        let anim_cadence = self.anim_ticks_per_frame();

        // 1. Physics & state logic in fixed fighter order
        for opt_idx in active_indices {
            let Some(idx) = opt_idx else { continue };
            // Check assist summon first (`FighterEventCtrl.addAssister`): key held
            // (`GameInputer.special(type, 0)`), `actionState` NORMAL (0) or DEFENCE_ING (20).
            if self.freeze_owner.is_none()
                && (inputs[idx].assist_held || inputs[idx].assist_just_pressed)
                && matches!(
                    self.fighters[idx].state,
                    CharacterMoveState::Idle
                        | CharacterMoveState::Walking
                        | CharacterMoveState::Defending
                )
                && self.fighters[idx].fzqi_fp >= DEFAULT_FZQI_MAX_FP
            {
                if let Some(a_idx) = self.fighters[idx].assist_index {
                    if assists.get(a_idx).is_some() {
                        self.spawn_assist_entity(idx, a_idx, assists);
                    }
                }
            }

            let opp_idx = 1 - idx;
            let can_catch =
                check_allow_catch(&self.fighters[idx], &self.fighters[opp_idx], variants);
            let v_idx = self.fighters[idx].variant_index;
            let Some(assets) = variants.get(v_idx) else {
                continue;
            };
            let prev_state = self.fighters[idx].state;
            let wankai_clip_label = if inputs[idx].up {
                "万解W"
            } else if inputs[idx].down {
                "万解S"
            } else {
                "万解"
            };
            let can_wankai = assets.character.transformations.iter().any(|t| {
                t.clip_label == wankai_clip_label
                    && t.target_character_id
                        .as_deref()
                        .is_some_and(|tid| variants.iter().any(|v| v.character.id == tid))
            });
            let stance = self.fighters[idx].active_stance_frame;
            let active_clips = assets.active_clips(stance);
            let active_movement = assets.active_movement(stance);
            let prev_mt_physics = self.fighters[idx].move_target.clone();
            step_fighter_physics_and_logic(
                &mut self.fighters[idx],
                inputs[idx],
                active_movement,
                active_clips,
                &self.stage,
                can_wankai,
                can_catch,
                speed_plus_fp,
            );
            if let (Some(mt), None) = (prev_mt_physics, &self.fighters[idx].move_target) {
                let target_idx = (mt.target_idx as usize).min(1);
                self.fighters[target_idx].is_apply_g = mt.prev_target_apply_g;
            }
            if prev_state != CharacterMoveState::Landing
                && self.fighters[idx].state == CharacterMoveState::Landing
            {
                self.emit_audio(idx as u8, AudioCueKind::Footstep, None, "sfx:step_land");
            }
        }

        // 2. Animation step (every 2 ticks = 30 FPS) + events + nested children + audio cues
        for opt_idx in active_indices {
            let Some(idx) = opt_idx else { continue };
            let opp_idx = 1 - idx;
            let v_idx = self.fighters[idx].variant_index;
            let Some(assets) = variants.get(v_idx) else {
                continue;
            };
            let stance = self.fighters[idx].active_stance_frame;
            let active_clips = assets.active_clips(stance);
            let active_movement = assets.active_movement(stance);
            let prev_source_frame = self.fighters[idx].anim.current_source_frame(active_clips);
            let anim = &mut self.fighters[idx].anim;
            let stopped_entry = !anim.playing
                && !anim.finished
                && anim.pending_stopped_entry
                && assets.active_stance(stance).is_none()
                && prev_source_frame
                    .is_some_and(|sf| assets.animations.stopped_entry_frames.contains(&sf));
            anim.pending_stopped_entry = false;
            let mut out = self.fighters[idx]
                .anim
                .step_60hz_tick_with_cadence(active_clips, anim_cadence);
            if let Some(frame) = prev_source_frame.filter(|_| stopped_entry) {
                out.entered_source_frame = Some(frame);
                out.triggered_events = crate::animation::collect_frame_events(
                    &active_clips[self.fighters[idx].anim.clip_index],
                    frame,
                );
            }
            let is_animate_tick = self.fighters[idx].anim.tick_in_frame == 0;

            if is_animate_tick {
                let prev_mt_timers = self.fighters[idx].move_target.clone();
                self.fighters[idx].tick_animate_timers(active_movement, active_clips);
                if let (Some(mt), None) = (prev_mt_timers, &self.fighters[idx].move_target) {
                    let target_idx = (mt.target_idx as usize).min(1);
                    self.fighters[target_idx].is_apply_g = mt.prev_target_apply_g;
                }
                if matches!(
                    self.fighters[idx].state,
                    CharacterMoveState::JumpStartup | CharacterMoveState::Ascending
                ) {
                    self.fighters[idx].render_jump_animate(active_movement, active_clips);
                }

                // `setHitTarget` proximity transition (e.g., `zh20atm -> 招21`, `zh10atm -> 招13`, `tz0atm -> 跳招3`, `sbs0ckm -> 上必杀2`, `bs0ckm -> 必杀2`)
                if !self.fighters[idx].state.is_hurting()
                    && self.fighters[idx].state != CharacterMoveState::Dead
                    && self.fighters[idx].hit_target_checker.is_some()
                {
                    if let (Some(checker), Some(target_clip)) = (
                        self.fighters[idx].hit_target_checker.clone(),
                        self.fighters[idx].hit_target_action.clone(),
                    ) {
                        if check_hit_target_sensor(
                            &self.fighters[idx],
                            &self.fighters[opp_idx],
                            &checker,
                            variants,
                        ) {
                            Self::clear_move_target_for_fighter(&mut self.fighters, idx);
                            self.fighters[idx].reset_transient_action_slots();
                            self.fighters[idx].vx_fp = 0;
                            self.fighters[idx].vy_fp = 0;
                            self.fighters[idx].damping_x_fp = 0;
                            self.fighters[idx].damping_y_fp = 0;
                            self.fighters[idx].is_apply_g = true;
                            if let Some(clip_idx) = find_clip(active_clips, &target_clip) {
                                self.fighters[idx].anim.go_frame(clip_idx, true, true);
                            }
                        }
                    }
                }
            }

            let events = std::mem::take(&mut out.triggered_events);
            for ev in &events {
                let prev_mt_ev = self.fighters[idx].move_target.clone();
                self.apply_timeline_event(idx, ev, variants);
                if let (Some(mt), None) = (prev_mt_ev, &self.fighters[idx].move_target) {
                    let target_idx = (mt.target_idx as usize).min(1);
                    self.fighters[target_idx].is_apply_g = mt.prev_target_apply_g;
                }
            }
            out.triggered_events = events;
            self.render_move_target_for_fighter(idx, variants, speed_plus_fp);

            let new_assets = &variants[self.fighters[idx].variant_index];
            let new_stance = self.fighters[idx].active_stance_frame;
            let new_clips = new_assets.active_clips(new_stance);
            let cur_sf = self.fighters[idx].anim.current_source_frame(new_clips);
            if let Some(sf) = cur_sf {
                if Some(sf) != prev_source_frame
                    || (is_animate_tick && self.fighters[idx].anim.elapsed_ticks <= 2)
                {
                    for cue in &new_assets.active_sound_cues(new_stance).timeline_cues {
                        if cue.frame == sf && !cue.stop {
                            self.emit_audio(
                                idx as u8,
                                AudioCueKind::StartSound,
                                Some(cue.swf_sound_id),
                                format!("swf:{}:{}", new_assets.character.id, cue.swf_sound_id),
                            );
                        }
                    }
                }
                if is_animate_tick && new_assets.active_stance(new_stance).is_none() {
                    sync_and_advance_nested_children(
                        &mut self.fighters[idx].nested_children,
                        sf,
                        &new_assets.nested_animations.children,
                    );
                }
            }
            outputs[idx] = out;
        }

        // 3. Assists, projectiles, attackers & animated collision / timer cadence (`GameCtrl.as:636-665, 818-839`)
        if !assists.is_empty() && !self.assists.is_empty() {
            self.step_assists(variants, assists, speed_plus_fp, anim_cadence);
        }
        if self.freeze_owner.is_none() {
            self.step_projectiles(variants, assists, speed_plus_fp, anim_cadence);
            let tick_mod = anim_cadence as u64;
            if self.tick % tick_mod == (tick_mod - 1) {
                self.resolve_projectile_vs_projectile();
                self.resolve_combat_hits(variants, assists);
                self.update_round_timer();
            }
            self.projectiles.retain(|p| !p.remove_requested);
            for f in &mut self.fighters {
                f.attacker_aliases.retain(|_, eid| {
                    self.projectiles
                        .iter()
                        .any(|p| p.entity_id == *eid && !p.remove_requested)
                });
            }
        }
        self.check_ko(variants);
        self.assists.retain(|a| !a.remove_requested);
        if self.slow_down_ticks > 0 {
            self.slow_down_ticks -= 1;
            if self.slow_down_ticks == 0 {
                self.slow_down_rate_fp = 0;
            }
        }

        self.tick += 1;
        outputs
    }

    fn resolve_attacker_projectiles<'a>(
        p: &SkillEntityState,
        variants: &'a [LoadedCharacterAssets],
        assists: &'a [LoadedAssistAssets],
    ) -> Option<(&'a ProjectilesFile, &'a [SkillDef])> {
        if let Some(a_idx) = p.owner_assist_index {
            assists
                .get(a_idx)
                .map(|a| (&a.projectiles, a.assist.skills.as_slice()))
        } else {
            variants.get(p.owner_variant_index).map(|v| {
                (
                    v.active_projectiles(p.owner_stance_frame),
                    v.active_skills(p.owner_stance_frame),
                )
            })
        }
    }

    fn step_projectiles(
        &mut self,
        variants: &[LoadedCharacterAssets],
        assists: &[LoadedAssistAssets],
        speed_plus_fp: i32,
        anim_ticks: u8,
    ) {
        let anim_mod = anim_ticks.max(1);
        let mut hit_sfx_ids: Vec<u8> = Vec::new();
        let wall_left = self.stage.wall_left_fp() - 120 * FP_SCALE;
        let wall_right = self.stage.wall_right_fp() + 120 * FP_SCALE;
        let stage_wall_l = self.stage.wall_left_fp();
        let stage_wall_r = self.stage.wall_right_fp();
        let bottom_y = self.stage.player_bottom_fp;
        let fighter_positions = [
            (self.fighters[0].x_fp, self.fighters[0].y_fp),
            (self.fighters[1].x_fp, self.fighters[1].y_fp),
        ];
        let fighter_hurtboxes = [
            resolve_fighter_hurtboxes(&self.fighters[0], variants),
            resolve_fighter_hurtboxes(&self.fighters[1], variants),
        ];

        for p_idx in 0..self.projectiles.len() {
            if self.projectiles[p_idx].remove_requested {
                continue;
            }
            if self.projectiles[p_idx].hit_cooldown > 0 {
                self.projectiles[p_idx].hit_cooldown -= 1;
            }

            if self.projectiles[p_idx].kind == SkillEntityKind::Attacker {
                // `FighterAttacker` (`addAttacker`) physics + target following + 30 FPS timeline actions
                let (should_eval_events, cur_anim_frame, cur_playing);
                {
                    let p = &mut self.projectiles[p_idx];
                    let tgt_idx = 1 - (p.owner_fighter_id as usize).min(1);
                    let (tgt_x, tgt_y) = fighter_positions[tgt_idx];
                    let dir = if p.facing_right { 1 } else { -1 };
                    if p.follow_target_x {
                        p.x_fp = tgt_x + p.spawn_offset_x_fp * dir;
                    }
                    if p.follow_target_y {
                        p.y_fp = tgt_y + p.spawn_offset_y_fp;
                    }
                    if p.is_apply_g {
                        if p.vy_fp < 0 {
                            p.g_fp = 0;
                        } else {
                            if p.g_fp < G_MAX_FP {
                                p.g_fp = (p.g_fp + G_ADD_TICK_FP).min(G_MAX_FP);
                            }
                            p.y_fp += fp_mul(p.g_fp, speed_plus_fp);
                        }
                    }
                    if p.vx_fp != 0 {
                        p.x_fp += fp_mul(p.vx_fp, speed_plus_fp);
                        if p.damping_x_fp > 0 {
                            p.vx_fp = num_wake(p.vx_fp, p.damping_x_fp);
                        }
                    }
                    if p.vy_fp != 0 {
                        p.y_fp += fp_mul(p.vy_fp, speed_plus_fp);
                        if p.damping_y_fp > 0 {
                            p.vy_fp = num_wake(p.vy_fp, p.damping_y_fp);
                        }
                    }
                    if !p.allow_cross_x {
                        p.x_fp = p.x_fp.clamp(stage_wall_l, stage_wall_r);
                    }
                    if !p.allow_cross_bottom && p.y_fp >= bottom_y {
                        p.y_fp = bottom_y;
                        p.vy_fp = 0;
                        p.is_in_air = false;
                    } else {
                        p.is_in_air = p.y_fp < bottom_y;
                    }

                    if p.playing {
                        p.anim_tick = (p.anim_tick + 1) % anim_mod;
                    }
                    should_eval_events = p.playing && p.anim_tick == 0;
                    cur_anim_frame = p.anim_frame;
                    cur_playing = p.playing;
                }
                let (
                    owner_fighter_id,
                    owner_assist_index,
                    owner_variant_index,
                    owner_stance_frame,
                    attacker_id,
                    sprite_id,
                    mut jumped_label,
                );
                {
                    let p = &mut self.projectiles[p_idx];
                    owner_fighter_id = p.owner_fighter_id;
                    owner_assist_index = p.owner_assist_index;
                    owner_variant_index = p.owner_variant_index;
                    owner_stance_frame = p.owner_stance_frame;
                    attacker_id = p.projectile_id.clone();
                    sprite_id = p.sprite_id;
                    jumped_label = false;
                }

                if should_eval_events {
                    let owner_idx = (owner_fighter_id as usize).min(1);
                    let tgt_idx = 1 - owner_idx;
                    let (tgt_x, tgt_y) = fighter_positions[tgt_idx];
                    let resolved_att = Self::resolve_attacker_projectiles(
                        &self.projectiles[p_idx],
                        variants,
                        assists,
                    )
                    .and_then(|(projs, _)| projs.attacker(&attacker_id, sprite_id))
                    .cloned();
                    if let Some(att_def) = resolved_att {
                        for ev in &att_def.timeline_events {
                            if ev.frame != cur_anim_frame {
                                continue;
                            }
                            if let Some(cond) = &ev.condition {
                                if !eval_fighter_condition_full(
                                    &self.fighters,
                                    &self.projectiles,
                                    variants,
                                    owner_idx,
                                    cond,
                                    0,
                                ) {
                                    continue;
                                }
                            }
                            match ev.method.as_str() {
                                "move" => {
                                    let p = &mut self.projectiles[p_idx];
                                    let dir = if p.facing_right { 1 } else { -1 };
                                    let vx = ev
                                        .args
                                        .first()
                                        .and_then(|s| s.parse::<f64>().ok())
                                        .map(|v| (v * 256.0).round() as i32)
                                        .unwrap_or(0);
                                    let vy = ev
                                        .args
                                        .get(1)
                                        .and_then(|s| s.parse::<f64>().ok())
                                        .map(|v| (v * 256.0).round() as i32)
                                        .unwrap_or(0);
                                    p.vx_fp = vx * dir;
                                    p.vy_fp = vy;
                                    p.damping_x_fp = 0;
                                    p.damping_y_fp = 0;
                                }
                                "damping" => {
                                    let p = &mut self.projectiles[p_idx];
                                    p.damping_x_fp = ev
                                        .args
                                        .first()
                                        .and_then(|s| s.parse::<f64>().ok())
                                        .map(|v| (v * 256.0).round() as i32)
                                        .unwrap_or(0);
                                    p.damping_y_fp = ev
                                        .args
                                        .get(1)
                                        .and_then(|s| s.parse::<f64>().ok())
                                        .map(|v| (v * 256.0).round() as i32)
                                        .unwrap_or(0);
                                }
                                "endAct" => {
                                    self.projectiles[p_idx].hit_able = false;
                                }
                                "stopFollowTarget" => {
                                    let p = &mut self.projectiles[p_idx];
                                    p.follow_target_x = false;
                                    p.follow_target_y = false;
                                }
                                "moveToTarget" => {
                                    let p = &mut self.projectiles[p_idx];
                                    let dir = if p.facing_right { 1 } else { -1 };
                                    if let Some(ax) =
                                        ev.args.first().and_then(|s| s.parse::<f64>().ok())
                                    {
                                        p.x_fp = tgt_x + (ax * 256.0).round() as i32 * dir;
                                    }
                                    if let Some(ay) =
                                        ev.args.get(1).and_then(|s| s.parse::<f64>().ok())
                                    {
                                        p.y_fp = tgt_y + (ay * 256.0).round() as i32;
                                    }
                                }
                                "stop" => {
                                    self.projectiles[p_idx].playing = false;
                                }
                                "gotoAndPlay" => {
                                    if let Some(lbl) = ev.args.first() {
                                        if let Some(&target_f) = att_def.labels.get(lbl) {
                                            let p = &mut self.projectiles[p_idx];
                                            p.anim_frame = target_f;
                                            p.anim_tick = 0;
                                            p.playing = true;
                                            jumped_label = true;
                                        }
                                    }
                                }
                                "gotoAndStop" => {
                                    if let Some(lbl) = ev.args.first() {
                                        if let Some(&target_f) = att_def.labels.get(lbl) {
                                            let p = &mut self.projectiles[p_idx];
                                            p.anim_frame = target_f;
                                            p.anim_tick = 0;
                                            p.playing = false;
                                            jumped_label = true;
                                        }
                                    }
                                }
                                "setCrossMap" => {
                                    let enabled =
                                        ev.args.first().map(|s| s != "false").unwrap_or(true);
                                    let p = &mut self.projectiles[p_idx];
                                    p.allow_cross_x = enabled;
                                    p.allow_cross_bottom = enabled;
                                }
                                "setTargetApplyG" => {
                                    let apply =
                                        ev.args.first().map(|s| s != "false").unwrap_or(true);
                                    self.fighters[tgt_idx].is_apply_g = apply;
                                    if !apply {
                                        if let Some(mt) =
                                            self.fighters[owner_idx].move_target.as_mut()
                                        {
                                            mt.prev_target_apply_g = false;
                                        }
                                    } else {
                                        self.fighters[tgt_idx].g_fp = G_ON_FLOOR_FP;
                                    }
                                }
                                "setTargetVelocity" => {
                                    let vx_fp = ev
                                        .args
                                        .first()
                                        .and_then(|s| s.parse::<f64>().ok())
                                        .map(|v| (v * 256.0).round() as i32)
                                        .unwrap_or(0);
                                    let vy_fp = ev
                                        .args
                                        .get(1)
                                        .and_then(|s| s.parse::<f64>().ok())
                                        .map(|v| (v * 256.0).round() as i32)
                                        .unwrap_or(0);
                                    let tgt = &mut self.fighters[tgt_idx];
                                    tgt.vx_fp = vx_fp;
                                    tgt.vy_fp = vy_fp;
                                    tgt.damping_x_fp = 0;
                                    tgt.damping_y_fp = 0;
                                }
                                "setTargetDamping" => {
                                    let dx_fp = ev
                                        .args
                                        .first()
                                        .and_then(|s| s.parse::<f64>().ok())
                                        .map(|v| (v * 256.0).round() as i32)
                                        .unwrap_or(0);
                                    let dy_fp = ev
                                        .args
                                        .get(1)
                                        .and_then(|s| s.parse::<f64>().ok())
                                        .map(|v| (v * 256.0).round() as i32)
                                        .unwrap_or(0);
                                    let tgt = &mut self.fighters[tgt_idx];
                                    tgt.damping_x_fp = dx_fp;
                                    tgt.damping_y_fp = dy_fp;
                                }
                                "setTouchFloor" => {
                                    if let Some(lbl) = ev.args.first() {
                                        let p = &mut self.projectiles[p_idx];
                                        p.is_touch_floor = false;
                                        p.touch_floor_action = Some(lbl.clone());
                                    }
                                }
                                "removeSelf" => {
                                    self.projectiles[p_idx].remove_requested = true;
                                }
                                "setHitTarget" => {
                                    if let (Some(checker), Some(action)) =
                                        (ev.args.first(), ev.args.get(1))
                                    {
                                        let p = &mut self.projectiles[p_idx];
                                        p.hit_target_checker = Some(checker.clone());
                                        p.hit_target_action = Some(action.clone());
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                if !jumped_label {
                    let p = &mut self.projectiles[p_idx];
                    if p.is_in_air {
                        p.is_touch_floor = false;
                    } else if !p.is_touch_floor {
                        p.is_touch_floor = true;
                        if let Some(lbl) = p.touch_floor_action.take() {
                            if let Some(att_def) =
                                Self::resolve_attacker_projectiles(p, variants, assists)
                                    .and_then(|(projs, _)| projs.attacker(&attacker_id, sprite_id))
                            {
                                if let Some(&target_f) = att_def.labels.get(&lbl) {
                                    p.anim_frame = target_f;
                                    p.anim_tick = 0;
                                    p.playing = true;
                                    jumped_label = true;
                                }
                            }
                        }
                    }
                }
                let p = &mut self.projectiles[p_idx];
                let tgt_idx = 1 - (p.owner_fighter_id as usize).min(1);
                let _ = owner_assist_index;
                let _ = owner_variant_index;
                let _ = owner_stance_frame;
                if !jumped_label {
                    if let (Some(checker), Some(action_lbl)) =
                        (p.hit_target_checker.clone(), p.hit_target_action.clone())
                    {
                        if let Some(att_def) = Self::resolve_attacker_projectiles(
                            p, variants, assists,
                        )
                        .and_then(|(projs, _)| projs.attacker(&p.projectile_id, p.sprite_id))
                        {
                            if check_attacker_hit_target_sensor(
                                p,
                                att_def,
                                &checker,
                                &fighter_hurtboxes[tgt_idx],
                            ) {
                                p.hit_target_checker = None;
                                p.hit_target_action = None;
                                if let Some(&target_f) = att_def.labels.get(&action_lbl) {
                                    p.anim_frame = target_f;
                                    p.anim_tick = 0;
                                    continue;
                                }
                            }
                        }
                    }
                }
                if !jumped_label && cur_playing && p.playing && p.anim_tick == 0 {
                    p.anim_frame += 1;
                    if p.anim_frame >= p.total_frames {
                        p.remove_requested = true;
                    }
                }
                continue;
            }

            let p = &mut self.projectiles[p_idx];

            if !p.is_hit && !p.timed_out {
                p.x_fp += fp_mul(p.vx_fp, speed_plus_fp);
                p.y_fp += fp_mul(p.vy_fp, speed_plus_fp);
                if p.ax_fp != 0 {
                    p.vx_fp =
                        (p.vx_fp + fp_mul(p.ax_fp, speed_plus_fp)).clamp(p.min_vx_fp, p.max_vx_fp);
                }
                if p.ay_fp != 0 {
                    p.vy_fp =
                        (p.vy_fp + fp_mul(p.ay_fp, speed_plus_fp)).clamp(p.min_vy_fp, p.max_vy_fp);
                }

                // Floor collision (`Bullet.isTouchBottomFloor`)
                if p.y_fp >= bottom_y {
                    p.y_fp = bottom_y;
                    p.is_hit = true;
                    p.hit_able = false;
                    p.anim_frame = p.hit_label_frame;
                    hit_sfx_ids.push(p.owner_fighter_id);
                } else if p.x_fp < wall_left || p.x_fp > wall_right {
                    p.remove_requested = true;
                    continue;
                }

                if p.hold_ticks_left > 0 {
                    p.hold_ticks_left -= 1;
                    if p.hold_ticks_left == 0 {
                        // `Bullet.as:388-390`: jump to `"timeout"` label if defined (e.g. Naruto `zh2atm`)
                        if let Some(tf) = p.timeout_label_frame {
                            p.timed_out = true;
                            p.hit_able = false;
                            p.vx_fp = 0;
                            p.vy_fp = 0;
                            p.anim_frame = tf;
                        } else {
                            p.remove_requested = true;
                        }
                        continue;
                    }
                }
            }

            // Animate MovieClip playback (`Bullet.renderAnimate` at GameCtrl animate cadence)
            p.anim_tick = (p.anim_tick + 1) % anim_mod;
            if p.anim_tick == 0 {
                p.anim_frame += 1;
                if !p.is_hit && !p.timed_out {
                    if let Some(loop_trig) = p.loop_trigger_frame {
                        if p.anim_frame >= loop_trig {
                            p.anim_frame = p.loop_start_frame;
                        }
                    } else if p.anim_frame >= p.total_frames {
                        p.remove_requested = true;
                    }
                } else if p.anim_frame >= p.total_frames {
                    p.remove_requested = true;
                }
            }
        }
        for owner_id in hit_sfx_ids {
            self.emit_audio(
                owner_id,
                AudioCueKind::ProjectileHit,
                None,
                "sfx:projectile_floor_hit",
            );
        }
    }

    fn spawn_assist_entity(
        &mut self,
        owner_idx: usize,
        assist_idx: usize,
        assists: &[LoadedAssistAssets],
    ) {
        let Some(def) = assists.get(assist_idx) else {
            return;
        };
        let entity_id = self.next_entity_id;
        self.next_entity_id = self.next_entity_id.saturating_add(1);
        let owner = &mut self.fighters[owner_idx];
        owner.fzqi_fp = 0;
        let dir = if owner.facing_right { 1 } else { -1 };
        // `FighterEventCtrl`: spawn behind owner (`owner.x - 30 * direct`)
        let x_fp = owner.x_fp - dir * 30 * FP_SCALE;
        let y_fp = owner.y_fp;
        let facing_right = owner.facing_right;

        self.assists.push(AssistEntityState {
            entity_id,
            owner_fighter_id: owner_idx as u8,
            assist_index: assist_idx,
            assist_id: def.assist.id.clone(),
            sprite_id: def.assist.sprite_id,
            facing_right,
            x_fp,
            y_fp,
            vx_fp: 0,
            vy_fp: 0,
            damping_x_fp: 0,
            damping_y_fp: 0,
            g_fp: 0,
            is_apply_g: true,
            is_in_air: false,
            is_attacking: true,
            anim_frame: 2, // `Assister.goFight()` calls `gotoAndPlay(2)`
            anim_tick: 0,
            total_frames: def.assist.total_frames,
            hit_cooldown: 0,
            remove_requested: false,
            follow_target_x: false,
            follow_target_y: false,
            spawn_offset_x_fp: 0,
            spawn_offset_y_fp: 0,
            hit_target_checker: None,
            hit_target_action: None,
            hit_records: Vec::new(),
        });
    }

    fn step_assists(
        &mut self,
        variants: &[LoadedCharacterAssets],
        assists: &[LoadedAssistAssets],
        speed_plus_fp: i32,
        anim_ticks: u8,
    ) {
        let anim_mod = anim_ticks.max(1);
        let mut pending_freeze: Option<(Option<u8>, Option<String>)> = None;
        let mut pending_buff: Option<(usize, i32, u16)> = None;
        let mut pending_def_buffs: Vec<(usize, i32, u16)> = Vec::new();
        let mut pending_speed_buffs: Vec<(usize, i32, u16)> = Vec::new();
        let mut pending_heals: Vec<(usize, i32)> = Vec::new();
        let mut pending_slow_down: Option<u32> = None;
        let mut pending_sounds: Vec<(u8, u32, String)> = Vec::new();
        struct PendingAssistSpawn {
            is_fire: bool,
            owner_fighter_id: u8,
            owner_variant_index: usize,
            assist_index: usize,
            x_fp: i32,
            y_fp: i32,
            facing_right: bool,
            child_id: String,
            source_frame: u32,
            params_json: String,
        }
        let mut pending_spawns: Vec<PendingAssistSpawn> = Vec::new();
        let stage = self.stage.clone();
        let opp_positions = [
            (self.fighters[0].x_fp, self.fighters[0].y_fp),
            (self.fighters[1].x_fp, self.fighters[1].y_fp),
        ];
        let fighter_variants = [
            self.fighters[0].variant_index,
            self.fighters[1].variant_index,
        ];
        let fighter_hurtboxes = [
            if self.fighters[0].state == CharacterMoveState::Dead {
                Vec::new()
            } else {
                resolve_fighter_hurtboxes(&self.fighters[0], variants)
            },
            if self.fighters[1].state == CharacterMoveState::Dead {
                Vec::new()
            } else {
                resolve_fighter_hurtboxes(&self.fighters[1], variants)
            },
        ];
        let freeze_owner = self.freeze_owner;

        for a in &mut self.assists {
            if a.remove_requested {
                continue;
            }
            if let Some(f_owner) = freeze_owner {
                if f_owner != a.owner_fighter_id {
                    continue;
                }
            }
            if a.hit_cooldown > 0 {
                a.hit_cooldown -= 1;
            }

            // 60 Hz assist physics & floor support
            if a.is_apply_g && a.y_fp < stage.player_bottom_fp {
                if a.vy_fp < 0 {
                    a.g_fp = 0;
                } else {
                    if a.g_fp < G_MAX_FP {
                        a.g_fp = (a.g_fp + G_ADD_TICK_FP).min(G_MAX_FP);
                    }
                    a.y_fp += fp_mul(a.g_fp, speed_plus_fp);
                }
            }
            if a.vx_fp != 0 {
                a.x_fp += fp_mul(a.vx_fp, speed_plus_fp);
                if a.damping_x_fp > 0 {
                    a.vx_fp = num_wake(a.vx_fp, a.damping_x_fp);
                }
            }
            if a.vy_fp != 0 {
                a.y_fp += fp_mul(a.vy_fp, speed_plus_fp);
                if a.damping_y_fp > 0 {
                    a.vy_fp = num_wake(a.vy_fp, a.damping_y_fp);
                }
            }
            if a.y_fp >= stage.player_bottom_fp {
                a.y_fp = stage.player_bottom_fp;
                a.vy_fp = 0;
                a.is_in_air = false;
            } else {
                a.is_in_air = true;
            }

            let opp_idx = 1 - (a.owner_fighter_id as usize).min(1);
            let (opp_x, opp_y) = opp_positions[opp_idx];
            let mut jumped = false;

            a.anim_tick = (a.anim_tick + 1) % anim_mod;
            if a.anim_tick == 0 {
                if let Some(def) = assists.get(a.assist_index) {
                    for cue in &def.assist.sound_cues {
                        if cue.frame == a.anim_frame && !cue.stop {
                            pending_sounds.push((
                                a.owner_fighter_id,
                                cue.swf_sound_id,
                                format!("assist:{}:{}", def.assist.id, cue.swf_sound_id),
                            ));
                        }
                    }
                    for ev in &def.assist.timeline_events {
                        if ev.frame != a.anim_frame {
                            continue;
                        }
                        let dir = if a.facing_right { 1 } else { -1 };
                        match ev.method.as_str() {
                            "moveToTarget" => {
                                if let Some(dx) =
                                    ev.args.first().and_then(|s| s.parse::<f64>().ok())
                                {
                                    a.x_fp = opp_x + ((dx * 256.0).round() as i32) * dir;
                                }
                                if let Some(dy) = ev.args.get(1).and_then(|s| s.parse::<f64>().ok())
                                {
                                    a.y_fp = opp_y + (dy * 256.0).round() as i32;
                                }
                                // `moveToTarget(x, y, setDirect = true)`: third arg `false` keeps facing
                                if ev.args.get(2).map(|s| s != "false").unwrap_or(true) {
                                    a.facing_right = a.x_fp < opp_x;
                                }
                            }
                            "setDirectToTarget" => {
                                a.facing_right = a.x_fp < opp_x;
                            }
                            "setApplyG" => {
                                a.is_apply_g =
                                    ev.args.first().map(|s| s != "false").unwrap_or(true);
                            }
                            "move" => {
                                let vx = ev
                                    .args
                                    .first()
                                    .and_then(|s| s.parse::<f64>().ok())
                                    .map(|v| (v * 256.0).round() as i32)
                                    .unwrap_or(0);
                                let vy = ev
                                    .args
                                    .get(1)
                                    .and_then(|s| s.parse::<f64>().ok())
                                    .map(|v| (v * 256.0).round() as i32)
                                    .unwrap_or(0);
                                a.vx_fp = vx * dir;
                                a.vy_fp = vy;
                            }
                            "damping" => {
                                a.damping_x_fp = ev
                                    .args
                                    .first()
                                    .and_then(|s| s.parse::<f64>().ok())
                                    .map(|v| (v * 256.0).round() as i32)
                                    .unwrap_or(0);
                                a.damping_y_fp = ev
                                    .args
                                    .get(1)
                                    .and_then(|s| s.parse::<f64>().ok())
                                    .map(|v| (v * 256.0).round() as i32)
                                    .unwrap_or(0);
                            }
                            "bisha" => {
                                pending_freeze =
                                    Some((Some(a.owner_fighter_id), Some(a.assist_id.clone())));
                            }
                            "endBisha" => {
                                pending_freeze = Some((None, None));
                            }
                            "endAct" => {
                                a.is_attacking = false;
                            }
                            "gotoAndPlay" => {
                                if let Some(target) = ev.args.first() {
                                    if let Some(target_f) = def.assist.resolve_frame_target(target)
                                    {
                                        if target_f >= a.total_frames {
                                            a.is_attacking = false;
                                            a.remove_requested = true;
                                        } else {
                                            a.anim_frame = target_f;
                                        }
                                        jumped = true;
                                        break;
                                    }
                                }
                            }
                            "setHitTarget" => {
                                if let (Some(checker), Some(action)) =
                                    (ev.args.first(), ev.args.get(1))
                                {
                                    a.hit_target_checker = Some(checker.clone());
                                    a.hit_target_action = Some(action.clone());
                                }
                            }
                            "justHit" => {
                                let hit_id = ev.args.first().map(String::as_str).unwrap_or("");
                                let check_def =
                                    ev.args.get(2).map(|s| s == "true").unwrap_or(false);
                                let defender = &self.fighters[opp_idx];
                                let hurt_ok = !hit_id.is_empty()
                                    && defender.last_hurt_hit_id.as_deref() == Some(hit_id)
                                    && a.hit_records.iter().any(|r| {
                                        r.target_fighter_id == defender.id
                                            && r.hit_vo_id == hit_id
                                            && !r.guarded
                                    });
                                let def_ok = check_def
                                    && !hit_id.is_empty()
                                    && defender.last_hurt_hit_id.is_none()
                                    && defender.last_defense_hit_id.as_deref() == Some(hit_id)
                                    && a.hit_records.iter().any(|r| {
                                        r.target_fighter_id == defender.id
                                            && r.hit_vo_id == hit_id
                                            && r.guarded
                                    });
                                if hurt_ok || def_ok {
                                    if let Some(target) = ev
                                        .args
                                        .get(1)
                                        .map(String::as_str)
                                        .filter(|t| !t.is_empty() && *t != "null")
                                    {
                                        if let Some(target_f) =
                                            def.assist.resolve_frame_target(target)
                                        {
                                            if target_f >= a.total_frames {
                                                a.is_attacking = false;
                                                a.remove_requested = true;
                                            } else {
                                                a.anim_frame = target_f;
                                            }
                                            jumped = true;
                                            break;
                                        }
                                    }
                                }
                            }
                            "addHp" => {
                                if let Some(amount_fp) = ev
                                    .args
                                    .first()
                                    .and_then(|s| s.parse::<f64>().ok())
                                    .map(|v| (v * FP_SCALE as f64).round() as i32)
                                {
                                    pending_heals
                                        .push(((a.owner_fighter_id as usize).min(1), amount_fp));
                                }
                            }
                            "attackUp" => {
                                let pct = ev
                                    .args
                                    .first()
                                    .and_then(|s| s.parse::<f64>().ok())
                                    .map(|v| (v * 100.0).round() as i32)
                                    .unwrap_or(30);
                                let secs = ev
                                    .args
                                    .get(1)
                                    .and_then(|s| s.parse::<f64>().ok())
                                    .map(|v| (v * 60.0).round() as u16)
                                    .unwrap_or(300);
                                pending_buff =
                                    Some(((a.owner_fighter_id as usize).min(1), pct, secs));
                            }
                            "defenseUp" => {
                                let pct = ev
                                    .args
                                    .first()
                                    .and_then(|s| s.parse::<f64>().ok())
                                    .map(|v| (v * 100.0).round() as i32)
                                    .unwrap_or(0);
                                let secs = ev
                                    .args
                                    .get(1)
                                    .and_then(|s| s.parse::<f64>().ok())
                                    .map(|v| (v * 60.0).round() as u16)
                                    .unwrap_or(300);
                                pending_def_buffs.push((
                                    (a.owner_fighter_id as usize).min(1),
                                    pct,
                                    secs,
                                ));
                            }
                            "speedUp" => {
                                let delta_fp = ev
                                    .args
                                    .first()
                                    .and_then(|s| s.parse::<f64>().ok())
                                    .map(|v| (v * FP_SCALE as f64).round() as i32)
                                    .unwrap_or(0);
                                let ticks = ev
                                    .args
                                    .get(1)
                                    .and_then(|s| s.parse::<f64>().ok())
                                    .map(|v| (v.max(0.0) * 60.0).round().clamp(1.0, 65535.0) as u16)
                                    .unwrap_or(300);
                                pending_speed_buffs.push((
                                    (a.owner_fighter_id as usize).min(1),
                                    delta_fp,
                                    ticks,
                                ));
                            }
                            "fire" => {
                                if let Some(proj_id) = ev.args.first().filter(|s| !s.is_empty()) {
                                    let owner_idx = (a.owner_fighter_id as usize).min(1);
                                    pending_spawns.push(PendingAssistSpawn {
                                        is_fire: true,
                                        owner_fighter_id: a.owner_fighter_id,
                                        owner_variant_index: fighter_variants[owner_idx],
                                        assist_index: a.assist_index,
                                        x_fp: a.x_fp,
                                        y_fp: a.y_fp,
                                        facing_right: a.facing_right,
                                        child_id: proj_id.clone(),
                                        source_frame: a.anim_frame,
                                        params_json: ev.args.get(1).cloned().unwrap_or_default(),
                                    });
                                }
                            }
                            "addAttacker" => {
                                if let Some(atk_id) = ev.args.first().filter(|s| !s.is_empty()) {
                                    let owner_idx = (a.owner_fighter_id as usize).min(1);
                                    pending_spawns.push(PendingAssistSpawn {
                                        is_fire: false,
                                        owner_fighter_id: a.owner_fighter_id,
                                        owner_variant_index: fighter_variants[owner_idx],
                                        assist_index: a.assist_index,
                                        x_fp: a.x_fp,
                                        y_fp: a.y_fp,
                                        facing_right: a.facing_right,
                                        child_id: atk_id.clone(),
                                        source_frame: a.anim_frame,
                                        params_json: ev.args.get(1).cloned().unwrap_or_default(),
                                    });
                                }
                            }
                            "finish" | "removeSelf" => {
                                a.is_attacking = false;
                                a.remove_requested = true;
                            }
                            "slowDown" => {
                                // `FighterEffectCtrl.slowDown(s)` -> `EffectCtrl.slowDown(1.5, s * 1000)`
                                let ms = ev
                                    .args
                                    .first()
                                    .and_then(|s| s.parse::<f64>().ok())
                                    .map(|v| (v * 1000.0).round() as u32)
                                    .unwrap_or(0);
                                pending_slow_down = Some(ms);
                            }
                            // Presentation-only in the original (`EffectCtrl` flash/afterimage/dust,
                            // `SoundCtrl` steps); bundles with any other method are rejected at load.
                            m => debug_assert!(
                                crate::assist::ASSIST_PRESENTATION_METHODS.contains(&m),
                                "unvalidated assist event {m}"
                            ),
                        }
                    }
                }
                if !jumped && !a.remove_requested {
                    // `Assister.renderAnimate`: `mc.nextFrame()` then
                    // `if (currentFrame == totalFrames - 1) finish(true)` — frame `totalFrames`
                    // is never entered.
                    if a.anim_frame + 1 >= a.total_frames {
                        a.is_attacking = false;
                        a.remove_requested = true;
                    } else {
                        a.anim_frame += 1;
                    }
                }
            }

            // `AssisiterCtrler.renderCheckTargetHit`: runs at 60 Hz against target body area
            if !a.remove_requested && !jumped {
                if let (Some(checker), Some(action)) =
                    (a.hit_target_checker.clone(), a.hit_target_action.clone())
                {
                    if let Some(def) = assists.get(a.assist_index) {
                        if check_assist_hit_target_sensor(
                            a,
                            &def.assist,
                            &checker,
                            &fighter_hurtboxes[opp_idx],
                        ) {
                            a.hit_target_checker = None;
                            a.hit_target_action = None;
                            if let Some(target_f) = def.assist.resolve_frame_target(&action) {
                                if target_f >= a.total_frames {
                                    a.is_attacking = false;
                                    a.remove_requested = true;
                                } else {
                                    a.anim_frame = target_f;
                                    a.anim_tick = 0;
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some((owner_opt, face_opt)) = pending_freeze {
            self.freeze_owner = owner_opt;
            self.freeze_face_id = face_opt;
        }
        if let Some(ms) = pending_slow_down {
            self.trigger_slow_down(384, ms);
        }
        if let Some((owner_idx, pct, ticks)) = pending_buff {
            self.fighters[owner_idx].buff_attack_bonus_pct = pct;
            self.fighters[owner_idx].buff_attack_ticks_left = ticks;
        }
        for (owner_idx, pct, ticks) in pending_def_buffs {
            self.fighters[owner_idx].buff_defense_bonus_pct = pct;
            self.fighters[owner_idx].buff_defense_ticks_left = ticks;
        }
        for (owner_idx, delta_fp, ticks) in pending_speed_buffs {
            let f = &mut self.fighters[owner_idx];
            f.speed_buff_delta_fp = delta_fp;
            f.speed_buff_ticks_left = ticks;
            f.speed_buff_active = ticks > 0;
        }
        if self.phase == MatchPhase::Fighting {
            for (owner_idx, amount_fp) in pending_heals {
                self.fighters[owner_idx].add_hp_fp(amount_fp);
            }
        }
        for (fid, sid, key) in pending_sounds {
            self.emit_audio(fid, AudioCueKind::StartSound, Some(sid), key);
        }
        for sp in pending_spawns {
            let Some(a_assets) = assists.get(sp.assist_index) else {
                continue;
            };
            if sp.is_fire {
                self.spawn_projectile_with_source(
                    sp.owner_fighter_id,
                    sp.owner_variant_index,
                    0,
                    Some(sp.assist_index),
                    sp.x_fp,
                    sp.y_fp,
                    sp.facing_right,
                    &a_assets.projectiles,
                    &a_assets.assist.skills,
                    &sp.child_id,
                    &sp.params_json,
                );
            } else {
                self.spawn_attacker_with_source(
                    sp.owner_fighter_id,
                    sp.owner_variant_index,
                    0,
                    Some(sp.assist_index),
                    sp.x_fp,
                    sp.y_fp,
                    sp.facing_right,
                    &a_assets.projectiles,
                    &a_assets.assist.skills,
                    &sp.child_id,
                    sp.source_frame,
                    &sp.params_json,
                );
            }
        }
    }

    fn resolve_projectile_vs_projectile(&mut self) {
        let n = self.projectiles.len();
        if n < 2 {
            return;
        }
        let mut dmg_to_apply = vec![0_i32; n];
        for i in 0..n {
            for j in (i + 1)..n {
                let pa = &self.projectiles[i];
                let pb = &self.projectiles[j];
                if pa.remove_requested
                    || pb.remove_requested
                    || !pa.hit_able
                    || !pb.hit_able
                    || pa.is_hit
                    || pb.is_hit
                    || pa.owner_fighter_id == pb.owner_fighter_id
                {
                    continue;
                }
                let ra = resolve_projectile_hit_rect(
                    &pa.local_hit_area,
                    pa.x_fp,
                    pa.y_fp,
                    pa.facing_right,
                    pa.scale_x_fp,
                    pa.scale_y_fp,
                );
                let rb = resolve_projectile_hit_rect(
                    &pb.local_hit_area,
                    pb.x_fp,
                    pb.y_fp,
                    pb.facing_right,
                    pb.scale_x_fp,
                    pb.scale_y_fp,
                );
                if ra.intersects(&rb) {
                    dmg_to_apply[i] += pb.hp_max;
                    dmg_to_apply[j] += pa.hp_max;
                }
            }
        }

        let mut clash_events = Vec::new();
        for (idx, dmg) in dmg_to_apply.into_iter().enumerate() {
            if dmg > 0 {
                let p = &mut self.projectiles[idx];
                p.hp -= dmg;
                if p.hp <= 0 {
                    p.is_hit = true;
                    p.hit_able = false;
                    p.anim_frame = p.hit_label_frame;
                    clash_events.push(p.owner_fighter_id);
                }
            }
        }
        for owner_id in clash_events {
            self.emit_audio(
                owner_id,
                AudioCueKind::ProjectileHit,
                None,
                "sfx:projectile_clash",
            );
        }
    }

    fn resolve_combat_hits(
        &mut self,
        variants: &[LoadedCharacterAssets],
        assists: &[LoadedAssistAssets],
    ) {
        enum HitSource {
            Melee,
            ProjectileOrAttacker(usize),
            Assist(usize),
        }
        struct PendingHit {
            skill: SkillDef,
            att_x_fp: i32,
            att_facing_right: bool,
            source: HitSource,
        }
        let mut pending_hits: [Option<PendingHit>; 2] = [None, None];

        // 1. Collect melee hits simultaneously before mutating targets
        for attacker_idx in 0..2 {
            let defender_idx = 1 - attacker_idx;
            let attacker = &self.fighters[attacker_idx];
            let defender = &self.fighters[defender_idx];

            if !defender.is_allow_be_hit || defender.state == CharacterMoveState::Dead {
                continue;
            }
            if !attacker.state.is_attacking() {
                continue;
            }

            let Some(att_assets) = variants.get(attacker.variant_index) else {
                continue;
            };
            let Some(def_assets) = variants.get(defender.variant_index) else {
                continue;
            };
            let Some(att_frame) = attacker
                .anim
                .current_source_frame(att_assets.active_clips(attacker.active_stance_frame))
            else {
                continue;
            };
            let Some(def_frame) = defender
                .anim
                .current_source_frame(def_assets.active_clips(defender.active_stance_frame))
            else {
                continue;
            };

            let hitboxes: Vec<ActiveHitbox> = resolve_active_hitboxes_for_stance(
                att_assets,
                attacker.active_stance_frame,
                att_frame,
                attacker.x_fp,
                attacker.y_fp,
                attacker.facing_right,
            );
            if hitboxes.is_empty() {
                continue;
            }

            let hurtboxes: Vec<WorldRect> = resolve_hurtboxes(
                def_assets
                    .active_collision(defender.active_stance_frame)
                    .frames
                    .get(&def_frame.to_string()),
                defender.x_fp,
                defender.y_fp,
                defender.facing_right,
            );
            if hurtboxes.is_empty() {
                continue;
            }

            'outer: for hb in &hitboxes {
                for hurt in &hurtboxes {
                    if hb.rect.intersects(hurt) {
                        let mut skill = hb.skill.clone();
                        if let Some(ov) = attacker.hit_vo_overrides.get(&skill.id) {
                            ov.apply_to(&mut skill);
                        }
                        if attacker.buff_attack_bonus_pct > 0 {
                            skill.power =
                                (skill.power * (100 + attacker.buff_attack_bonus_pct)) / 100;
                        }
                        pending_hits[defender_idx] = Some(PendingHit {
                            skill,
                            att_x_fp: attacker.x_fp,
                            att_facing_right: attacker.facing_right,
                            source: HitSource::Melee,
                        });
                        break 'outer;
                    }
                }
            }
        }

        // 2. Collect projectile & `addAttacker` hits vs opponent hurtbox
        for (p_idx, proj) in self.projectiles.iter().enumerate() {
            if proj.remove_requested
                || !proj.hit_able
                || proj.is_hit
                || proj.timed_out
                || proj.hit_cooldown > 0
            {
                continue;
            }
            let defender_idx = 1 - (proj.owner_fighter_id as usize).min(1);
            if pending_hits[defender_idx].is_some() {
                continue;
            }
            let defender = &self.fighters[defender_idx];
            if !defender.is_allow_be_hit || defender.state == CharacterMoveState::Dead {
                continue;
            }
            let Some(def_assets) = variants.get(defender.variant_index) else {
                continue;
            };
            let Some(def_frame) = defender
                .anim
                .current_source_frame(def_assets.active_clips(defender.active_stance_frame))
            else {
                continue;
            };
            let hurtboxes = resolve_hurtboxes(
                def_assets
                    .active_collision(defender.active_stance_frame)
                    .frames
                    .get(&def_frame.to_string()),
                defender.x_fp,
                defender.y_fp,
                defender.facing_right,
            );
            if hurtboxes.is_empty() {
                continue;
            }

            match proj.kind {
                SkillEntityKind::Projectile => {
                    let p_rect = resolve_projectile_hit_rect(
                        &proj.local_hit_area,
                        proj.x_fp,
                        proj.y_fp,
                        proj.facing_right,
                        proj.scale_x_fp,
                        proj.scale_y_fp,
                    );
                    if hurtboxes.iter().any(|h| p_rect.intersects(h)) {
                        let mut skill = proj.skill.to_skill_def();
                        let owner_idx = (proj.owner_fighter_id as usize).min(1);
                        if let Some(ov) = self.fighters[owner_idx].hit_vo_overrides.get(&skill.id) {
                            ov.apply_to(&mut skill);
                        }
                        pending_hits[defender_idx] = Some(PendingHit {
                            skill,
                            att_x_fp: proj.x_fp,
                            att_facing_right: proj.facing_right,
                            source: HitSource::ProjectileOrAttacker(p_idx),
                        });
                    }
                }
                SkillEntityKind::Attacker => {
                    if let Some((att_projs, att_skills)) =
                        Self::resolve_attacker_projectiles(proj, variants, assists)
                    {
                        if let Some(att_def) =
                            att_projs.attacker(&proj.projectile_id, proj.sprite_id)
                        {
                            if let Some(frame_hbs) =
                                att_def.hitboxes_by_frame.get(&proj.anim_frame.to_string())
                            {
                                'att_outer: for hb in frame_hbs {
                                    let rect = WorldRect::from_swf_rect(
                                        &RectI32 {
                                            x: hb.x,
                                            y: hb.y,
                                            w: hb.w,
                                            h: hb.h,
                                        },
                                        proj.x_fp,
                                        proj.y_fp,
                                        proj.facing_right,
                                    );
                                    if hurtboxes.iter().any(|h| rect.intersects(h)) {
                                        let sk_id = hb.id.strip_suffix("atm").unwrap_or(&hb.id);
                                        if proj.hit_target_checker.as_deref()
                                            == Some(hb.id.as_str())
                                            && !att_skills
                                                .iter()
                                                .any(|s| s.id == hb.id || s.id == sk_id)
                                        {
                                            continue;
                                        }
                                        let mut skill = att_skills
                                            .iter()
                                            .find(|s| s.id == hb.id || s.id == sk_id)
                                            .cloned()
                                            .unwrap_or_else(|| proj.skill.to_skill_def());
                                        let owner_idx = (proj.owner_fighter_id as usize).min(1);
                                        if let Some(ov) =
                                            self.fighters[owner_idx].hit_vo_overrides.get(&skill.id)
                                        {
                                            ov.apply_to(&mut skill);
                                        }
                                        pending_hits[defender_idx] = Some(PendingHit {
                                            skill,
                                            att_x_fp: proj.x_fp,
                                            att_facing_right: proj.facing_right,
                                            source: HitSource::ProjectileOrAttacker(p_idx),
                                        });
                                        break 'att_outer;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 2b. Collect active assist hits vs opponent hurtbox
        for (a_idx, assist) in self.assists.iter().enumerate() {
            if assist.remove_requested || !assist.is_attacking || assist.hit_cooldown > 0 {
                continue;
            }
            let defender_idx = 1 - (assist.owner_fighter_id as usize).min(1);
            if pending_hits[defender_idx].is_some() {
                continue;
            }
            let defender = &self.fighters[defender_idx];
            if !defender.is_allow_be_hit || defender.state == CharacterMoveState::Dead {
                continue;
            }
            let (Some(def_assets), Some(assist_assets)) = (
                variants.get(defender.variant_index),
                assists.get(assist.assist_index),
            ) else {
                continue;
            };
            let Some(def_frame) = defender
                .anim
                .current_source_frame(def_assets.active_clips(defender.active_stance_frame))
            else {
                continue;
            };
            let hurtboxes = resolve_hurtboxes(
                def_assets
                    .active_collision(defender.active_stance_frame)
                    .frames
                    .get(&def_frame.to_string()),
                defender.x_fp,
                defender.y_fp,
                defender.facing_right,
            );
            if let Some(frame_hbs) = assist_assets
                .assist
                .hitboxes_by_frame
                .get(&assist.anim_frame.to_string())
            {
                'assist_outer: for hb in frame_hbs {
                    let rect = WorldRect::from_swf_rect(
                        &RectI32 {
                            x: hb.x,
                            y: hb.y,
                            w: hb.w,
                            h: hb.h,
                        },
                        assist.x_fp,
                        assist.y_fp,
                        assist.facing_right,
                    );
                    if hurtboxes.iter().any(|h| rect.intersects(h)) {
                        // `Assister.findHitArea`: only children named after a defined HitVO hit
                        // (validated at load by `load_assist_assets`).
                        let skill = assist_assets
                            .assist
                            .skills
                            .iter()
                            .find(|s| s.id == hb.id)
                            .cloned();
                        if let Some(skill) = skill {
                            pending_hits[defender_idx] = Some(PendingHit {
                                skill,
                                att_x_fp: assist.x_fp,
                                att_facing_right: assist.facing_right,
                                source: HitSource::Assist(a_idx),
                            });
                            break 'assist_outer;
                        }
                    }
                }
            }
        }

        // 3. Apply resolved hits
        let mut hit_cues: Vec<(u8, AudioCueKind, String)> = Vec::new();
        for (defender_idx, hit_opt) in pending_hits.into_iter().enumerate() {
            let Some(PendingHit {
                skill,
                att_x_fp,
                att_facing_right,
                source,
            }) = hit_opt
            else {
                continue;
            };
            let assist_source_idx = match source {
                HitSource::ProjectileOrAttacker(p_idx) => {
                    let p = &mut self.projectiles[p_idx];
                    p.hit_cooldown = 4;
                    let owner_idx = (p.owner_fighter_id as usize).min(1);
                    hit_cues.push((
                        p.owner_fighter_id,
                        AudioCueKind::ProjectileHit,
                        "sfx:projectile_hit".to_string(),
                    ));
                    if p.kind == SkillEntityKind::Projectile {
                        p.hits_left -= 1;
                        if p.hits_left <= 0 {
                            p.is_hit = true;
                            p.hit_able = false;
                            p.anim_frame = p.hit_label_frame;
                        }
                        if p.owner_assist_index.is_none() {
                            let proj_qi = (skill.power * 10) / 100;
                            self.fighters[owner_idx].add_qi(proj_qi);
                        }
                    } else {
                        let qi_pct = if p.owner_assist_index.is_some() {
                            15
                        } else {
                            13
                        };
                        let att_qi = (skill.power * qi_pct) / 100;
                        self.fighters[owner_idx].add_qi(att_qi);
                    }
                    None
                }
                HitSource::Assist(a_idx) => {
                    let a = &mut self.assists[a_idx];
                    a.hit_cooldown = 6;
                    let owner_idx = (a.owner_fighter_id as usize).min(1);
                    let assist_qi = (skill.power * 15) / 100;
                    self.fighters[owner_idx].add_qi(assist_qi);
                    Some(a_idx)
                }
                HitSource::Melee => {
                    let owner_idx = 1 - defender_idx;
                    let att_qi = ((skill.power * 17) / 100).min(15);
                    self.fighters[owner_idx].add_qi(att_qi);
                    None
                }
            };

            let def_v_idx = self.fighters[defender_idx].variant_index;
            let def_stance = self.fighters[defender_idx].active_stance_frame;
            if let Some(def_assets) = variants.get(def_v_idx) {
                let outcome = apply_be_hit(
                    &mut self.fighters[defender_idx],
                    &skill,
                    att_x_fp,
                    att_facing_right,
                    def_assets.active_clips(def_stance),
                );
                if let Some(a_idx) = assist_source_idx {
                    if !matches!(outcome, BeHitOutcome::HurtActionTriggered) {
                        let guarded =
                            matches!(outcome, BeHitOutcome::Guarded | BeHitOutcome::GuardBroken);
                        let target_id = self.fighters[defender_idx].id;
                        self.assists[a_idx].record_hit(target_id, &skill.id, guarded);
                    }
                }
                if matches!(
                    outcome,
                    BeHitOutcome::Hurt
                        | BeHitOutcome::GuardBroken
                        | BeHitOutcome::HurtFlying
                        | BeHitOutcome::HurtActionTriggered
                ) {
                    Self::clear_move_target_for_fighter(&mut self.fighters, defender_idx);
                }
                match outcome {
                    BeHitOutcome::HurtActionTriggered => {}
                    BeHitOutcome::Guarded => hit_cues.push((
                        defender_idx as u8,
                        AudioCueKind::GuardBlock,
                        "sfx:guard".to_string(),
                    )),
                    BeHitOutcome::Hurt | BeHitOutcome::GuardBroken => {
                        if skill.slow_down_ms > 0 {
                            self.trigger_slow_down(384, skill.slow_down_ms);
                        }
                        hit_cues.push((
                            defender_idx as u8,
                            AudioCueKind::HitImpact,
                            "sfx:hit".to_string(),
                        ));
                        hit_cues.push((
                            defender_idx as u8,
                            AudioCueKind::HurtVoice,
                            format!("voice:{}:hurt", def_assets.character.id),
                        ));
                    }
                    BeHitOutcome::HurtFlying => {
                        if skill.slow_down_ms > 0 {
                            self.trigger_slow_down(384, skill.slow_down_ms);
                        }
                        hit_cues.push((
                            defender_idx as u8,
                            AudioCueKind::HitImpact,
                            "sfx:hit_heavy".to_string(),
                        ));
                        hit_cues.push((
                            defender_idx as u8,
                            AudioCueKind::HurtFlyVoice,
                            format!("voice:{}:hurt_fly", def_assets.character.id),
                        ));
                    }
                    BeHitOutcome::SteelBodyAbsorbed => {
                        hit_cues.push((
                            defender_idx as u8,
                            AudioCueKind::HitImpact,
                            "sfx:steel_hit".to_string(),
                        ));
                    }
                }
            }
        }
        for (fid, kind, key) in hit_cues {
            self.emit_audio(fid, kind, None, key);
        }

        self.check_ko(variants);
    }

    fn check_ko(&mut self, variants: &[LoadedCharacterAssets]) {
        if matches!(self.phase, MatchPhase::RoundOver { .. }) {
            return;
        }
        // Check KO (`GameLogic.checkFighterDie`)
        let p0_dead = self.fighters[0].hp <= 0;
        let p1_dead = self.fighters[1].hp <= 0;
        if p0_dead || p1_dead {
            if p0_dead {
                let vid = variants
                    .get(self.fighters[0].variant_index)
                    .map(|v| v.character.id.as_str())
                    .unwrap_or("unknown")
                    .to_string();
                if self.fighters[0].state != CharacterMoveState::Dead {
                    self.emit_audio(0, AudioCueKind::DieVoice, None, format!("voice:{vid}:die"));
                }
                self.fighters[0].state = CharacterMoveState::Dead;
                Self::clear_move_target_for_fighter(&mut self.fighters, 0);
            }
            if p1_dead {
                let vid = variants
                    .get(self.fighters[1].variant_index)
                    .map(|v| v.character.id.as_str())
                    .unwrap_or("unknown")
                    .to_string();
                if self.fighters[1].state != CharacterMoveState::Dead {
                    self.emit_audio(1, AudioCueKind::DieVoice, None, format!("voice:{vid}:die"));
                }
                self.fighters[1].state = CharacterMoveState::Dead;
                Self::clear_move_target_for_fighter(&mut self.fighters, 1);
            }
            let winner = match (p0_dead, p1_dead) {
                (true, true) => None,
                (true, false) => Some(1),
                (false, true) => Some(0),
                (false, false) => unreachable!(),
            };
            self.phase = MatchPhase::RoundOver { winner };
        }
    }

    fn update_round_timer(&mut self) {
        if self.phase != MatchPhase::Fighting {
            return;
        }
        self.timer_anim_counter += 1;
        if self.timer_anim_counter > 30 {
            self.timer_anim_counter = 0;
            self.round_timer_secs = (self.round_timer_secs - 1).max(0);
            if self.round_timer_secs == 0 {
                let hp0 = self.fighters[0].hp;
                let hp1 = self.fighters[1].hp;
                let winner = if hp0 == hp1 {
                    None
                } else if hp0 > hp1 {
                    Some(0)
                } else {
                    Some(1)
                };
                self.phase = MatchPhase::RoundOver { winner };
            }
        }
    }
}

#[inline]
pub fn fp_mul(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) / FP_SCALE as i64) as i32
}

#[inline]
pub fn num_wake(val: i32, step: i32) -> i32 {
    if step <= 0 {
        return val;
    }
    if val > 0 {
        (val - step).max(0)
    } else if val < 0 {
        (val + step).min(0)
    } else {
        0
    }
}

#[allow(clippy::too_many_arguments)]
fn step_fighter_physics_and_logic(
    f: &mut FighterSimState,
    input: FighterInput,
    stats: &MovementStats,
    clips: &[AnimationClipData],
    stage: &StageSimConfig,
    can_wankai: bool,
    can_catch: bool,
    speed_plus_fp: i32,
) {
    let wall_l = stage.wall_left_fp();
    let wall_r = stage.wall_right_fp();
    if f.speed_buff_ticks_left > 0 {
        f.speed_buff_ticks_left -= 1;
        if f.speed_buff_ticks_left == 0 {
            f.speed_buff_delta_fp = 0;
            f.speed_buff_active = false;
        }
    }
    f.x_fp = f.x_fp.clamp(wall_l, wall_r);
    let in_air_now = f.compute_is_in_air(stage);
    if in_air_now {
        f.apply_gravity(speed_plus_fp);
    }
    f.set_in_air(in_air_now);
    f.render_velocity(speed_plus_fp);
    f.x_fp = f.x_fp.clamp(wall_l, wall_r);

    if f.state == CharacterMoveState::Dead || f.state == CharacterMoveState::WanKai {
        return;
    }
    if f.state.is_hurting() {
        return;
    }

    let move_dir = (input.right as i32) - (input.left as i32);

    // Check generic `doWanKai` transformation (`qi >= 300`, `万解` / `万解W` / `万解S` per `FighterKeyCtrl.as:179-192`)
    let wankai_clip_label = if input.up {
        "万解W"
    } else if input.down {
        "万解S"
    } else {
        "万解"
    };
    if can_wankai
        && input.wankai_pressed
        && matches!(
            f.state,
            CharacterMoveState::Idle | CharacterMoveState::Walking | CharacterMoveState::Defending
        )
        && f.qi >= 300
    {
        if let Some(idx) = find_clip(clips, wankai_clip_label) {
            f.use_qi(300);
            f.state = CharacterMoveState::WanKai;
            f.is_allow_be_hit = false;
            f.vx_fp = 0;
            f.vy_fp = 0;
            f.damping_x_fp = 0;
            f.damping_y_fp = 0;
            f.cancel_windows.clear();
            f.anim.go_frame(idx, true, true);
            return;
        }
    }

    if !f.is_in_air && !f.is_touch_floor {
        if let Some(target_clip) = f.touch_floor_action.take() {
            f.touch_floor_break_act = false;
            f.is_touch_floor = true;
            f.vx_fp = 0;
            f.vy_fp = 0;
            f.damping_x_fp = 0;
            f.damping_y_fp = 0;
            f.jump_times_left = stats.jump_times;
            f.air_hit_times_left = stats.air_hit_times;
            if let Some(idx) = find_clip(clips, &target_clip) {
                f.state = CharacterMoveState::Skill;
                f.active_skill_id = Some(target_clip);
                f.anim.go_frame(idx, true, true);
                return;
            }
        }
        f.on_touch_floor(stats, clips);
        return;
    }

    if f.is_in_air {
        f.render_air_action(input, move_dir, stats, clips, stage, speed_plus_fp);
    } else {
        f.render_floor_action(input, move_dir, stats, clips, can_catch);
    }
}

impl FighterSimState {
    /// Add deterministic fixed-point HP (`BaseGameSprite.addHp`, clamped to `hp_max`).
    /// Never resurrects a KO'd fighter (`hp <= 0` or `Dead`).
    pub fn add_hp_fp(&mut self, amount_fp: i32) {
        if amount_fp <= 0 || self.hp <= 0 || self.state == CharacterMoveState::Dead {
            return;
        }
        let sum_fp = amount_fp.saturating_add(self.hp_frac_fp as i32);
        let whole = sum_fp >> 8;
        let rem = (sum_fp & 0xFF) as u16;
        self.hp = self.hp.saturating_add(whole).min(self.hp_max);
        self.hp_frac_fp = if self.hp >= self.hp_max { 0 } else { rem };
    }

    /// Port of `GameLogic.isInAir` with multi-floor `FloorVO` contact and main `playerBottom`.
    fn compute_is_in_air(&mut self, stage: &StageSimConfig) -> bool {
        if self.vy_fp < 0 {
            self.is_touch_bottom = false;
            self.current_floor_idx = None;
            return true;
        }
        if self.y_fp > stage.player_bottom_fp - FLOOR_SNAP_MARGIN_FP {
            self.y_fp = stage.player_bottom_fp;
            self.is_touch_bottom = true;
            self.current_floor_idx = None;
            return false;
        }
        self.is_touch_bottom = false;

        // `GameLogic.isInAir`: `vecY < 5 * SPEED_PLUS` (`2.5 * 256 = 640`) required to land on platforms
        let can_land_on_floor = self.vy_fp < fp_mul(5 * FP_SCALE, SPEED_PLUS_FP);
        if !can_land_on_floor {
            self.current_floor_idx = None;
            return true;
        }

        if let Some(cur_idx) = self.current_floor_idx {
            if let Some(fl) = stage.floors.get(cur_idx) {
                if fl.hit_test(self.x_fp, self.y_fp, FLOOR_VO_MARGIN_FP) {
                    self.y_fp = fl.y_fp;
                    return false;
                }
            }
            self.current_floor_idx = None;
            return true;
        }

        for (idx, fl) in stage.floors.iter().enumerate() {
            if fl.hit_test(self.x_fp, self.y_fp, FLOOR_VO_MARGIN_FP) {
                self.y_fp = fl.y_fp;
                self.current_floor_idx = Some(idx);
                return false;
            }
        }
        self.current_floor_idx = None;
        true
    }

    fn apply_gravity(&mut self, speed_plus_fp: i32) {
        if !self.is_apply_g || self.vy_fp < 0 {
            self.g_fp = 0;
            return;
        }
        if self.g_fp < G_MAX_FP {
            self.g_fp = (self.g_fp + G_ADD_TICK_FP).min(G_MAX_FP);
        }
        self.y_fp += fp_mul(self.g_fp, speed_plus_fp);
    }

    fn set_in_air(&mut self, in_air: bool) {
        if !in_air {
            self.g_fp = G_ON_FLOOR_FP;
        }
        self.is_in_air = in_air;
    }

    fn render_velocity(&mut self, speed_plus_fp: i32) {
        let damp_rate_fp = (speed_plus_fp * FP_SCALE) / SPEED_PLUS_FP;
        if self.vx_fp != 0 {
            self.x_fp += fp_mul(self.vx_fp, speed_plus_fp);
            if self.damping_x_fp > 0 {
                let d = fp_mul(self.damping_x_fp, damp_rate_fp).max(1);
                self.vx_fp = num_wake(self.vx_fp, d);
            }
        }
        if self.vy_fp != 0 {
            self.y_fp += fp_mul(self.vy_fp, speed_plus_fp);
            if self.damping_y_fp > 0 {
                let d = fp_mul(self.damping_y_fp, damp_rate_fp).max(1);
                self.vy_fp = num_wake(self.vy_fp, d);
            }
        }
    }

    fn render_floor_action(
        &mut self,
        input: FighterInput,
        move_dir: i32,
        stats: &MovementStats,
        clips: &[AnimationClipData],
        can_catch: bool,
    ) {
        // Combo & cancel checks during Attacking/Skill/Landing
        if self.state.is_attacking() {
            if input.attack_just_pressed && (input.left || input.right) && can_catch {
                if let Some(target) = self.cancel_windows.catch1.clone() {
                    if find_clip(clips, &target).is_some() {
                        self.start_skill_clip(&target, clips);
                        return;
                    }
                }
            }
            if input.skill_just_pressed && (input.left || input.right) && can_catch {
                if let Some(target) = self.cancel_windows.catch2.clone() {
                    if find_clip(clips, &target).is_some() {
                        self.start_skill_clip(&target, clips);
                        return;
                    }
                }
            }
            if input.bisha_just_pressed {
                if input.down {
                    if let Some(target) = self.cancel_windows.bisha_super.clone() {
                        if self.use_qi(300) {
                            self.start_skill_clip(&target, clips);
                            return;
                        }
                    }
                } else if input.up {
                    if let Some(target) = self.cancel_windows.bisha_up.clone() {
                        if self.use_qi(100) {
                            self.start_skill_clip(&target, clips);
                            return;
                        }
                    }
                } else if let Some(target) = self.cancel_windows.bisha.clone() {
                    if self.use_qi(100) {
                        self.start_skill_clip(&target, clips);
                        return;
                    }
                }
            }
            if input.attack_just_pressed {
                if input.up {
                    if let Some(target) = self.cancel_windows.skill2.clone() {
                        self.start_skill_clip(&target, clips);
                        return;
                    }
                } else if input.down {
                    if let Some(target) = self.cancel_windows.skill1.clone() {
                        self.start_skill_clip(&target, clips);
                        return;
                    }
                } else if let Some(next_lbl) = self.cancel_windows.attack.clone() {
                    self.start_attack_clip(&next_lbl, clips);
                    return;
                }
            }
            if input.skill_just_pressed {
                if input.up && self.cancel_windows.zhao3 {
                    self.start_skill_clip("招3", clips);
                    return;
                }
                if input.down && self.cancel_windows.zhao2 {
                    self.start_skill_clip("招2", clips);
                    return;
                }
                if !input.up && !input.down && self.cancel_windows.zhao1 {
                    self.start_skill_clip("招1", clips);
                    return;
                }
            }
            if input.dash_just_pressed
                && self.cancel_windows.dash
                && self.has_energy(20 * FP_SCALE, true)
            {
                self.use_energy(20 * FP_SCALE);
                self.start_dash(move_dir, clips);
                return;
            }
            if input.down && self.cancel_windows.defense {
                self.start_defense(clips);
                return;
            }
            if input.jump_just_pressed && self.cancel_windows.jump && self.jump_times_left > 0 {
                self.start_ground_jump(clips);
                return;
            }
            if move_dir != 0 && self.cancel_windows.move_cancel {
                let eff_speed = self.effective_speed_fp(stats);
                self.facing_right = move_dir > 0;
                self.vx_fp = if self.facing_right {
                    eff_speed
                } else {
                    -eff_speed
                };
                self.damping_x_fp = 0;
                self.state = CharacterMoveState::Walking;
                if let Some(idx) = find_clip(clips, "走") {
                    self.anim.go_frame(idx, true, false);
                }
            }
            return;
        }

        if self.state == CharacterMoveState::Dashing
            || self.state == CharacterMoveState::JumpStartup
        {
            return;
        }

        if self.state == CharacterMoveState::Defending {
            if move_dir != 0 {
                self.facing_right = move_dir > 0;
            }
            if !input.down && !self.is_defense_hitting {
                self.enter_idle(stats, clips, false);
            }
            return;
        }

        if self.state == CharacterMoveState::Landing {
            if input.attack_just_pressed {
                self.start_attack_clip("砍1", clips);
            } else if input.down && input.jump_just_pressed && !self.is_touch_bottom {
                self.start_jump_down(clips);
            } else if input.jump_just_pressed && self.jump_times_left > 0 {
                self.start_ground_jump(clips);
            }
            return;
        }

        // Bisha super skills (`FighterMcCtrler.renderFloorAction`)
        if input.bisha_just_pressed {
            if input.down && self.use_qi(300) {
                self.start_skill_clip("超必杀", clips);
                return;
            }
            if input.up && self.use_qi(100) {
                self.start_skill_clip("上必杀", clips);
                return;
            }
            if !input.up && !input.down && self.use_qi(100) {
                self.start_skill_clip("必杀", clips);
                return;
            }
        }

        // Grabs (`FighterMcCtrler.renderFloorAction`: `catch1` / `catch2` priority before attacks)
        if input.attack_just_pressed && (input.left || input.right) && can_catch {
            if let Some(target) = self.cancel_windows.catch1.clone() {
                if find_clip(clips, &target).is_some() {
                    self.start_skill_clip(&target, clips);
                    return;
                }
            }
        }
        if input.skill_just_pressed && (input.left || input.right) && can_catch {
            if let Some(target) = self.cancel_windows.catch2.clone() {
                if find_clip(clips, &target).is_some() {
                    self.start_skill_clip(&target, clips);
                    return;
                }
            }
        }

        // Ground attacks & skills
        if input.attack_just_pressed && input.up {
            self.start_skill_clip("砍技2", clips);
        } else if input.attack_just_pressed && input.down {
            self.start_skill_clip("砍技1", clips);
        } else if input.attack_just_pressed && !input.up && !input.down {
            self.start_attack_clip("砍1", clips);
        } else if input.skill_just_pressed && input.up {
            self.start_skill_clip("招3", clips);
        } else if input.skill_just_pressed && input.down {
            self.start_skill_clip("招2", clips);
        } else if input.skill_just_pressed {
            self.start_skill_clip("招1", clips);
        } else if input.down && input.jump_just_pressed && !self.is_touch_bottom {
            self.start_jump_down(clips);
        } else if input.down {
            self.start_defense(clips);
        } else if input.dash_just_pressed && self.has_energy(20 * FP_SCALE, true) {
            self.use_energy(20 * FP_SCALE);
            self.start_dash(move_dir, clips);
        } else if input.jump_just_pressed && self.jump_times_left > 0 {
            self.start_ground_jump(clips);
        } else if move_dir != 0 {
            let eff_speed = self.effective_speed_fp(stats);
            self.facing_right = move_dir > 0;
            self.vx_fp = if self.facing_right {
                eff_speed
            } else {
                -eff_speed
            };
            self.damping_x_fp = 0;
            if self.state != CharacterMoveState::Walking {
                self.state = CharacterMoveState::Walking;
                if let Some(idx) = find_clip(clips, "走") {
                    self.anim.go_frame(idx, true, false);
                }
            }
        } else if self.state == CharacterMoveState::Walking {
            self.enter_idle(stats, clips, false);
        }
    }

    fn render_air_action(
        &mut self,
        input: FighterInput,
        move_dir: i32,
        stats: &MovementStats,
        clips: &[AnimationClipData],
        stage: &StageSimConfig,
        speed_plus_fp: i32,
    ) {
        self.is_touch_floor = false;
        if self.state == CharacterMoveState::Dashing || self.state.is_attacking() {
            if self.cancel_windows.air_move && move_dir != 0 {
                self.x_fp += fp_mul(move_dir * self.effective_speed_fp(stats), speed_plus_fp);
                self.x_fp = self.x_fp.clamp(stage.wall_left_fp(), stage.wall_right_fp());
            }
            if self.state.is_attacking() {
                if input.bisha_just_pressed {
                    if let Some((target, qi)) = self.cancel_windows.bisha_air.clone() {
                        if find_clip(clips, &target).is_some() && self.use_qi(qi) {
                            self.air_hit_times_left = 0;
                            self.jump_times_left = 0;
                            self.start_skill_clip(&target, clips);
                            return;
                        }
                    }
                }
                if input.skill_just_pressed {
                    if let Some(target) = self.cancel_windows.skill_air.clone() {
                        self.start_air_skill_clip(&target, clips);
                        return;
                    }
                }
                if input.attack_just_pressed {
                    if input.up {
                        if let Some(target) = self.cancel_windows.skill2.clone() {
                            self.start_skill_clip(&target, clips);
                            return;
                        }
                    } else if input.down {
                        if let Some(target) = self.cancel_windows.skill1.clone() {
                            self.start_skill_clip(&target, clips);
                            return;
                        }
                    } else if let Some(target) = self.cancel_windows.attack_air.clone() {
                        self.air_hit_times_left = self.air_hit_times_left.saturating_sub(1);
                        self.start_attack_clip(&target, clips);
                        return;
                    }
                }
            }
            return;
        }

        if !matches!(
            self.state,
            CharacterMoveState::JumpStartup | CharacterMoveState::Ascending
        ) && self.state != CharacterMoveState::Falling
        {
            self.enter_fall(clips);
        }

        if input.bisha_just_pressed && self.air_hit_times_left > 0 {
            let (target, qi) = self
                .cancel_windows
                .bisha_air
                .clone()
                .unwrap_or_else(|| ("空中必杀".to_string(), 100));
            if find_clip(clips, &target).is_some() && self.use_qi(qi) {
                self.air_hit_times_left = 0;
                self.jump_times_left = 0;
                self.start_skill_clip(&target, clips);
                return;
            }
        }

        if input.skill_just_pressed && self.air_hit_times_left > 0 {
            self.air_hit_times_left -= 1;
            self.jump_times_left = 0;
            self.start_air_skill_clip("跳招", clips);
            return;
        }

        if input.attack_just_pressed && self.air_hit_times_left > 0 {
            self.air_hit_times_left -= 1;
            self.jump_times_left = 0;
            self.damping_y_fp += 3 * FP_SCALE; // `_fighter.addDamping(0, 3)`
            self.start_attack_clip("跳砍", clips);
            return;
        }

        if input.dash_just_pressed
            && self.jump_times_left > 0
            && self.has_energy(30 * FP_SCALE, true)
        {
            self.jump_times_left = 0;
            self.use_energy(30 * FP_SCALE);
            self.start_dash(move_dir, clips);
            return;
        }

        if input.jump_just_pressed
            && self.jump_times_left > 0
            && self.state != CharacterMoveState::JumpStartup
        {
            self.jump_delay_frames = 1;
            self.state = CharacterMoveState::JumpStartup;
            return;
        }

        if move_dir != 0 && self.state != CharacterMoveState::JumpStartup {
            self.x_fp += fp_mul(move_dir * self.effective_speed_fp(stats), speed_plus_fp);
            self.x_fp = self.x_fp.clamp(stage.wall_left_fp(), stage.wall_right_fp());
        }
    }

    fn reset_transient_action_slots(&mut self) {
        self.is_cross = false;
        self.hit_target_checker = None;
        self.hit_target_action = None;
        self.touch_floor_action = None;
        self.touch_floor_break_act = false;
        self.hurt_action = None;
        self.cancel_windows.clear();
    }

    fn start_attack_clip(&mut self, label: &str, clips: &[AnimationClipData]) {
        if let Some(idx) = find_clip(clips, label) {
            self.state = CharacterMoveState::Attacking;
            self.active_skill_id = Some(label.to_string());
            self.vx_fp = 0;
            if !self.is_in_air {
                self.vy_fp = 0;
            }
            self.damping_x_fp = 0;
            self.reset_transient_action_slots();
            self.anim.go_frame(idx, true, true);
        }
    }

    fn start_skill_clip(&mut self, label: &str, clips: &[AnimationClipData]) {
        if let Some(idx) = find_clip(clips, label) {
            self.state = CharacterMoveState::Skill;
            self.active_skill_id = Some(label.to_string());
            self.vx_fp = 0;
            self.vy_fp = 0;
            self.damping_x_fp = 0;
            self.damping_y_fp = 0;
            self.is_steel_body = false;
            self.is_super_steel_body = false;
            self.reset_transient_action_slots();
            self.anim.go_frame(idx, true, true);
        }
    }

    fn start_air_skill_clip(&mut self, label: &str, clips: &[AnimationClipData]) {
        if let Some(idx) = find_clip(clips, label) {
            self.state = CharacterMoveState::Skill;
            self.active_skill_id = Some(label.to_string());
            self.vx_fp = 0;
            self.damping_x_fp = 0;
            self.is_steel_body = false;
            self.is_super_steel_body = false;
            self.reset_transient_action_slots();
            self.anim.go_frame(idx, true, true);
        }
    }

    fn start_defense(&mut self, clips: &[AnimationClipData]) {
        self.state = CharacterMoveState::Defending;
        self.vx_fp = 0;
        self.vy_fp = 0;
        self.damping_x_fp = 0;
        self.cancel_windows.clear();
        if let Some(idx) = find_clip(clips, "防御") {
            self.anim.go_frame(idx, true, true);
        }
    }

    fn start_ground_jump(&mut self, clips: &[AnimationClipData]) {
        self.vx_fp = 0;
        self.damping_x_fp = 0;
        self.jump_delay_frames = 2;
        self.state = CharacterMoveState::JumpStartup;
        self.cancel_windows.clear();
        if let Some(idx) = find_clip(clips, "起跳") {
            self.anim.go_frame(idx, false, true);
        }
    }

    /// Exact port of `FighterMcCtrler.doJumpDown` (`S+K` drop-through elevated `FloorVO`).
    fn start_jump_down(&mut self, clips: &[AnimationClipData]) {
        self.vx_fp = 0;
        self.vy_fp = 5 * FP_SCALE;
        self.damping_x_fp = 0;
        self.damping_y_fp = FP_SCALE;
        self.y_fp += FP_SCALE;
        self.jump_times_left = 0;
        self.current_floor_idx = None;
        self.is_in_air = true;
        self.is_touch_floor = false;
        self.active_skill_id = None;
        self.cancel_windows.clear();
        self.state = CharacterMoveState::Falling;
        if let Some(idx) = find_clip(clips, "落") {
            self.anim.go_frame(idx, false, true);
        }
    }

    fn render_jump_animate(&mut self, stats: &MovementStats, clips: &[AnimationClipData]) {
        if self.jump_delay_frames > 0 {
            self.jump_delay_frames -= 1;
            if self.jump_delay_frames == 0 {
                self.state = CharacterMoveState::Ascending;
                self.jump_times_left = self.jump_times_left.saturating_sub(1);
                self.g_fp = 0;
                self.vx_fp = 0;
                self.vy_fp = -stats.jump_power;
                self.damping_x_fp = 0;
                self.damping_y_fp = JUMP_DAMPING_Y_FP;
                if let Some(idx) = find_clip(clips, "跳") {
                    self.anim.go_frame(idx, false, true);
                }
            }
            return;
        }

        if self.state == CharacterMoveState::Ascending {
            let apex_threshold = -(stats.jump_power * 35) / 100;
            if self.vy_fp > apex_threshold {
                if let Some(idx) = find_clip(clips, "跳中") {
                    self.anim.go_frame(idx, false, false);
                }
            }
            if self.vy_fp >= 0 {
                self.enter_fall(clips);
            }
        }
    }

    fn enter_fall(&mut self, clips: &[AnimationClipData]) {
        self.state = CharacterMoveState::Falling;
        self.vx_fp = 0;
        self.is_touch_floor = false;
        self.active_skill_id = None;
        self.cancel_windows.clear();
        if let Some(idx) = find_clip(clips, "落") {
            self.anim.go_frame(idx, false, true);
        }
    }

    fn on_touch_floor(&mut self, stats: &MovementStats, clips: &[AnimationClipData]) {
        self.is_touch_floor = true;
        self.vx_fp = 0;
        self.vy_fp = 0;
        self.damping_x_fp = 0;
        self.damping_y_fp = 0;
        self.jump_times_left = stats.jump_times;
        self.air_hit_times_left = stats.air_hit_times;
        self.active_skill_id = None;
        self.cancel_windows.clear();
        if self.state == CharacterMoveState::HurtFlying {
            self.hurt_fly_state = 4;
            self.hurt_down_frame = 15;
            self.state = CharacterMoveState::HurtDown;
            if let Some(idx) = find_clip(clips, "击飞_倒") {
                self.anim.go_frame(idx, false, true);
            }
            return;
        }
        self.state = CharacterMoveState::Landing;
        if let Some(idx) = find_clip(clips, "落地") {
            self.anim.go_frame(idx, true, true);
        } else {
            self.enter_idle(stats, clips, false);
        }
    }

    fn start_dash(&mut self, move_dir: i32, clips: &[AnimationClipData]) {
        if move_dir != 0 {
            self.facing_right = move_dir > 0;
        }
        self.state = CharacterMoveState::Dashing;
        self.is_apply_g = false;
        self.is_allow_be_hit = false;
        self.vx_fp = 0;
        self.vy_fp = 0;
        self.damping_x_fp = 0;
        self.damping_y_fp = 0;
        self.cancel_windows.clear();
        if let Some(idx) = find_clip(clips, "瞬步") {
            self.anim.go_frame(idx, true, true);
        }
    }

    fn enter_idle(
        &mut self,
        stats: &MovementStats,
        clips: &[AnimationClipData],
        reset_pos_vel: bool,
    ) {
        self.state = CharacterMoveState::Idle;
        self.is_apply_g = true;
        self.is_allow_be_hit = true;
        self.is_defense_hitting = false;
        self.is_steel_body = false;
        self.is_super_steel_body = false;
        self.vx_fp = 0;
        self.vy_fp = 0;
        self.damping_x_fp = 0;
        self.damping_y_fp = 0;
        self.jump_delay_frames = 0;
        self.hurt_fly_state = 0;
        self.jump_times_left = stats.jump_times;
        self.air_hit_times_left = stats.air_hit_times;
        self.active_skill_id = None;
        self.last_hurt_hit_id = None;
        self.last_defense_hit_id = None;
        self.move_target = None;
        self.reset_transient_action_slots();
        self.cancel_windows.arm_default_catches();
        if reset_pos_vel {
            self.y_fp = FLOOR_SWF_Y_FP;
            self.is_in_air = false;
            self.is_touch_floor = true;
        }
        if let Some(idx) = find_clip(clips, "站立") {
            self.anim.go_frame(idx, false, true);
        }
    }

    fn tick_animate_timers(&mut self, stats: &MovementStats, clips: &[AnimationClipData]) {
        // 1. Energy regen (`FighterMain.renderEnergy` at 30 FPS)
        if self.energy_add_gap > 0 {
            self.energy_add_gap -= 1;
        } else if self.energy_fp < self.energy_max_fp {
            let add = if self.energy_overload {
                154 // 0.6 * 256
            } else if self.state == CharacterMoveState::Defending {
                205 // 0.8 * 256
            } else if self.state.is_attacking() {
                282 // 1.1 * 256
            } else {
                512 // 2.0 * 256
            };
            self.energy_fp = (self.energy_fp + add).min(self.energy_max_fp);
            if self.energy_overload && self.energy_fp > 30 * FP_SCALE {
                self.energy_overload = false;
            }
        }

        // 1b. Assist Qi (`fzqi` +0.2 / animate tick up to 100, `FighterMain.renderFzQi`)
        if self.fzqi_fp < self.fzqi_max_fp {
            self.fzqi_fp = (self.fzqi_fp + FZQI_REGEN_PER_ANIMATE_FP).min(self.fzqi_max_fp);
        }

        // 2. Hit invulnerability window (`FighterMcCtrler.renderBeHitGap`)
        if self.be_hit_gap > 0 {
            self.be_hit_gap -= 1;
            if self.be_hit_gap == 0
                && self.state != CharacterMoveState::WanKai
                && self.state != CharacterMoveState::Dashing
            {
                self.is_allow_be_hit = true;
            }
        }

        // 3. Defense hitstun (`renderDefensHiting`)
        if self.is_defense_hitting {
            if self.defense_hold_frames > 0 {
                self.defense_hold_frames -= 1;
            } else if self.vx_fp == 0 {
                self.is_defense_hitting = false;
            }
        }

        // 4. Hurt hitstun (`renderHurtAnimate`)
        if self.state == CharacterMoveState::Hurt {
            self.hurt_hold_frames -= 1;
            if self.hurt_hold_frames <= 0 {
                if self.is_in_air {
                    self.enter_fall(clips);
                } else {
                    self.enter_idle(stats, clips, false);
                }
            }
        } else if self.state == CharacterMoveState::HurtFlying {
            if self.hurt_fly_frame > 0 {
                self.hurt_fly_frame -= 1;
            }
            if !self.is_in_air && self.hurt_fly_frame <= 0 {
                self.hurt_fly_state = 4;
                self.hurt_down_frame = 15;
                self.state = CharacterMoveState::HurtDown;
                if let Some(idx) = find_clip(clips, "击飞_倒") {
                    self.anim.go_frame(idx, false, true);
                }
            }
        } else if self.state == CharacterMoveState::HurtDown {
            self.hurt_down_frame -= 1;
            if self.hurt_down_frame <= 0 {
                self.enter_idle(stats, clips, false);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BeHitOutcome {
    Guarded,
    GuardBroken,
    Hurt,
    HurtFlying,
    SteelBodyAbsorbed,
    HurtActionTriggered,
}

fn is_bisha_hit_id(id: &str) -> bool {
    id.contains("bs")
}

fn apply_be_hit(
    def: &mut FighterSimState,
    skill: &SkillDef,
    att_x_fp: i32,
    att_facing_right: bool,
    def_clips: &[AnimationClipData],
) -> BeHitOutcome {
    let damage = skill.power;
    // `BaseGameSprite.loseHp`: `factor = clamp(2 - defenseRate, 0.1, 1.0)`
    let def_mult_pct = (100 - def.buff_defense_bonus_pct).clamp(10, 100);
    let att_dir = if att_facing_right { 1 } else { -1 };

    // Counter / HurtAction intercept (`FighterMcCtrler.as:1632`: runs before guard/steel/hurt)
    if let Some(counter_clip) = def.hurt_action.take() {
        def.add_qi(((damage * 8) / 100).min(20));
        def.is_apply_g = true;
        def.start_skill_clip(&counter_clip, def_clips);
        def.is_allow_be_hit = true;
        return BeHitOutcome::HurtActionTriggered;
    }

    // Defense check (`FighterMcCtrler.beHit` + `checkDefDirect`)
    let hitting_from_behind = if def.x_fp < att_x_fp - 5 * FP_SCALE {
        !def.facing_right && !att_facing_right
    } else if def.x_fp > att_x_fp + 5 * FP_SCALE {
        def.facing_right && att_facing_right
    } else {
        false
    };

    let is_catch = skill.hit_type == 11 && skill.is_break_def;
    if def.state == CharacterMoveState::Defending && !hitting_from_behind && !is_catch {
        def.last_defense_hit_id = Some(skill.id.clone());
        // `doDefenseHit`
        let chip = (damage * 5 * def_mult_pct) / 10_000;
        def.hp = (def.hp - chip).max(0);
        let energy_cost = if skill.is_break_def {
            90 * FP_SCALE
        } else {
            (damage / 5).min(50) * FP_SCALE
        };
        if !def.has_energy(energy_cost, false) {
            def.use_energy(energy_cost);
            // `doBreakDefense`
            def.hp = (def.hp - (damage * def_mult_pct) / 1_000).max(0);
            def.be_hit_gap = if skill.hurt_type == 1 { 10 } else { 4 };
            def.is_allow_be_hit = false;
            def.energy_overload = false;
            def.state = CharacterMoveState::Hurt;
            def.hurt_hold_frames = 42;
            let kb = (skill.hit_x_fp).clamp(5 * FP_SCALE, 10 * FP_SCALE) * att_dir;
            def.vx_fp = kb;
            def.vy_fp = 0;
            def.damping_x_fp = 26; // ~0.1
            def.damping_y_fp = 0;
            if let Some(idx) = find_clip(def_clips, "被打") {
                def.anim.go_frame(idx, true, true);
            }
            return BeHitOutcome::GuardBroken;
        }
        def.use_energy(energy_cost);
        def.be_hit_gap = if skill.hurt_type == 0 { 4 } else { 8 };
        def.is_allow_be_hit = false;
        def.is_defense_hitting = true;
        def.defense_hold_frames = if skill.hurt_type == 0 {
            ((skill.hurt_time * 60) / 5000).clamp(5, 10)
        } else {
            10
        };
        def.vx_fp = skill.hit_x_fp * att_dir;
        def.vy_fp = 0;
        def.damping_x_fp = FP_SCALE; // 1.0
        return BeHitOutcome::Guarded;
    }

    // Hyper-armor (`doSteelHurt`): 65% damage (30% for super steel), broken by overload / bisha / catch
    if def.is_steel_body
        && (def.is_super_steel_body
            || (!def.energy_overload && !is_bisha_hit_id(&skill.id) && !is_catch))
    {
        def.last_hurt_hit_id = Some(skill.id.clone());
        let steel_pct = if def.is_super_steel_body { 30 } else { 65 };
        let reduced = (damage * steel_pct * def_mult_pct) / 10_000;
        def.hp = (def.hp - reduced).max(0);
        def.be_hit_gap = 4;
        def.is_allow_be_hit = false;
        return BeHitOutcome::SteelBodyAbsorbed;
    }

    // `doHurt`
    def.last_hurt_hit_id = Some(skill.id.clone());
    let dmg_taken = (damage * def_mult_pct) / 100;
    def.hp = (def.hp - dmg_taken).max(0);
    def.is_allow_be_hit = false;
    def.be_hit_gap = 4;
    def.add_qi(((damage * 8) / 100).min(20));
    def.is_apply_g = true;
    def.is_steel_body = false;
    def.is_super_steel_body = false;
    def.reset_transient_action_slots();
    def.active_skill_id = None;

    let vx_fp = skill.hit_x_fp * att_dir;
    let mut vy_fp = skill.hit_y_fp;
    if def.is_in_air && vy_fp <= 0 {
        vy_fp -= 3 * FP_SCALE;
    } else if !def.is_in_air && vy_fp < 0 {
        vy_fp -= 6 * FP_SCALE;
        def.is_touch_floor = false;
    }

    if skill.hurt_type == 0 {
        def.state = CharacterMoveState::Hurt;
        let base = ((skill.hurt_time * 30 + 500) / 1000) + 3; // HURT_FRAME_OFFSET = 3
        def.hurt_hold_frames = base.max(4);
        def.vx_fp = vx_fp;
        def.vy_fp = vy_fp;
        def.damping_x_fp = 26; // 0.1 * 256
        def.damping_y_fp = 128; // 0.5 * 256
        if let Some(idx) = find_clip(def_clips, "被打") {
            def.anim.go_frame(idx, !is_catch, true);
        }
        BeHitOutcome::Hurt
    } else {
        def.state = CharacterMoveState::HurtFlying;
        def.hurt_fly_state = 1;
        def.hurt_fly_frame = if vy_fp > 5 * FP_SCALE || def.is_in_air {
            0
        } else {
            15
        };
        def.vx_fp = vx_fp;
        def.vy_fp = vy_fp;
        def.damping_x_fp = 0;
        def.damping_y_fp = 128;
        if vx_fp != 0 {
            def.facing_right = vx_fp < 0;
        }
        if let Some(idx) = find_clip(def_clips, "击飞") {
            def.anim.go_frame(idx, false, true);
        }
        BeHitOutcome::HurtFlying
    }
}

fn check_allow_catch(
    self_f: &FighterSimState,
    opp_f: &FighterSimState,
    variants: &[LoadedCharacterAssets],
) -> bool {
    if opp_f.state == CharacterMoveState::Dead || opp_f.state.is_hurting() {
        return false;
    }
    if (self_f.y_fp - opp_f.y_fp).abs() >= FP_SCALE {
        return false;
    }
    let (Some(sa), Some(oa)) = (
        variants.get(self_f.variant_index),
        variants.get(opp_f.variant_index),
    ) else {
        return false;
    };
    let (Some(sf), Some(of)) = (
        self_f
            .anim
            .current_source_frame(sa.active_clips(self_f.active_stance_frame)),
        opp_f
            .anim
            .current_source_frame(oa.active_clips(opp_f.active_stance_frame)),
    ) else {
        return false;
    };
    let shb = resolve_hurtboxes(
        sa.active_collision(self_f.active_stance_frame)
            .frames
            .get(&sf.to_string()),
        self_f.x_fp,
        self_f.y_fp,
        self_f.facing_right,
    );
    let ohb = resolve_hurtboxes(
        oa.active_collision(opp_f.active_stance_frame)
            .frames
            .get(&of.to_string()),
        opp_f.x_fp,
        opp_f.y_fp,
        opp_f.facing_right,
    );
    let (Some(sr), Some(or_)) = (shb.first(), ohb.first()) else {
        return false;
    };
    if sr.x_fp < or_.x_fp {
        self_f.facing_right && (or_.x_fp - (sr.x_fp + sr.w_fp)) < 2 * FP_SCALE
    } else {
        !self_f.facing_right && (sr.x_fp - (or_.x_fp + or_.w_fp)) < 2 * FP_SCALE
    }
}

fn resolve_fighter_hurtboxes(
    fighter: &FighterSimState,
    variants: &[LoadedCharacterAssets],
) -> Vec<WorldRect> {
    let Some(da) = variants.get(fighter.variant_index) else {
        return Vec::new();
    };
    let Some(df) = fighter
        .anim
        .current_source_frame(da.active_clips(fighter.active_stance_frame))
    else {
        return Vec::new();
    };
    resolve_hurtboxes(
        da.active_collision(fighter.active_stance_frame)
            .frames
            .get(&df.to_string()),
        fighter.x_fp,
        fighter.y_fp,
        fighter.facing_right,
    )
}

fn check_assist_hit_target_sensor(
    assist: &AssistEntityState,
    assist_def: &crate::assist::AssistDef,
    checker_id: &str,
    defender_hurtboxes: &[WorldRect],
) -> bool {
    if defender_hurtboxes.is_empty() {
        return false;
    }
    let key = assist.anim_frame.to_string();
    let check_iter = assist_def
        .check_rects_by_frame
        .get(&key)
        .into_iter()
        .flatten()
        .chain(assist_def.hitboxes_by_frame.get(&key).into_iter().flatten());
    for hb in check_iter {
        if hb.id != checker_id {
            continue;
        }
        let rect = WorldRect::from_swf_rect(
            &RectI32 {
                x: hb.x,
                y: hb.y,
                w: hb.w,
                h: hb.h,
            },
            assist.x_fp,
            assist.y_fp,
            assist.facing_right,
        );
        if defender_hurtboxes.iter().any(|h| rect.intersects(h)) {
            return true;
        }
    }
    false
}

fn check_attacker_hit_target_sensor(
    attacker: &SkillEntityState,
    att_def: &crate::assets::AttackerDef,
    checker_id: &str,
    defender_hurtboxes: &[WorldRect],
) -> bool {
    if defender_hurtboxes.is_empty() {
        return false;
    }
    let key = attacker.anim_frame.to_string();
    let check_iter = att_def
        .check_rects_by_frame
        .get(&key)
        .into_iter()
        .flatten()
        .chain(att_def.hitboxes_by_frame.get(&key).into_iter().flatten());
    for hb in check_iter {
        if hb.id != checker_id {
            continue;
        }
        let rect = WorldRect::from_swf_rect(
            &RectI32 {
                x: hb.x,
                y: hb.y,
                w: hb.w,
                h: hb.h,
            },
            attacker.x_fp,
            attacker.y_fp,
            attacker.facing_right,
        );
        if defender_hurtboxes.iter().any(|h| rect.intersects(h)) {
            return true;
        }
    }
    false
}

fn check_hit_target_sensor(
    attacker: &FighterSimState,
    defender: &FighterSimState,
    checker_id: &str,
    variants: &[LoadedCharacterAssets],
) -> bool {
    let (Some(aa), Some(da)) = (
        variants.get(attacker.variant_index),
        variants.get(defender.variant_index),
    ) else {
        return false;
    };
    let (Some(af), Some(df)) = (
        attacker
            .anim
            .current_source_frame(aa.active_clips(attacker.active_stance_frame)),
        defender
            .anim
            .current_source_frame(da.active_clips(defender.active_stance_frame)),
    ) else {
        return false;
    };
    let Some(acol) = aa
        .active_collision(attacker.active_stance_frame)
        .frames
        .get(&af.to_string())
    else {
        return false;
    };
    let hurtboxes = resolve_hurtboxes(
        da.active_collision(defender.active_stance_frame)
            .frames
            .get(&df.to_string()),
        defender.x_fp,
        defender.y_fp,
        defender.facing_right,
    );
    if hurtboxes.is_empty() {
        return false;
    }
    for hb in acol.hitboxes.iter().chain(acol.check_rects.iter()) {
        if hb.id != checker_id {
            continue;
        }
        let rect = WorldRect::from_swf_rect(
            &RectI32 {
                x: hb.x,
                y: hb.y,
                w: hb.w,
                h: hb.h,
            },
            attacker.x_fp,
            attacker.y_fp,
            attacker.facing_right,
        );
        if hurtboxes.iter().any(|h| rect.intersects(h)) {
            return true;
        }
    }
    false
}

fn sync_and_advance_nested_children(
    state: &mut Vec<NestedChildRuntimeState>,
    parent_source_frame: u32,
    defs: &[crate::assets::NestedChildDef],
) {
    let mut active_ids: Vec<u32> = Vec::new();
    for def in defs {
        let visible_now = def.placements.iter().any(|p| {
            p.visible
                && parent_source_frame >= p.parent_frame_start
                && parent_source_frame <= p.parent_frame_end
        });
        if visible_now {
            active_ids.push(def.sprite_id);
        }
    }
    active_ids.sort_unstable();
    active_ids.dedup();

    // Advance existing still-active cursors, remove exited ones, spawn new ones cleanly
    let mut next_state = Vec::with_capacity(active_ids.len());
    for sid in active_ids {
        let Some(def) = defs.iter().find(|d| d.sprite_id == sid) else {
            continue;
        };
        if let Some(existing) = state.iter().find(|s| s.sprite_id == sid) {
            let mut cur = existing.clone();
            if !cur.stopped {
                if def.stop_frame == Some(cur.frame) {
                    cur.stopped = true;
                } else {
                    cur.frame = if cur.frame >= def.total_frames {
                        1
                    } else {
                        cur.frame + 1
                    };
                }
            }
            next_state.push(cur);
        } else {
            next_state.push(NestedChildRuntimeState {
                sprite_id: sid,
                frame: 1,
                tick_in_frame: 0,
                stopped: def.stop_frame == Some(1),
            });
        }
    }
    *state = next_state;
}

impl MatchSimState {
    fn spawn_projectile_from_fire(
        &mut self,
        fighter_idx: usize,
        projectile_id: &str,
        params_json: &str,
        variants: &[LoadedCharacterAssets],
    ) {
        let f = &self.fighters[fighter_idx];
        let Some(assets) = variants.get(f.variant_index) else {
            return;
        };
        let stance_frame = f.active_stance_frame;
        let defs = assets.active_projectiles(stance_frame);
        let skills = assets.active_skills(stance_frame);
        self.spawn_projectile_with_source(
            f.id,
            f.variant_index,
            stance_frame,
            None,
            f.x_fp,
            f.y_fp,
            f.facing_right,
            defs,
            skills,
            projectile_id,
            params_json,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_projectile_with_source(
        &mut self,
        owner_fighter_id: u8,
        owner_variant_index: usize,
        owner_stance_frame: u16,
        owner_assist_index: Option<usize>,
        origin_x_fp: i32,
        origin_y_fp: i32,
        facing_right: bool,
        definitions: &ProjectilesFile,
        skills: &[SkillDef],
        projectile_id: &str,
        params_json: &str,
    ) {
        let Some(def) = definitions
            .projectiles
            .iter()
            .find(|p| p.id == projectile_id)
        else {
            return;
        };
        let parsed: serde_json::Value =
            serde_json::from_str(params_json).unwrap_or(serde_json::Value::Null);

        let parse_axis = |key: &str| -> (i32, i32, i32, i32) {
            let Some(v) = parsed.get(key) else {
                return (0, 0, i32::MAX, i32::MIN);
            };
            if let Some(n) = v.as_f64() {
                let s = (n * 256.0).round() as i32;
                return (s, 0, i32::MAX, i32::MIN);
            }
            let start = v
                .get("start")
                .and_then(|x| x.as_f64())
                .map(|x| (x * 256.0).round() as i32)
                .unwrap_or(0);
            let add = v
                .get("add")
                .and_then(|x| x.as_f64())
                .map(|x| (x * 2.0 * 256.0).round() as i32) // `Bullet.as`: addSpeed = add * 2
                .unwrap_or(0);
            let max_v = v
                .get("max")
                .and_then(|x| x.as_f64())
                .map(|x| (x * 256.0).round() as i32)
                .unwrap_or(i32::MAX);
            let min_v = v
                .get("min")
                .and_then(|x| x.as_f64())
                .map(|x| (x * 256.0).round() as i32)
                .unwrap_or(i32::MIN);
            (start, add, max_v, min_v)
        };

        let (vx_raw, ax_raw, max_x_raw, min_x_raw) = parse_axis("x");
        let (vy_fp, ay_fp, max_vy_fp, min_vy_fp) = parse_axis("y");
        let dir = if facing_right { 1 } else { -1 };
        let (vx_fp, ax_fp, min_vx_fp, max_vx_fp) = if facing_right {
            (vx_raw, ax_raw, min_x_raw, max_x_raw)
        } else {
            (
                -vx_raw,
                -ax_raw,
                if max_x_raw == i32::MAX {
                    i32::MIN
                } else {
                    -max_x_raw
                },
                if min_x_raw == i32::MIN {
                    i32::MAX
                } else {
                    -min_x_raw
                },
            )
        };

        let hold_secs = parsed.get("hold").and_then(|x| x.as_f64()).unwrap_or(60.0);
        let hold_ticks_left = (hold_secs * SIMULATION_HZ as f64).round() as i32;
        let hits_left = parsed.get("hits").and_then(|x| x.as_i64()).unwrap_or(1) as i32;
        let hp_max = parsed.get("hp").and_then(|x| x.as_i64()).unwrap_or(100) as i32;

        let ox_fp = (def.default_spawn_offset.x * FP_SCALE as f32).round() as i32;
        let oy_fp = (def.default_spawn_offset.y * FP_SCALE as f32).round() as i32;
        let sx_fp = (def.default_spawn_offset.scale_x * FP_SCALE as f32).round() as i32;
        let sy_fp = (def.default_spawn_offset.scale_y * FP_SCALE as f32).round() as i32;

        let skill_id = projectile_id.strip_suffix("atm").unwrap_or(projectile_id);
        let skill = skills
            .iter()
            .find(|s| s.id == projectile_id || s.id == skill_id)
            .cloned()
            .unwrap_or(SkillDef {
                id: skill_id.to_string(),
                power: 100,
                hit_type: 5,
                hit_x_fp: 5 * FP_SCALE,
                hit_y_fp: 0,
                hurt_time: 300,
                hurt_type: 1,
                is_break_def: false,
                slow_down_ms: 0,
            });

        let entity_id = self.next_entity_id;
        self.next_entity_id = self.next_entity_id.saturating_add(1);
        let x_fp = origin_x_fp + dir * ox_fp;
        let y_fp = origin_y_fp + oy_fp;

        self.projectiles.push(SkillEntityState {
            entity_id,
            owner_fighter_id,
            owner_variant_index,
            kind: SkillEntityKind::Projectile,
            projectile_id: projectile_id.to_string(),
            sprite_id: def.sprite_id,
            facing_right,
            x_fp,
            y_fp,
            vx_fp,
            vy_fp,
            ax_fp,
            ay_fp,
            max_vx_fp,
            min_vx_fp,
            max_vy_fp,
            min_vy_fp,
            damping_x_fp: 0,
            damping_y_fp: 0,
            g_fp: 0,
            is_apply_g: false,
            is_in_air: false,
            scale_x_fp: sx_fp,
            scale_y_fp: sy_fp,
            hold_ticks_left,
            hits_left,
            hp: hp_max,
            hp_max,
            hit_able: true,
            is_hit: false,
            timed_out: false,
            anim_frame: 1,
            anim_tick: 0,
            total_frames: def.total_frames,
            loop_start_frame: def.loop_start_frame,
            loop_trigger_frame: def.loop_trigger_frame,
            timeout_label_frame: def.timeout_label_frame,
            hit_label_frame: def.hit_label_frame.unwrap_or(def.total_frames),
            local_hit_area: def.default_hit_area.unwrap_or(RectI32 {
                x: -20,
                y: -20,
                w: 40,
                h: 40,
            }),
            skill: ProjectileHitSpec::from(&skill),
            hit_cooldown: 0,
            remove_requested: false,
            follow_target_x: false,
            follow_target_y: false,
            spawn_offset_x_fp: 0,
            spawn_offset_y_fp: 0,
            hit_target_checker: None,
            hit_target_action: None,
            playing: true,
            allow_cross_x: false,
            allow_cross_bottom: false,
            owner_stance_frame,
            is_touch_floor: false,
            touch_floor_action: None,
            owner_assist_index,
        });
        self.emit_audio(
            owner_fighter_id,
            AudioCueKind::ProjectileSpawn,
            None,
            format!("sfx:fire:{projectile_id}"),
        );
    }

    fn spawn_attacker_from_event(
        &mut self,
        fighter_idx: usize,
        attacker_id: &str,
        source_frame: u32,
        params_json: &str,
        variants: &[LoadedCharacterAssets],
    ) {
        let f = &self.fighters[fighter_idx];
        let Some(assets) = variants.get(f.variant_index) else {
            return;
        };
        let stance_frame = f.active_stance_frame;
        let defs = assets.active_projectiles(stance_frame);
        let skills = assets.active_skills(stance_frame);
        self.spawn_attacker_with_source(
            f.id,
            f.variant_index,
            stance_frame,
            None,
            f.x_fp,
            f.y_fp,
            f.facing_right,
            defs,
            skills,
            attacker_id,
            source_frame,
            params_json,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_attacker_with_source(
        &mut self,
        owner_fighter_id: u8,
        owner_variant_index: usize,
        owner_stance_frame: u16,
        owner_assist_index: Option<usize>,
        origin_x_fp: i32,
        origin_y_fp: i32,
        facing_right: bool,
        definitions: &ProjectilesFile,
        skills: &[SkillDef],
        attacker_id: &str,
        source_frame: u32,
        params_json: &str,
    ) {
        let placement = match definitions.attacker_placements.get(attacker_id) {
            Some(frames) => {
                let Some(place) = frames.get(&source_frame) else {
                    return;
                };
                Some(place)
            }
            None => None,
        };
        let definition = match placement {
            Some(place) => definitions.attacker(attacker_id, place.sprite_id),
            None => definitions.attackers.iter().find(|a| a.id == attacker_id),
        };
        let Some(def) = definition else { return };
        let original_defaults = AttackerSpawnParams {
            apply_g: true,
            ..Default::default()
        };
        let fallback = if placement.is_some() {
            &original_defaults
        } else {
            &def.spawn_params
        };
        let spawn_params = AttackerSpawnParams::from_json_with_fallback(params_json, fallback);

        let dir = if facing_right { 1 } else { -1 };
        let opp_idx = 1 - (owner_fighter_id as usize).min(1);
        let opp = &self.fighters[opp_idx];
        let ox_fp = if spawn_params.move_to_target_x || spawn_params.has_offset_x {
            (spawn_params.offset_x * FP_SCALE as f32).round() as i32
        } else {
            placement.map_or_else(
                || (def.default_spawn_offset.x * FP_SCALE as f32).round() as i32,
                |p| p.x_fp,
            )
        };
        let oy_fp = if spawn_params.move_to_target_y || spawn_params.has_offset_y {
            (spawn_params.offset_y * FP_SCALE as f32).round() as i32
        } else {
            placement.map_or_else(
                || (def.default_spawn_offset.y * FP_SCALE as f32).round() as i32,
                |p| p.y_fp,
            )
        };
        let mut x_fp = if spawn_params.move_to_target_x {
            let mut tx = opp.x_fp + dir * ox_fp;
            if let Some([rmin, rmax]) = spawn_params.range_x {
                let min_fp = (rmin * FP_SCALE as f32).round() as i32;
                let max_fp = (rmax * FP_SCALE as f32).round() as i32;
                let rel = (tx - origin_x_fp) * dir;
                if rel < min_fp {
                    tx = origin_x_fp + dir * min_fp;
                } else if rel > max_fp {
                    tx = origin_x_fp + dir * max_fp;
                }
            }
            tx
        } else {
            origin_x_fp + dir * ox_fp
        };
        let mut y_fp = if spawn_params.move_to_target_y {
            let mut ty = opp.y_fp + oy_fp;
            if let Some([rmin, rmax]) = spawn_params.range_y {
                let min_fp = (rmin * FP_SCALE as f32).round() as i32;
                let max_fp = (rmax * FP_SCALE as f32).round() as i32;
                let rel = ty - origin_y_fp;
                if rel < min_fp {
                    ty = opp.y_fp + min_fp;
                } else if rel > max_fp {
                    ty = opp.y_fp + max_fp;
                }
            }
            ty
        } else {
            origin_y_fp + oy_fp
        };
        x_fp = x_fp.clamp(
            self.stage.wall_left_fp() - 120 * FP_SCALE,
            self.stage.wall_right_fp() + 120 * FP_SCALE,
        );
        y_fp = y_fp.min(self.stage.player_bottom_fp);

        let skill = skills
            .iter()
            .find(|s| s.id == attacker_id)
            .cloned()
            .unwrap_or(SkillDef {
                id: attacker_id.to_string(),
                power: 40,
                hit_type: 1,
                hit_x_fp: 3 * FP_SCALE,
                hit_y_fp: 0,
                hurt_time: 300,
                hurt_type: 0,
                is_break_def: false,
                slow_down_ms: 0,
            });

        let entity_id = self.next_entity_id;
        self.next_entity_id = self.next_entity_id.saturating_add(1);
        let apply_g = spawn_params.apply_g;

        self.projectiles.push(SkillEntityState {
            entity_id,
            owner_fighter_id,
            owner_variant_index,
            kind: SkillEntityKind::Attacker,
            projectile_id: attacker_id.to_string(),
            sprite_id: def.sprite_id,
            facing_right,
            x_fp,
            y_fp,
            vx_fp: 0,
            vy_fp: 0,
            ax_fp: 0,
            ay_fp: 0,
            max_vx_fp: i32::MAX,
            min_vx_fp: i32::MIN,
            max_vy_fp: i32::MAX,
            min_vy_fp: i32::MIN,
            damping_x_fp: 0,
            damping_y_fp: 0,
            g_fp: 0,
            is_apply_g: apply_g,
            is_in_air: y_fp < self.stage.player_bottom_fp,
            scale_x_fp: FP_SCALE,
            scale_y_fp: FP_SCALE,
            hold_ticks_left: 0,
            hits_left: 99,
            hp: 9999,
            hp_max: 9999,
            hit_able: true,
            is_hit: false,
            timed_out: false,
            anim_frame: 1,
            anim_tick: 0,
            total_frames: def.total_frames,
            loop_start_frame: 1,
            loop_trigger_frame: None,
            timeout_label_frame: None,
            hit_label_frame: def.total_frames,
            local_hit_area: RectI32 {
                x: -20,
                y: -20,
                w: 40,
                h: 40,
            },
            skill: ProjectileHitSpec::from(&skill),
            hit_cooldown: 0,
            remove_requested: false,
            follow_target_x: spawn_params.follow_target_x,
            follow_target_y: spawn_params.follow_target_y,
            spawn_offset_x_fp: ox_fp,
            spawn_offset_y_fp: oy_fp,
            hit_target_checker: None,
            hit_target_action: None,
            playing: true,
            allow_cross_x: false,
            allow_cross_bottom: false,
            owner_stance_frame,
            is_touch_floor: false,
            touch_floor_action: None,
            owner_assist_index,
        });
    }

    pub fn eval_just_hit(
        fighters: &[FighterSimState; 2],
        fighter_idx: usize,
        hit_id: &str,
        include_defense: bool,
    ) -> bool {
        let opp = &fighters[1 - fighter_idx];
        if let Some(hid) = opp.last_hurt_hit_id.as_deref() {
            hid == hit_id
        } else if include_defense {
            opp.last_defense_hit_id.as_deref() == Some(hit_id)
        } else {
            false
        }
    }

    pub fn eval_target_in_range(
        fighters: &[FighterSimState; 2],
        fighter_idx: usize,
        x_min_fp: Option<i32>,
        x_max_fp: Option<i32>,
        y_min_fp: Option<i32>,
        y_max_fp: Option<i32>,
    ) -> bool {
        let me = &fighters[fighter_idx];
        let opp = &fighters[1 - fighter_idx];
        let dx_fp = if me.facing_right {
            opp.x_fp - me.x_fp
        } else {
            me.x_fp - opp.x_fp
        };
        let dy_fp = opp.y_fp - me.y_fp;
        let x_ok = match (x_min_fp, x_max_fp) {
            (Some(lo), Some(hi)) => dx_fp >= lo && dx_fp <= hi,
            _ => true,
        };
        let y_ok = match (y_min_fp, y_max_fp) {
            (Some(lo), Some(hi)) => dy_fp >= lo && dy_fp <= hi,
            _ => true,
        };
        x_ok && y_ok
    }

    fn apply_timeline_event(
        &mut self,
        fighter_idx: usize,
        ev: &TypedAnimationEvent,
        variants: &[LoadedCharacterAssets],
    ) {
        self.apply_timeline_event_inner(fighter_idx, ev, variants, 0);
    }

    fn apply_timeline_event_inner(
        &mut self,
        fighter_idx: usize,
        ev: &TypedAnimationEvent,
        variants: &[LoadedCharacterAssets],
        depth: usize,
    ) {
        if depth >= MAX_CONDITION_EVAL_DEPTH {
            return;
        }
        if let TypedAnimationEvent::Conditional { condition, event } = ev {
            if eval_fighter_condition_full(
                &self.fighters,
                &self.projectiles,
                variants,
                fighter_idx,
                condition,
                0,
            ) {
                self.apply_timeline_event_inner(fighter_idx, event, variants, depth + 1);
            }
            return;
        }
        if let TypedAnimationEvent::SwitchInternalStance { target_root_frame } = ev {
            let base_root = variants
                .get(self.fighters[fighter_idx].variant_index)
                .map(|v| v.character.root_frame)
                .unwrap_or(1);
            let new_stance = if *target_root_frame == base_root {
                0
            } else {
                *target_root_frame
            };
            let cur_stance = self.fighters[fighter_idx].active_stance_frame;
            if new_stance == cur_stance {
                return;
            }
            let Some(assets) = variants.get(self.fighters[fighter_idx].variant_index) else {
                return;
            };
            if new_stance != 0 && assets.active_stance(new_stance).is_none() {
                return;
            }
            Self::clear_move_target_for_fighter(&mut self.fighters, fighter_idx);
            let enter_events: Vec<crate::assets::RawAnimationEvent>;
            {
                let f = &mut self.fighters[fighter_idx];
                f.active_stance_frame = new_stance;
                let st = assets.active_movement(new_stance);
                let cl = assets.active_clips(new_stance);
                f.jump_times_left = st.jump_times;
                f.air_hit_times_left = st.air_hit_times;
                f.reset_transient_action_slots();
                f.last_hurt_hit_id = None;
                f.last_defense_hit_id = None;
                if f.is_in_air {
                    f.is_apply_g = true;
                    f.enter_fall(cl);
                } else {
                    f.enter_idle(st, cl, false);
                }
                if let Some(stance_def) = assets.active_stance(new_stance) {
                    f.is_steel_body = stance_def.start_steel_body;
                    enter_events = stance_def.enter_events.clone();
                } else {
                    f.is_steel_body = false;
                    f.is_super_steel_body = false;
                    enter_events = Vec::new();
                }
            }
            for raw_ev in &enter_events {
                let typed = TypedAnimationEvent::from_raw(raw_ev);
                self.apply_timeline_event_inner(fighter_idx, &typed, variants, depth + 1);
            }
            return;
        }
        if let TypedAnimationEvent::SetBeHitFlag(flag) = ev {
            self.fighters[fighter_idx].stance_be_hit = *flag;
            return;
        }
        if matches!(ev, TypedAnimationEvent::SetDefense) {
            self.fighters[fighter_idx].cancel_windows.defense = true;
            return;
        }
        if matches!(ev, TypedAnimationEvent::SetMove) {
            self.fighters[fighter_idx].cancel_windows.move_cancel = true;
            return;
        }
        if let TypedAnimationEvent::FireProjectile {
            projectile_id,
            params_json,
        } = ev
        {
            self.spawn_projectile_from_fire(fighter_idx, projectile_id, params_json, variants);
            return;
        }
        if let TypedAnimationEvent::SpawnAttacker {
            source_frame,
            attacker_id,
            params_json,
        } = ev
        {
            self.spawn_attacker_from_event(
                fighter_idx,
                attacker_id,
                *source_frame,
                params_json,
                variants,
            );
            return;
        }
        if let TypedAnimationEvent::BishaFreeze { face_id, .. } = ev {
            self.freeze_owner = Some(fighter_idx as u8);
            self.freeze_face_id = Some(face_id.clone());
            self.emit_audio(
                fighter_idx as u8,
                AudioCueKind::BishaFreeze,
                None,
                format!("sfx:bisha:{face_id}"),
            );
            return;
        }
        if matches!(ev, TypedAnimationEvent::EndBisha) {
            if self.freeze_owner == Some(fighter_idx as u8) {
                self.freeze_owner = None;
                self.freeze_face_id = None;
            }
            return;
        }
        if let TypedAnimationEvent::MoveTarget {
            follow_mc,
            x_fp,
            y_fp,
            has_speed,
            speed_x_fp,
            speed_y_fp,
        } = ev
        {
            let target_idx = 1 - fighter_idx;
            let prev_target_apply_g = self.fighters[fighter_idx]
                .move_target
                .as_ref()
                .map(|m| m.prev_target_apply_g)
                .unwrap_or(self.fighters[target_idx].is_apply_g);
            self.fighters[target_idx].vx_fp = 0;
            self.fighters[target_idx].vy_fp = 0;
            self.fighters[target_idx].is_apply_g = false;
            self.fighters[fighter_idx].move_target = Some(MoveTargetState {
                target_idx: target_idx as u8,
                follow_mc: follow_mc.clone(),
                x_fp: *x_fp,
                y_fp: *y_fp,
                has_speed: *has_speed,
                speed_x_fp: *speed_x_fp,
                speed_y_fp: *speed_y_fp,
                prev_target_apply_g,
            });
            return;
        }
        if let TypedAnimationEvent::SetTargetApplyG(apply) = ev {
            let target_idx = 1 - fighter_idx;
            self.fighters[target_idx].is_apply_g = *apply;
            if !*apply {
                if let Some(mt) = self.fighters[fighter_idx].move_target.as_mut() {
                    mt.prev_target_apply_g = false;
                }
            } else {
                self.fighters[target_idx].g_fp = G_ON_FLOOR_FP;
            }
            return;
        }
        if let TypedAnimationEvent::SetTargetVelocity { vx_fp, vy_fp } = ev {
            let target_idx = 1 - fighter_idx;
            if self.fighters[target_idx].state != CharacterMoveState::Dead {
                let tgt = &mut self.fighters[target_idx];
                tgt.vx_fp = *vx_fp;
                tgt.vy_fp = *vy_fp;
                tgt.damping_x_fp = 0;
                tgt.damping_y_fp = 0;
            }
            return;
        }
        if let TypedAnimationEvent::SetTargetDamping { dx_fp, dy_fp } = ev {
            let target_idx = 1 - fighter_idx;
            if self.fighters[target_idx].state != CharacterMoveState::Dead {
                let tgt = &mut self.fighters[target_idx];
                tgt.damping_x_fp = *dx_fp;
                tgt.damping_y_fp = *dy_fp;
            }
            return;
        }
        if let TypedAnimationEvent::HurtFly { vx_fp, vy_fp } = ev {
            Self::clear_move_target_for_fighter(&mut self.fighters, fighter_idx);
            let f = &mut self.fighters[fighter_idx];
            if f.state != CharacterMoveState::Dead {
                let dir = if f.facing_right { 1 } else { -1 };
                let world_vx = *vx_fp * dir;
                f.state = CharacterMoveState::HurtFlying;
                f.vx_fp = world_vx;
                f.vy_fp = *vy_fp;
                if *vy_fp < 0 {
                    f.is_touch_floor = false;
                    f.is_touch_bottom = false;
                    f.is_in_air = true;
                }
                f.damping_x_fp = 0;
                f.damping_y_fp = 128; // `0.5 * FP_SCALE` (`FighterMC.playHurtFly`)
                f.hurt_fly_state = 1;
                f.hurt_fly_frame = if *vy_fp > 5 * FP_SCALE || f.is_in_air {
                    0
                } else {
                    15
                };
                f.hurt_down_frame = 0;
                f.is_apply_g = true;
                f.reset_transient_action_slots();
                f.active_skill_id = None;
                if world_vx != 0 {
                    f.facing_right = world_vx < 0;
                }
                if let Some(assets) = variants.get(f.variant_index) {
                    if let Some(idx) = find_clip(assets.active_clips(f.active_stance_frame), "击飞")
                    {
                        f.anim.go_frame(idx, false, true);
                    }
                }
            }
            return;
        }
        if let TypedAnimationEvent::AddTargetQi { delta } = ev {
            let target_idx = 1 - fighter_idx;
            let tgt = &mut self.fighters[target_idx];
            tgt.qi = (tgt.qi + *delta).clamp(0, tgt.qi_max);
            return;
        }
        if matches!(ev, TypedAnimationEvent::TransferTargetQiToSelf) {
            let target_idx = 1 - fighter_idx;
            let stolen = self.fighters[target_idx].qi.max(0);
            self.fighters[target_idx].qi = 0;
            self.fighters[fighter_idx].add_qi(stolen);
            return;
        }
        if let TypedAnimationEvent::BindAttackerAlias {
            alias,
            attacker_name,
        } = ev
        {
            let owner_id = self.fighters[fighter_idx].id;
            if let Some(p) = self.projectiles.iter().find(|p| {
                !p.remove_requested
                    && p.kind == SkillEntityKind::Attacker
                    && p.owner_fighter_id == owner_id
                    && p.projectile_id == *attacker_name
            }) {
                self.fighters[fighter_idx]
                    .attacker_aliases
                    .insert(alias.clone(), p.entity_id);
            } else {
                self.fighters[fighter_idx].attacker_aliases.remove(alias);
            }
            return;
        }
        if let TypedAnimationEvent::AttackerControl {
            attacker_name,
            alias,
            action,
        } = ev
        {
            let owner_id = self.fighters[fighter_idx].id;
            let opp_x_fp = self.fighters[1 - fighter_idx].x_fp;
            let opp_y_fp = self.fighters[1 - fighter_idx].y_fp;
            let target_idx = if let Some(al) = alias.as_deref() {
                if let Some(&eid) = self.fighters[fighter_idx].attacker_aliases.get(al) {
                    self.projectiles.iter().position(|p| {
                        !p.remove_requested
                            && p.kind == SkillEntityKind::Attacker
                            && p.owner_fighter_id == owner_id
                            && p.entity_id == eid
                    })
                } else {
                    None
                }
            } else {
                self.projectiles.iter().position(|p| {
                    !p.remove_requested
                        && p.kind == SkillEntityKind::Attacker
                        && p.owner_fighter_id == owner_id
                        && p.projectile_id == *attacker_name
                })
            };
            if let Some(p_idx) = target_idx {
                let p = &mut self.projectiles[p_idx];
                let att_labels = variants.get(p.owner_variant_index).and_then(|v| {
                    v.active_projectiles(p.owner_stance_frame)
                        .attacker(&p.projectile_id, p.sprite_id)
                        .map(|a| &a.labels)
                });
                match action {
                    crate::animation::AttackerCommandAction::GotoAndPlay { label } => {
                        if let Some(&f) = att_labels.and_then(|m| m.get(label)) {
                            p.anim_frame = f;
                            p.anim_tick = 0;
                            p.playing = true;
                        }
                    }
                    crate::animation::AttackerCommandAction::GotoAndStop { label } => {
                        if let Some(&f) = att_labels.and_then(|m| m.get(label)) {
                            p.anim_frame = f;
                            p.anim_tick = 0;
                            p.playing = false;
                        }
                    }
                    crate::animation::AttackerCommandAction::Stop => {
                        p.playing = false;
                    }
                    crate::animation::AttackerCommandAction::RemoveSelf => {
                        p.remove_requested = true;
                    }
                    crate::animation::AttackerCommandAction::StopFollowTarget => {
                        p.follow_target_x = false;
                        p.follow_target_y = false;
                    }
                    crate::animation::AttackerCommandAction::SetCrossMap(enabled) => {
                        p.allow_cross_x = *enabled;
                        p.allow_cross_bottom = *enabled;
                    }
                    crate::animation::AttackerCommandAction::MoveToTarget { dx_fp, dy_fp } => {
                        let dir = if p.facing_right { 1 } else { -1 };
                        if let Some(dx) = dx_fp {
                            p.x_fp = opp_x_fp + *dx * dir;
                        }
                        if let Some(dy) = dy_fp {
                            p.y_fp = opp_y_fp + *dy;
                        }
                    }
                }
            }
            return;
        }
        if matches!(ev, TypedAnimationEvent::ClearMoveTarget) {
            Self::clear_move_target_for_fighter(&mut self.fighters, fighter_idx);
            return;
        }
        if matches!(ev, TypedAnimationEvent::EndAct) {
            {
                let f = &mut self.fighters[fighter_idx];
                f.cancel_windows.clear();
                f.is_steel_body = false;
                f.is_super_steel_body = false;
                f.hit_target_checker = None;
                f.hit_target_action = None;
                f.touch_floor_action = None;
                f.touch_floor_break_act = false;
                f.hurt_action = None;
            }
            Self::clear_move_target_for_fighter(&mut self.fighters, fighter_idx);
            return;
        }
        if matches!(ev, TypedAnimationEvent::Idle) {
            Self::clear_move_target_for_fighter(&mut self.fighters, fighter_idx);
        }

        if let TypedAnimationEvent::SlowDown { duration_ms } = ev {
            self.trigger_slow_down(384, *duration_ms);
            return;
        }
        let opp_idx = 1 - fighter_idx;
        let opp_x_fp = self.fighters[opp_idx].x_fp;
        let opp_y_fp = self.fighters[opp_idx].y_fp;
        let opp_hurt_id = self.fighters[opp_idx].last_hurt_hit_id.clone();
        let opp_def_id = self.fighters[opp_idx].last_defense_hit_id.clone();
        let stage_wall_l = self.stage.wall_left_fp();
        let stage_wall_r = self.stage.wall_right_fp();
        let stage_bottom_fp = self.stage.player_bottom_fp;
        let match_fighting = self.phase == MatchPhase::Fighting;
        let f = &mut self.fighters[fighter_idx];
        let Some(assets) = variants.get(f.variant_index) else {
            return;
        };
        let stance_frame = f.active_stance_frame;
        let transformations = &assets.character.transformations;
        let stats = assets.active_movement(stance_frame);
        let clips = assets.active_clips(stance_frame);
        let dir = if f.facing_right { 1 } else { -1 };

        match ev {
            TypedAnimationEvent::Dash { speed_mult_fp } => {
                f.state = CharacterMoveState::Dashing;
                let eff_speed = f.effective_speed_fp(stats);
                f.vx_fp = dir * fp_mul(eff_speed, *speed_mult_fp);
                f.vy_fp = 0;
                f.damping_x_fp = 0;
                f.damping_y_fp = 0;
            }
            TypedAnimationEvent::DashStop { damping_rate_fp } => {
                f.damping_x_fp = fp_mul(f.vx_fp.abs(), *damping_rate_fp);
                f.is_allow_be_hit = true;
                f.state = if f.is_in_air {
                    CharacterMoveState::Falling
                } else {
                    CharacterMoveState::Idle
                };
            }
            TypedAnimationEvent::Move { vx_fp, vy_fp } => {
                f.vx_fp = dir * *vx_fp;
                f.vy_fp = *vy_fp;
                f.damping_x_fp = 0;
                f.damping_y_fp = 0;
            }
            TypedAnimationEvent::MovePercent { px_fp, py_fp } => {
                let eff_speed = f.effective_speed_fp(stats);
                f.vx_fp = dir * fp_mul(eff_speed, *px_fp);
                f.vy_fp = fp_mul(eff_speed, *py_fp);
                f.damping_x_fp = 0;
                f.damping_y_fp = 0;
            }
            TypedAnimationEvent::Damping { dx_fp, dy_fp } => {
                f.damping_x_fp = *dx_fp;
                f.damping_y_fp = *dy_fp;
            }
            TypedAnimationEvent::DampingPercent { px_fp, py_fp } => {
                let eff_speed = f.effective_speed_fp(stats);
                f.damping_x_fp = fp_mul(eff_speed, *px_fp);
                f.damping_y_fp = fp_mul(eff_speed, *py_fp);
            }
            TypedAnimationEvent::StopMove => {
                f.vx_fp = 0;
                f.vy_fp = 0;
                f.damping_x_fp = 0;
                f.damping_y_fp = 0;
            }
            TypedAnimationEvent::SetApplyG(flag) => {
                f.is_apply_g = *flag;
                if !*flag {
                    f.g_fp = 0;
                }
            }
            TypedAnimationEvent::AddQi(amount) => {
                f.add_qi(*amount);
            }
            TypedAnimationEvent::SetSteelBody { enabled, is_super } => {
                f.is_steel_body = *enabled;
                f.is_super_steel_body = *enabled && *is_super;
            }
            TypedAnimationEvent::SetHitTarget {
                checker,
                target_clip,
            } => {
                f.hit_target_checker = Some(checker.clone());
                f.hit_target_action = Some(target_clip.clone());
            }
            TypedAnimationEvent::SetTouchFloor {
                target_clip,
                break_act,
            } => {
                f.touch_floor_action = Some(target_clip.clone());
                f.touch_floor_break_act = *break_act;
            }
            TypedAnimationEvent::SetCross(flag) => {
                f.is_cross = *flag;
            }
            TypedAnimationEvent::SetDirectToTarget => {
                if opp_x_fp != f.x_fp {
                    f.facing_right = opp_x_fp >= f.x_fp;
                }
            }
            TypedAnimationEvent::MoveToTarget {
                dx_fp,
                dy_fp,
                fix_side,
            } => {
                // AS3 `FighterCtrler.as:528-568`
                if let Some(dx) = dx_fp {
                    let cur_dir = if f.facing_right { 1 } else { -1 };
                    let mut target_x = opp_x_fp + dx * cur_dir;
                    if *dx > 0 {
                        if (opp_x_fp - stage_wall_l) < *dx {
                            target_x = opp_x_fp + *dx;
                        } else if (stage_wall_r - opp_x_fp) < *dx {
                            target_x = opp_x_fp - *dx;
                        }
                    }
                    f.x_fp = target_x.clamp(stage_wall_l, stage_wall_r);
                }
                if let Some(dy) = dy_fp {
                    f.y_fp = (opp_y_fp + dy).min(stage_bottom_fp);
                }
                if *fix_side && f.x_fp != opp_x_fp {
                    f.facing_right = f.x_fp < opp_x_fp;
                }
            }
            TypedAnimationEvent::MoveOnce { dx_fp, dy_fp } => {
                f.x_fp = (f.x_fp + *dx_fp * dir).clamp(stage_wall_l, stage_wall_r);
                f.y_fp = (f.y_fp + *dy_fp).min(stage_bottom_fp);
            }
            TypedAnimationEvent::SetActionSlot { slot, value } => match slot.as_str() {
                "skill1" => f.cancel_windows.skill1 = value.clone(),
                "skill2" => f.cancel_windows.skill2 = value.clone(),
                "attack" => f.cancel_windows.attack = value.clone(),
                "zhao1" => f.cancel_windows.zhao1 = value.is_some(),
                "zhao2" => f.cancel_windows.zhao2 = value.is_some(),
                "zhao3" => f.cancel_windows.zhao3 = value.is_some(),
                "catch1" => f.cancel_windows.catch1 = value.clone(),
                "catch2" => f.cancel_windows.catch2 = value.clone(),
                "hurtAction" => f.hurt_action = value.clone(),
                "bisha" => f.cancel_windows.bisha = value.clone(),
                "bishaUP" => f.cancel_windows.bisha_up = value.clone(),
                "bishaSUPER" => f.cancel_windows.bisha_super = value.clone(),
                "attackAIR" => f.cancel_windows.attack_air = value.clone(),
                "skillAIR" => f.cancel_windows.skill_air = value.clone(),
                "dash" => f.cancel_windows.dash = value.is_some(),
                "jump" => f.cancel_windows.jump = value.is_some(),
                "airMove" => f.cancel_windows.air_move = value.is_some(),
                _ => {}
            },
            TypedAnimationEvent::JustHitToPlay {
                hit_id,
                target_clip,
                else_idle,
                check_defense,
            } => {
                let confirmed = if let Some(hid) = opp_hurt_id.as_deref() {
                    hid == hit_id
                } else if *check_defense {
                    opp_def_id.as_deref() == Some(hit_id.as_str())
                } else {
                    false
                };
                if confirmed {
                    if let Some(idx) = find_clip(clips, target_clip) {
                        f.anim.go_frame(idx, true, true);
                    }
                } else if *else_idle {
                    f.enter_idle(stats, clips, false);
                }
            }
            TypedAnimationEvent::DoWanKai { target_frame } => {
                let target_id = transformations
                    .iter()
                    .find(|t| t.param == *target_frame || (*target_frame == 0 && t.param == 0))
                    .and_then(|t| t.target_character_id.as_deref());
                let resolved_idx =
                    target_id.and_then(|tid| variants.iter().position(|v| v.character.id == tid));
                if let Some(new_v_idx) = resolved_idx {
                    f.variant_index = new_v_idx;
                    if let Some(next_char) = variants.get(new_v_idx) {
                        // Mirror `FighterCtrler.initMc()` + `FighterMcCtrler.idle()` reset while keeping `_doingWankai` continuity
                        f.variant_id_hash = stable_character_id_hash(&next_char.character.id);
                        f.jump_times_left = next_char.character.movement.jump_times;
                        f.air_hit_times_left = next_char.character.movement.air_hit_times;
                        f.active_stance_frame = 0;
                        f.stance_be_hit = false;
                        f.reset_transient_action_slots();
                        f.is_steel_body = false;
                        f.is_super_steel_body = false;
                        f.is_apply_g = true;
                        f.last_hurt_hit_id = None;
                        f.last_defense_hit_id = None;
                        f.hit_vo_overrides.clear();
                        f.timeline_vars.clear();
                        f.attacker_aliases.clear();
                        f.speed_buff_delta_fp = 0;
                        f.speed_buff_ticks_left = 0;
                        f.speed_buff_active = false;
                        f.nested_children.clear();
                        if let Some(mt) = f.move_target.take() {
                            let tgt = (mt.target_idx as usize).min(1);
                            if tgt != fighter_idx {
                                self.fighters[tgt].is_apply_g = mt.prev_target_apply_g;
                            }
                        }
                        let f = &mut self.fighters[fighter_idx];
                        if let Some(intro_idx) = find_clip(&next_char.animations.clips, "开场") {
                            f.state = CharacterMoveState::WanKai;
                            f.is_allow_be_hit = false;
                            f.anim.go_frame(intro_idx, true, true);
                        } else if let Some(idle_idx) =
                            find_clip(&next_char.animations.clips, "站立")
                        {
                            f.state = CharacterMoveState::Idle;
                            f.is_allow_be_hit = true;
                            f.anim.go_frame(idle_idx, false, true);
                        }
                    }
                }
            }
            TypedAnimationEvent::EndWanKai => {
                if f.state == CharacterMoveState::WanKai {
                    f.enter_idle(stats, clips, false);
                }
            }
            TypedAnimationEvent::SetCancelWindow { kind, target } => match kind.as_str() {
                "setAttack" => {
                    f.cancel_windows.attack =
                        Some(target.clone().unwrap_or_else(|| "砍1".to_string()));
                }
                "setSkill1" => {
                    f.cancel_windows.skill1 =
                        Some(target.clone().unwrap_or_else(|| "砍技1".to_string()));
                }
                "setSkill2" => {
                    f.cancel_windows.skill2 =
                        Some(target.clone().unwrap_or_else(|| "砍技2".to_string()));
                }
                "setZhao1" => f.cancel_windows.zhao1 = true,
                "setZhao2" => f.cancel_windows.zhao2 = true,
                "setZhao3" => f.cancel_windows.zhao3 = true,
                "setCatch1" => {
                    f.cancel_windows.catch1 =
                        Some(target.clone().unwrap_or_else(|| "摔1".to_string()));
                }
                "setCatch2" => {
                    f.cancel_windows.catch2 =
                        Some(target.clone().unwrap_or_else(|| "摔2".to_string()));
                }
                "setBisha" => {
                    f.cancel_windows.bisha =
                        Some(target.clone().unwrap_or_else(|| "必杀".to_string()));
                }
                "setBishaUP" => {
                    f.cancel_windows.bisha_up =
                        Some(target.clone().unwrap_or_else(|| "上必杀".to_string()));
                }
                "setBishaSUPER" => {
                    f.cancel_windows.bisha_super =
                        Some(target.clone().unwrap_or_else(|| "超必杀".to_string()));
                }
                "setAttackAIR" => {
                    f.cancel_windows.attack_air =
                        Some(target.clone().unwrap_or_else(|| "跳砍".to_string()));
                }
                "setSkillAIR" => {
                    f.cancel_windows.skill_air =
                        Some(target.clone().unwrap_or_else(|| "跳招".to_string()));
                }
                "setDash" => f.cancel_windows.dash = true,
                "setJump" => f.cancel_windows.jump = true,
                "setAirMove" => f.cancel_windows.air_move = true,
                _ => {}
            },
            TypedAnimationEvent::Loop { target } => {
                if let Some(idx) = find_clip(clips, target) {
                    f.anim.go_frame(idx, true, true);
                }
            }
            TypedAnimationEvent::Idle => {
                if f.is_in_air {
                    f.is_apply_g = true;
                    f.enter_fall(clips);
                } else {
                    f.enter_idle(stats, clips, false);
                }
            }
            TypedAnimationEvent::ClearMoveTarget | TypedAnimationEvent::EndAct => {}
            TypedAnimationEvent::Stop => {
                f.anim.playing = false;
            }
            TypedAnimationEvent::GotoAndPlay { target } => {
                if let Some(idx) = find_clip(clips, target) {
                    f.anim.go_frame(idx, true, true);
                }
            }
            TypedAnimationEvent::GotoAndStop { target } => {
                if let Some(idx) = find_clip(clips, target) {
                    f.anim.go_frame(idx, false, true);
                }
            }
            TypedAnimationEvent::SetBishaAir { target, qi } => {
                if find_clip(clips, target).is_some() {
                    f.cancel_windows.bisha_air = Some((target.clone(), (*qi).max(0)));
                }
            }
            TypedAnimationEvent::SetHitVoField {
                hit_id,
                field,
                value,
            } => {
                let entry = f.hit_vo_overrides.entry(hit_id.clone()).or_default();
                match field.as_str() {
                    "hurtType" => entry.hurt_type = Some(*value),
                    "isBreakDef" => entry.is_break_def = Some(*value != 0),
                    _ => {}
                }
            }
            TypedAnimationEvent::SetHurtAction { target_clip } => {
                f.hurt_action = Some(target_clip.clone());
            }
            TypedAnimationEvent::AddHpPercent { percent_ppm } => {
                if match_fighting
                    && f.hp > 0
                    && f.state != CharacterMoveState::Dead
                    && *percent_ppm > 0
                {
                    let heal = ((f.hp_max as i64 * (*percent_ppm as i64)) / 1_000_000) as i32;
                    if heal > 0 {
                        f.hp = (f.hp + heal).min(f.hp_max);
                    }
                }
            }
            TypedAnimationEvent::LoseHp { amount } => {
                if match_fighting && f.hp > 0 && f.state != CharacterMoveState::Dead && *amount > 0
                {
                    f.hp = (f.hp - *amount).max(0);
                }
            }
            TypedAnimationEvent::LoseEnergy { amount_fp } => {
                if *amount_fp > 0 {
                    f.use_energy(*amount_fp);
                }
            }
            TypedAnimationEvent::AddEnergy { amount_fp } => {
                f.energy_fp = (f.energy_fp + *amount_fp).clamp(0, f.energy_max_fp);
                if f.energy_overload && f.energy_fp > 30 * FP_SCALE {
                    f.energy_overload = false;
                }
            }
            TypedAnimationEvent::SetAllAct => {
                f.cancel_windows.attack = Some("砍1".to_string());
                f.cancel_windows.skill1 = Some("砍技1".to_string());
                f.cancel_windows.skill2 = Some("砍技2".to_string());
                f.cancel_windows.zhao1 = true;
                f.cancel_windows.zhao2 = true;
                f.cancel_windows.zhao3 = true;
                f.cancel_windows.catch1 = Some("摔1".to_string());
                f.cancel_windows.catch2 = Some("摔2".to_string());
                f.cancel_windows.bisha = Some("必杀".to_string());
                f.cancel_windows.bisha_up = Some("上必杀".to_string());
                f.cancel_windows.bisha_super = Some("超必杀".to_string());
                f.cancel_windows.dash = true;
                f.cancel_windows.jump = true;
                f.cancel_windows.defense = true;
                f.cancel_windows.move_cancel = true;
            }
            TypedAnimationEvent::SpeedUp {
                delta_fp,
                duration_ticks,
            } => {
                f.speed_buff_delta_fp = *delta_fp;
                f.speed_buff_ticks_left = *duration_ticks;
                f.speed_buff_active = *duration_ticks > 0;
            }
            TypedAnimationEvent::DefineHitVo {
                hit_id,
                power,
                hit_type,
                hit_x_fp,
                hit_y_fp,
                hurt_time,
                hurt_type,
                is_break_def,
            } => {
                let entry = f.hit_vo_overrides.entry(hit_id.clone()).or_default();
                if let Some(v) = power {
                    entry.power = Some(*v);
                }
                if let Some(v) = hit_type {
                    entry.hit_type = Some(*v);
                }
                if let Some(v) = hit_x_fp {
                    entry.hit_x_fp = Some(*v);
                }
                if let Some(v) = hit_y_fp {
                    entry.hit_y_fp = Some(*v);
                }
                if let Some(v) = hurt_time {
                    entry.hurt_time = Some(*v);
                }
                if let Some(v) = hurt_type {
                    entry.hurt_type = Some(*v);
                }
                if let Some(v) = is_break_def {
                    entry.is_break_def = Some(*v);
                }
            }
            TypedAnimationEvent::SetTimelineVar { name, value } => {
                if name == "speedbuff" {
                    f.speed_buff_active = *value != 0;
                } else {
                    f.timeline_vars.insert(name.clone(), *value);
                }
            }
            TypedAnimationEvent::AddTimelineVar { name, delta } => {
                let entry = f.timeline_vars.entry(name.clone()).or_insert(0);
                *entry = entry.saturating_add(*delta);
            }
            TypedAnimationEvent::MoveOnceScaledVar {
                var_name,
                num,
                den,
                dy_fp,
            } => {
                let val = f.timeline_vars.get(var_name).copied().unwrap_or(0);
                let dx_fp =
                    ((val as i64 * *num as i64 * FP_SCALE as i64) / (*den).max(1) as i64) as i32;
                f.x_fp = (f.x_fp + dx_fp * dir).clamp(stage_wall_l, stage_wall_r);
                f.y_fp = (f.y_fp + *dy_fp).min(stage_bottom_fp);
            }
            TypedAnimationEvent::Conditional { .. }
            | TypedAnimationEvent::SwitchInternalStance { .. }
            | TypedAnimationEvent::SetBeHitFlag(_)
            | TypedAnimationEvent::SetDefense
            | TypedAnimationEvent::SetMove
            | TypedAnimationEvent::MoveTarget { .. }
            | TypedAnimationEvent::SetTargetApplyG(_)
            | TypedAnimationEvent::SetTargetVelocity { .. }
            | TypedAnimationEvent::SetTargetDamping { .. }
            | TypedAnimationEvent::HurtFly { .. }
            | TypedAnimationEvent::AddTargetQi { .. }
            | TypedAnimationEvent::TransferTargetQiToSelf
            | TypedAnimationEvent::BindAttackerAlias { .. }
            | TypedAnimationEvent::AttackerControl { .. }
            | TypedAnimationEvent::TargetInRange { .. }
            | TypedAnimationEvent::FireProjectile { .. }
            | TypedAnimationEvent::SpawnAttacker { .. }
            | TypedAnimationEvent::BishaFreeze { .. }
            | TypedAnimationEvent::EndBisha
            | TypedAnimationEvent::SlowDown { .. }
            | TypedAnimationEvent::JustHit { .. }
            | TypedAnimationEvent::GetTargetState
            | TypedAnimationEvent::VisualEffect { .. }
            | TypedAnimationEvent::AudioCue { .. }
            | TypedAnimationEvent::Unsupported { .. } => {}
        }
    }

    fn clear_move_target_for_fighter(fighters: &mut [FighterSimState; 2], caster_idx: usize) {
        if let Some(mt) = fighters[caster_idx].move_target.take() {
            let target_idx = (mt.target_idx as usize).min(1);
            fighters[target_idx].is_apply_g = mt.prev_target_apply_g;
        }
    }

    /// Execute `FighterMcCtrler.renderMoveTarget()` per 60 Hz tick while `move_target` is active.
    fn render_move_target_for_fighter(
        &mut self,
        caster_idx: usize,
        variants: &[LoadedCharacterAssets],
        speed_plus_fp: i32,
    ) {
        let Some(mt) = self.fighters[caster_idx].move_target.clone() else {
            return;
        };
        let target_idx = (mt.target_idx as usize).min(1);
        let caster = &self.fighters[caster_idx];
        let dir = if caster.facing_right { 1 } else { -1 };
        let (dest_x, dest_y) = if let Some(ref fm) = mt.follow_mc {
            let Some(assets) = variants.get(caster.variant_index) else {
                return;
            };
            let caster_clips = assets.active_clips(caster.active_stance_frame);
            let Some(clip) = caster_clips.get(caster.anim.clip_index) else {
                return;
            };
            let Some(sf) = caster.anim.current_source_frame(caster_clips) else {
                return;
            };
            let Some(sample) = clip
                .follow_anchors
                .get(fm)
                .and_then(|samples| samples.iter().find(|s| s.frame == sf))
            else {
                return;
            };
            (
                Some(caster.x_fp + sample.dx_fp * dir),
                Some(caster.y_fp + sample.dy_fp),
            )
        } else {
            (mt.x_fp, mt.y_fp)
        };

        let wall_l = self.stage.wall_left_fp();
        let wall_r = self.stage.wall_right_fp();
        let bottom_y = self.stage.player_bottom_fp;
        let tgt = &mut self.fighters[target_idx];
        if mt.has_speed {
            let sx = fp_mul(mt.speed_x_fp, speed_plus_fp);
            let sy = fp_mul(mt.speed_y_fp, speed_plus_fp);
            if sx > 0 {
                if let Some(dx) = dest_x {
                    if tgt.x_fp > dx + sx {
                        tgt.x_fp -= sx;
                    }
                    if tgt.x_fp < dx - sx {
                        tgt.x_fp += sx;
                    }
                }
            }
            if sy > 0 {
                if let Some(dy) = dest_y {
                    if tgt.y_fp > dy + sy {
                        tgt.vy_fp = -mt.speed_y_fp;
                        tgt.damping_y_fp = FP_SCALE;
                    }
                    if tgt.y_fp < dy - sy {
                        tgt.vy_fp = mt.speed_y_fp;
                        tgt.damping_y_fp = FP_SCALE;
                    }
                }
            }
        } else {
            if let Some(dx) = dest_x {
                tgt.x_fp = dx;
            }
            if let Some(dy) = dest_y {
                tgt.y_fp = dy;
            }
        }
        tgt.x_fp = tgt.x_fp.clamp(wall_l, wall_r);
        tgt.y_fp = tgt.y_fp.min(bottom_y);
    }
}

pub fn eval_fighter_condition(
    fighters: &[FighterSimState; 2],
    fighter_idx: usize,
    expr: &ConditionExpr,
    depth: usize,
) -> bool {
    eval_fighter_condition_with_entities(fighters, &[], fighter_idx, expr, depth)
}

pub fn eval_fighter_condition_with_entities(
    fighters: &[FighterSimState; 2],
    projectiles: &[SkillEntityState],
    fighter_idx: usize,
    expr: &ConditionExpr,
    depth: usize,
) -> bool {
    eval_fighter_condition_full(fighters, projectiles, &[], fighter_idx, expr, depth)
}

pub fn eval_fighter_condition_full(
    fighters: &[FighterSimState; 2],
    projectiles: &[SkillEntityState],
    variants: &[LoadedCharacterAssets],
    fighter_idx: usize,
    expr: &ConditionExpr,
    depth: usize,
) -> bool {
    if depth >= MAX_CONDITION_EVAL_DEPTH {
        return false;
    }
    match expr {
        ConditionExpr::JustHit {
            hit_id,
            include_defense,
        } => MatchSimState::eval_just_hit(fighters, fighter_idx, hit_id, *include_defense),
        ConditionExpr::TargetInRange {
            x_min_fp,
            x_max_fp,
            y_min_fp,
            y_max_fp,
        } => MatchSimState::eval_target_in_range(
            fighters,
            fighter_idx,
            *x_min_fp,
            *x_max_fp,
            *y_min_fp,
            *y_max_fp,
        ),
        ConditionExpr::TargetStateCmp { op, value } => {
            let st = fighters[1 - fighter_idx].as3_action_state();
            cmp_i32(st, *op, *value)
        }
        ConditionExpr::FighterHpCmp { op, value } => {
            let hp = fighters[fighter_idx].hp;
            cmp_i32(hp, *op, *value)
        }
        ConditionExpr::FighterEnergyCmp { op, value_fp } => {
            let e = fighters[fighter_idx].energy_fp;
            cmp_i32(e, *op, *value_fp)
        }
        ConditionExpr::FighterEnergyOverload => fighters[fighter_idx].energy_overload,
        ConditionExpr::FighterIsInAir => fighters[fighter_idx].is_in_air,
        ConditionExpr::FighterSpeedCmp { op, value_fp } => {
            let f = &fighters[fighter_idx];
            let speed_fp = variants
                .get(f.variant_index)
                .map(|v| f.effective_speed_fp(v.active_movement(f.active_stance_frame)))
                .unwrap_or_else(|| f.effective_speed_fp(&MovementStats::default()));
            cmp_i32(speed_fp, *op, *value_fp)
        }
        ConditionExpr::FighterBeHit => fighters[fighter_idx].stance_be_hit,
        ConditionExpr::OwnerActionStateCmp { op, value } => {
            let st = fighters[fighter_idx].as3_action_state();
            cmp_i32(st, *op, *value)
        }
        ConditionExpr::TargetQiCmp { op, value } => {
            let tqi = fighters[1 - fighter_idx].qi;
            cmp_i32(tqi, *op, *value)
        }
        ConditionExpr::TargetIsInAir => fighters[1 - fighter_idx].is_in_air,
        ConditionExpr::HasAttacker { name } => {
            let owner_id = fighters[fighter_idx].id;
            projectiles.iter().any(|p| {
                !p.remove_requested
                    && p.kind == SkillEntityKind::Attacker
                    && p.owner_fighter_id == owner_id
                    && p.projectile_id == *name
            })
        }
        ConditionExpr::SpeedBuffActive => fighters[fighter_idx].speed_buff_active,
        ConditionExpr::VarCmp { name, op, value } => {
            let cur = fighters[fighter_idx]
                .timeline_vars
                .get(name)
                .copied()
                .unwrap_or(0);
            cmp_i32(cur, *op, *value)
        }
        ConditionExpr::Not { expr } => !eval_fighter_condition_full(
            fighters,
            projectiles,
            variants,
            fighter_idx,
            expr,
            depth + 1,
        ),
        ConditionExpr::And { exprs } => exprs.iter().all(|e| {
            eval_fighter_condition_full(fighters, projectiles, variants, fighter_idx, e, depth + 1)
        }),
        ConditionExpr::Or { exprs } => exprs.iter().any(|e| {
            eval_fighter_condition_full(fighters, projectiles, variants, fighter_idx, e, depth + 1)
        }),
        ConditionExpr::UnknownUnsupported { .. } => false,
    }
}

#[inline]
fn cmp_i32(lhs: i32, op: CmpOp, rhs: i32) -> bool {
    match op {
        CmpOp::Eq => lhs == rhs,
        CmpOp::Ne => lhs != rhs,
        CmpOp::Lt => lhs < rhs,
        CmpOp::Le => lhs <= rhs,
        CmpOp::Gt => lhs > rhs,
        CmpOp::Ge => lhs >= rhs,
    }
}

fn find_clip(clips: &[AnimationClipData], label: &str) -> Option<usize> {
    clips.iter().position(|c| c.label == label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_point_and_num_wake_match_as3() {
        assert_eq!(fp_mul(8 * FP_SCALE, SPEED_PLUS_FP), 4 * FP_SCALE);
        assert_eq!(num_wake(-300, 128), -172);
        assert_eq!(num_wake(-100, 128), 0);
        assert_eq!(num_wake(100, 128), 0);
    }

    #[test]
    fn energy_and_qi_clamp_cleanly() {
        let mut f = FighterSimState::new(0, 0, 0, true);
        assert!(f.has_energy(20 * FP_SCALE, true));
        f.use_energy(120 * FP_SCALE);
        assert_eq!(f.energy_fp, 0);
        assert!(f.energy_overload);
        assert!(!f.has_energy(20 * FP_SCALE, true));

        f.add_qi(250);
        assert!(!f.use_qi(300));
        f.add_qi(100);
        assert_eq!(f.qi, 300);
        assert!(f.use_qi(300));
        assert_eq!(f.qi, 0);
    }
}
