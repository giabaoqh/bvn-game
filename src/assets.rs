//! Typed JSON deserialization and validation for Phase 2 native character assets.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const ANIMATION_FPS: u16 = 30;
pub const SIMULATION_FPS: u16 = 60;
pub const STAGE_WIDTH: i32 = 800;
pub const STAGE_HEIGHT: i32 = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointI32 {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RectI32 {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillDef {
    pub id: String,
    pub power: i32,
    #[serde(rename = "hitType")]
    pub hit_type: i32,
    #[serde(rename = "hitx", deserialize_with = "deserialize_to_fp256")]
    pub hit_x_fp: i32,
    #[serde(rename = "hity", deserialize_with = "deserialize_to_fp256")]
    pub hit_y_fp: i32,
    #[serde(rename = "hurtTime")]
    pub hurt_time: i32,
    #[serde(rename = "hurtType")]
    pub hurt_type: i32,
    #[serde(rename = "isBreakDef")]
    pub is_break_def: bool,
    /// AS3 `HitVO.slowDown` converted from seconds to integer milliseconds (`0` = disabled).
    #[serde(
        rename = "slowDown",
        default,
        deserialize_with = "deserialize_opt_seconds_to_ms"
    )]
    pub slow_down_ms: u32,
}

fn deserialize_opt_seconds_to_ms<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = serde_json::Value::deserialize(deserializer)?;
    if val.is_null() {
        return Ok(0);
    }
    let num = val
        .as_f64()
        .ok_or_else(|| serde::de::Error::custom("expected numeric slowDown value"))?;
    Ok((num.max(0.0) * 1000.0).round() as u32)
}

fn deserialize_to_fp256<'de, D>(deserializer: D) -> Result<i32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = serde_json::Value::deserialize(deserializer)?;
    let num = val
        .as_f64()
        .ok_or_else(|| serde::de::Error::custom("expected numeric hitx/hity value"))?;
    Ok((num * 256.0).round() as i32)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BgmRef {
    pub url: String,
    pub rate: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovementStats {
    #[serde(deserialize_with = "deserialize_to_fp256")]
    pub speed: i32,
    #[serde(deserialize_with = "deserialize_to_fp256")]
    pub jump_power: i32,
    #[serde(deserialize_with = "deserialize_to_fp256")]
    pub heavy: i32,
    pub jump_times: u8,
    pub air_hit_times: u8,
}

impl Default for MovementStats {
    /// Defaults from FighterMain.as (`speed = 6`, `jumpPower = 15`, `heavy = 2`, `jumpTimes = 2`, `airHitTimes = 1`).
    fn default() -> Self {
        Self {
            speed: 6 * 256,
            jump_power: 15 * 256,
            heavy: 2 * 256,
            jump_times: 2,
            air_hit_times: 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransformationDef {
    pub clip_label: String,
    pub frame: u32,
    pub param: i32,
    pub target_root_frame: u16,
    pub target_start_frame: u16,
    pub target_character_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterData {
    pub id: String,
    pub name: String,
    pub comic_type: u8,
    pub source_swf: String,
    pub start_frame: u16,
    pub root_frame: u16,
    pub sprite_id: u16,
    pub timeline_frames: u32,
    pub labels_count: u32,
    pub fps_animate: u16,
    pub fps_simulation: u16,
    #[serde(default)]
    pub defense_type: u8,
    #[serde(default)]
    pub movement: MovementStats,
    #[serde(default)]
    pub portrait_path: Option<String>,
    pub faces: BTreeMap<String, String>,
    pub bgm: Option<BgmRef>,
    pub skills: Vec<SkillDef>,
    #[serde(default)]
    pub transformations: Vec<TransformationDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub internal_stances: Vec<InternalStanceSummary>,
    #[serde(default)]
    pub gameplay_fingerprint_sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InternalStanceSummary {
    pub root_frame: u16,
    pub sprite_id: u32,
    pub name: String,
    #[serde(default)]
    pub gameplay_fingerprint_sha256: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConditionExpr {
    JustHit {
        hit_id: String,
        #[serde(default)]
        include_defense: bool,
    },
    TargetInRange {
        #[serde(default)]
        x_min_fp: Option<i32>,
        #[serde(default)]
        x_max_fp: Option<i32>,
        #[serde(default)]
        y_min_fp: Option<i32>,
        #[serde(default)]
        y_max_fp: Option<i32>,
    },
    TargetStateCmp {
        op: CmpOp,
        value: i32,
    },
    FighterHpCmp {
        op: CmpOp,
        value: i32,
    },
    FighterEnergyCmp {
        op: CmpOp,
        value_fp: i32,
    },
    FighterEnergyOverload,
    FighterIsInAir,
    FighterSpeedCmp {
        op: CmpOp,
        value_fp: i32,
    },
    FighterBeHit,
    OwnerActionStateCmp {
        op: CmpOp,
        value: i32,
    },
    TargetQiCmp {
        op: CmpOp,
        value: i32,
    },
    TargetIsInAir,
    HasAttacker {
        name: String,
    },
    SpeedBuffActive,
    VarCmp {
        name: String,
        op: CmpOp,
        value: i32,
    },
    Not {
        expr: Box<ConditionExpr>,
    },
    And {
        exprs: Vec<ConditionExpr>,
    },
    Or {
        exprs: Vec<ConditionExpr>,
    },
    UnknownUnsupported {
        raw: String,
    },
}

impl ConditionExpr {
    pub fn contains_unsupported(&self) -> bool {
        match self {
            Self::UnknownUnsupported { .. } => true,
            Self::Not { expr } => expr.contains_unsupported(),
            Self::And { exprs } | Self::Or { exprs } => {
                exprs.iter().any(Self::contains_unsupported)
            }
            Self::JustHit { .. }
            | Self::TargetInRange { .. }
            | Self::TargetStateCmp { .. }
            | Self::FighterHpCmp { .. }
            | Self::FighterEnergyCmp { .. }
            | Self::FighterEnergyOverload
            | Self::FighterIsInAir
            | Self::FighterSpeedCmp { .. }
            | Self::FighterBeHit
            | Self::OwnerActionStateCmp { .. }
            | Self::TargetQiCmp { .. }
            | Self::TargetIsInAir
            | Self::HasAttacker { .. }
            | Self::SpeedBuffActive
            | Self::VarCmp { .. } => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawAnimationEvent {
    pub frame: u32,
    pub controller: String,
    pub method: String,
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<ConditionExpr>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowAnchorSample {
    pub frame: u32,
    pub dx_fp: i32,
    pub dy_fp: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimationClipData {
    pub label: String,
    pub start_frame: u32,
    pub end_frame: u32,
    pub frame_count: u32,
    pub fps: u16,
    pub duration_ticks_60hz: u32,
    pub loop_behavior: String,
    pub loop_target: Option<String>,
    pub frames: Vec<u32>,
    pub events: Vec<RawAnimationEvent>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub follow_anchors: BTreeMap<String, Vec<FollowAnchorSample>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimationsFile {
    #[serde(default)]
    pub stopped_entry_frames: Vec<u32>,
    pub character_id: String,
    pub fps: u16,
    pub union_visual_bounds: Option<RectI32>,
    pub frame_visual_bounds: BTreeMap<String, RectI32>,
    pub clips: Vec<AnimationClipData>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasPageInfo {
    pub page: usize,
    pub file: String,
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasFrameEntry {
    pub empty: bool,
    pub hash: Option<String>,
    pub w: u32,
    pub h: u32,
    pub pivot_x: i32,
    pub pivot_y: i32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub page: Option<usize>,
    pub x: u32,
    pub y: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasFile {
    pub character_id: String,
    pub max_page_size: u32,
    pub padding: u32,
    pub canvas_origin: PointI32,
    pub pages: Vec<AtlasPageInfo>,
    pub frames: BTreeMap<String, AtlasFrameEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HitboxRect {
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameCollision {
    pub hurtboxes: Vec<RectI32>,
    pub hitboxes: Vec<HitboxRect>,
    pub ai_sensors: Vec<RectI32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub check_rects: Vec<HitboxRect>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollisionFile {
    pub character_id: String,
    pub coordinate_space: String,
    pub frames: BTreeMap<String, FrameCollision>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversionReport {
    pub character_id: String,
    pub expected_frames: u32,
    pub exported_frames: u32,
    pub missing_frames: Vec<u32>,
    pub empty_frames: Vec<u32>,
    pub unique_sprites: u32,
    pub deduplicated_frames: u32,
    pub atlas_pages: usize,
    pub total_atlas_bytes: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SpawnOffsetDef {
    pub x: f32,
    pub y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectileDef {
    pub id: String,
    pub sprite_id: u32,
    pub total_frames: u32,
    pub fps: u16,
    pub labels: BTreeMap<String, u32>,
    pub loop_start_frame: u32,
    pub loop_trigger_frame: Option<u32>,
    #[serde(default)]
    pub timeout_label_frame: Option<u32>,
    pub hit_label_frame: Option<u32>,
    pub default_spawn_offset: SpawnOffsetDef,
    pub default_hit_area: Option<RectI32>,
    pub hit_areas_by_frame: BTreeMap<String, RectI32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AttackerSpawnParams {
    #[serde(default)]
    pub move_to_target_x: bool,
    #[serde(default)]
    pub move_to_target_y: bool,
    #[serde(default)]
    pub has_offset_x: bool,
    #[serde(default)]
    pub has_offset_y: bool,
    #[serde(default)]
    pub offset_x: f32,
    #[serde(default)]
    pub offset_y: f32,
    #[serde(default)]
    pub follow_target_x: bool,
    #[serde(default)]
    pub follow_target_y: bool,
    #[serde(default = "default_true")]
    pub apply_g: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range_x: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range_y: Option<[f32; 2]>,
}

impl AttackerSpawnParams {
    /// Parse per-call `$mc_ctrler.addAttacker(id, {...})` JSON overrides using `fallback` defaults.
    pub fn from_json_with_fallback(raw: &str, fallback: &Self) -> Self {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "{}" || trimmed == "null" {
            return fallback.clone();
        }
        let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            return fallback.clone();
        };
        let Some(obj) = val.as_object() else {
            return fallback.clone();
        };
        let mut out = Self {
            apply_g: obj.get("applyG").and_then(|v| v.as_bool()).unwrap_or(true),
            ..Default::default()
        };
        let parse_axis = |key: &str,
                          mtt: &mut bool,
                          ft: &mut bool,
                          has_off: &mut bool,
                          off: &mut f32,
                          rng: &mut Option<[f32; 2]>| {
            let Some(v) = obj.get(key) else { return };
            if let Some(num) = v.as_f64() {
                *has_off = true;
                *off = num as f32;
            } else if let Some(ax) = v.as_object() {
                *mtt = ax
                    .get("moveToTarget")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false);
                *ft = ax
                    .get("followTarget")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false);
                if let Some(o) = ax.get("offset").and_then(|x| x.as_f64()) {
                    *has_off = true;
                    *off = o as f32;
                }
                if let Some(arr) = ax.get("range").and_then(|x| x.as_array()) {
                    if arr.len() == 2 {
                        if let (Some(a), Some(b)) = (arr[0].as_f64(), arr[1].as_f64()) {
                            *rng = Some([a as f32, b as f32]);
                        }
                    }
                }
            }
        };
        parse_axis(
            "x",
            &mut out.move_to_target_x,
            &mut out.follow_target_x,
            &mut out.has_offset_x,
            &mut out.offset_x,
            &mut out.range_x,
        );
        parse_axis(
            "y",
            &mut out.move_to_target_y,
            &mut out.follow_target_y,
            &mut out.has_offset_y,
            &mut out.offset_y,
            &mut out.range_y,
        );
        out
    }
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttackerTimelineEvent {
    pub frame: u32,
    pub method: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<ConditionExpr>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttackerDef {
    pub id: String,
    pub sprite_id: u32,
    pub total_frames: u32,
    pub fps: u16,
    #[serde(default)]
    pub labels: BTreeMap<String, u32>,
    #[serde(default)]
    pub spawn_params: AttackerSpawnParams,
    #[serde(default)]
    pub timeline_events: Vec<AttackerTimelineEvent>,
    #[serde(default)]
    pub default_spawn_offset: SpawnOffsetDef,
    #[serde(default)]
    pub hitboxes_by_frame: BTreeMap<String, Vec<HitboxRect>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub check_rects_by_frame: BTreeMap<String, Vec<HitboxRect>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttackerPlacement {
    pub sprite_id: u32,
    pub x_fp: i32,
    pub y_fp: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectilesFile {
    pub character_id: String,
    pub projectiles: Vec<ProjectileDef>,
    #[serde(default)]
    pub attackers: Vec<AttackerDef>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attacker_placements: BTreeMap<String, BTreeMap<u32, AttackerPlacement>>,
}

impl ProjectilesFile {
    pub fn attacker(&self, name: &str, sprite_id: u32) -> Option<&AttackerDef> {
        self.attackers
            .iter()
            .find(|a| a.id == name && a.sprite_id == sprite_id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubSpriteAtlas {
    pub sprite_id: u32,
    pub total_frames: u32,
    pub canvas_origin: PointI32,
    pub frames: BTreeMap<String, AtlasFrameEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubAtlasFile {
    pub character_id: String,
    pub max_page_size: u32,
    pub padding: u32,
    pub pages: Vec<AtlasPageInfo>,
    pub sprites: BTreeMap<String, SubSpriteAtlas>,
    pub missing_frames: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NestedMatrix2D {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NestedColorTransform {
    pub r_mult: f32,
    pub g_mult: f32,
    pub b_mult: f32,
    pub a_mult: f32,
    pub r_add: i32,
    pub g_add: i32,
    pub b_add: i32,
    pub a_add: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NestedPlacement {
    pub depth: u32,
    pub name: Option<String>,
    pub parent_frame_start: u32,
    pub parent_frame_end: u32,
    pub visible: bool,
    #[serde(default)]
    pub replaces_parent: bool,
    pub matrix: NestedMatrix2D,
    pub color_transform: NestedColorTransform,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NestedChildDef {
    pub sprite_id: u32,
    pub total_frames: u32,
    pub fps: u16,
    pub labels: BTreeMap<String, String>,
    pub stop_frame: Option<u32>,
    #[serde(rename = "loop")]
    pub loops: bool,
    pub placements: Vec<NestedPlacement>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NestedAnimationsFile {
    pub character_id: String,
    pub parent_sprite_id: u32,
    pub children: Vec<NestedChildDef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineSoundCue {
    pub frame: u32,
    pub swf_sound_id: u32,
    pub stop: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceDefs {
    pub hurt: Vec<String>,
    pub hurt_fly: Vec<String>,
    pub die: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundCuesFile {
    pub character_id: String,
    pub sprite_id: u16,
    pub timeline_cues: Vec<TimelineSoundCue>,
    pub voices: VoiceDefs,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InternalStanceDef {
    pub root_frame: u16,
    pub sprite_id: u32,
    pub name: String,
    #[serde(default)]
    pub start_steel_body: bool,
    #[serde(default)]
    pub defense_type: u8,
    #[serde(default)]
    pub movement: MovementStats,
    #[serde(default)]
    pub skills: Vec<SkillDef>,
    #[serde(default)]
    pub clips: Vec<AnimationClipData>,
    #[serde(default)]
    pub enter_events: Vec<RawAnimationEvent>,
    pub collision: CollisionFile,
    pub atlas: AtlasFile,
    #[serde(default)]
    pub projectiles: ProjectilesFile,
    #[serde(default)]
    pub projectile_atlas: Option<SubAtlasFile>,
    #[serde(default)]
    pub sound_cues: SoundCuesFile,
    #[serde(default)]
    pub gameplay_fingerprint_sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InternalStancesFile {
    pub character_id: String,
    #[serde(default)]
    pub stances: Vec<InternalStanceDef>,
}

#[derive(Clone, Debug)]
pub struct LoadedCharacterAssets {
    pub root_dir: PathBuf,
    pub character: CharacterData,
    pub animations: AnimationsFile,
    pub atlas: AtlasFile,
    pub collision: CollisionFile,
    pub report: ConversionReport,
    pub projectiles: ProjectilesFile,
    pub projectile_atlas: Option<SubAtlasFile>,
    pub nested_animations: NestedAnimationsFile,
    pub nested_atlas: Option<SubAtlasFile>,
    pub sound_cues: SoundCuesFile,
    pub internal_stances: Vec<InternalStanceDef>,
    pub warnings: Vec<String>,
}

impl LoadedCharacterAssets {
    /// Resolve an active non-base internal stance (`0` or `character.root_frame` means base stance).
    pub fn active_stance(&self, stance_frame: u16) -> Option<&InternalStanceDef> {
        if stance_frame == 0 || stance_frame == self.character.root_frame {
            None
        } else {
            self.internal_stances
                .iter()
                .find(|s| s.root_frame == stance_frame)
        }
    }

    pub fn active_movement(&self, stance_frame: u16) -> &MovementStats {
        self.active_stance(stance_frame)
            .map(|s| &s.movement)
            .unwrap_or(&self.character.movement)
    }

    pub fn active_defense_type(&self, stance_frame: u16) -> u8 {
        self.active_stance(stance_frame)
            .map(|s| s.defense_type)
            .unwrap_or(self.character.defense_type)
    }

    pub fn active_clips(&self, stance_frame: u16) -> &[AnimationClipData] {
        self.active_stance(stance_frame)
            .map(|s| s.clips.as_slice())
            .unwrap_or(self.animations.clips.as_slice())
    }

    pub fn active_skills(&self, stance_frame: u16) -> &[SkillDef] {
        self.active_stance(stance_frame)
            .map(|s| s.skills.as_slice())
            .unwrap_or(self.character.skills.as_slice())
    }

    pub fn active_collision(&self, stance_frame: u16) -> &CollisionFile {
        self.active_stance(stance_frame)
            .map(|s| &s.collision)
            .unwrap_or(&self.collision)
    }

    pub fn active_atlas(&self, stance_frame: u16) -> &AtlasFile {
        self.active_stance(stance_frame)
            .map(|s| &s.atlas)
            .unwrap_or(&self.atlas)
    }

    pub fn active_projectiles(&self, stance_frame: u16) -> &ProjectilesFile {
        self.active_stance(stance_frame)
            .map(|s| &s.projectiles)
            .unwrap_or(&self.projectiles)
    }

    pub fn active_projectile_atlas(&self, stance_frame: u16) -> Option<&SubAtlasFile> {
        match self.active_stance(stance_frame) {
            Some(s) => s.projectile_atlas.as_ref(),
            None => self.projectile_atlas.as_ref(),
        }
    }

    pub fn active_sound_cues(&self, stance_frame: u16) -> &SoundCuesFile {
        self.active_stance(stance_frame)
            .map(|s| &s.sound_cues)
            .unwrap_or(&self.sound_cues)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssetLoadError {
    MissingFile(String),
    IoError(String),
    ParseError(String),
    ValidationError(String),
}

impl std::fmt::Display for AssetLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingFile(p) => write!(f, "missing asset file: {p}"),
            Self::IoError(e) => write!(f, "asset I/O error: {e}"),
            Self::ParseError(e) => write!(f, "JSON parse error: {e}"),
            Self::ValidationError(e) => write!(f, "asset validation error: {e}"),
        }
    }
}

impl std::error::Error for AssetLoadError {}

pub fn read_json_file<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, AssetLoadError> {
    if !path.is_file() {
        return Err(AssetLoadError::MissingFile(path.display().to_string()));
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| AssetLoadError::IoError(format!("{}: {e}", path.display())))?;
    serde_json::from_str(&raw)
        .map_err(|e| AssetLoadError::ParseError(format!("{}: {e}", path.display())))
}

pub fn validate_sub_atlas(
    sub: &SubAtlasFile,
    char_dir: &Path,
    character_id: &str,
    kind: &str,
) -> Result<(), AssetLoadError> {
    if !sub.missing_frames.is_empty() {
        return Err(AssetLoadError::ValidationError(format!(
            "{character_id} {kind} reports {} missing frames",
            sub.missing_frames.len()
        )));
    }
    for (idx, page) in sub.pages.iter().enumerate() {
        if page.page != idx {
            return Err(AssetLoadError::ValidationError(format!(
                "{character_id} {kind} page index mismatch"
            )));
        }
        let png_path = char_dir.join(&page.file);
        if !png_path.is_file() {
            return Err(AssetLoadError::MissingFile(png_path.display().to_string()));
        }
    }
    for (skey, sp) in &sub.sprites {
        for (fk, frame) in &sp.frames {
            if frame.empty {
                continue;
            }
            let page_idx = frame.page.ok_or_else(|| {
                AssetLoadError::ValidationError(format!(
                    "{character_id} {kind} {skey}/{fk} has no page"
                ))
            })?;
            let page = sub.pages.get(page_idx).ok_or_else(|| {
                AssetLoadError::ValidationError(format!(
                    "{character_id} {kind} {skey}/{fk} references invalid page {page_idx}"
                ))
            })?;
            if frame.w == 0
                || frame.h == 0
                || frame.x + frame.w > page.width
                || frame.y + frame.h > page.height
            {
                return Err(AssetLoadError::ValidationError(format!(
                    "{character_id} {kind} {skey}/{fk} rect out of bounds"
                )));
            }
        }
    }
    Ok(())
}

/// Load and validate all Phase 2 + Phase 4C JSON files and PNG page presence for one character.
pub fn load_character_assets(char_dir: &Path) -> Result<LoadedCharacterAssets, AssetLoadError> {
    let character: CharacterData = read_json_file(&char_dir.join("character.json"))?;
    let animations: AnimationsFile = read_json_file(&char_dir.join("animations.json"))?;
    let atlas: AtlasFile = read_json_file(&char_dir.join("atlas.json"))?;
    let collision: CollisionFile = read_json_file(&char_dir.join("collision.json"))?;
    let report: ConversionReport = read_json_file(&char_dir.join("conversion_report.json"))?;

    if animations.character_id != character.id
        || atlas.character_id != character.id
        || collision.character_id != character.id
        || report.character_id != character.id
    {
        return Err(AssetLoadError::ValidationError(format!(
            "character_id mismatch inside {}",
            char_dir.display()
        )));
    }

    if !report.missing_frames.is_empty() {
        return Err(AssetLoadError::ValidationError(format!(
            "{} reports {} missing frames",
            character.id,
            report.missing_frames.len()
        )));
    }

    if atlas.pages.is_empty() {
        return Err(AssetLoadError::ValidationError(format!(
            "{} has 0 atlas pages",
            character.id
        )));
    }

    for (idx, page) in atlas.pages.iter().enumerate() {
        if page.page != idx {
            return Err(AssetLoadError::ValidationError(format!(
                "{} atlas page index mismatch: expected {idx}, got {}",
                character.id, page.page
            )));
        }
        let png_path = char_dir.join(&page.file);
        if !png_path.is_file() {
            return Err(AssetLoadError::MissingFile(png_path.display().to_string()));
        }
    }

    for (frame_key, frame) in &atlas.frames {
        if frame.empty {
            continue;
        }
        let page_idx = frame.page.ok_or_else(|| {
            AssetLoadError::ValidationError(format!(
                "{} frame {frame_key} is non-empty but has no page",
                character.id
            ))
        })?;
        let page = atlas.pages.get(page_idx).ok_or_else(|| {
            AssetLoadError::ValidationError(format!(
                "{} frame {frame_key} references missing page {page_idx}",
                character.id
            ))
        })?;
        if frame.w == 0
            || frame.h == 0
            || frame.x + frame.w > page.width
            || frame.y + frame.h > page.height
        {
            return Err(AssetLoadError::ValidationError(format!(
                "{} frame {frame_key} rect ({},{},{}x{}) out of page {} bounds ({}x{})",
                character.id, frame.x, frame.y, frame.w, frame.h, page_idx, page.width, page.height
            )));
        }
    }

    for clip in &animations.clips {
        if clip.frames.is_empty() {
            return Err(AssetLoadError::ValidationError(format!(
                "{} clip '{}' has 0 frames",
                character.id, clip.label
            )));
        }
        for frame_id in &clip.frames {
            if !atlas.frames.contains_key(&frame_id.to_string()) {
                return Err(AssetLoadError::ValidationError(format!(
                    "{} clip '{}' references missing frame {frame_id}",
                    character.id, clip.label
                )));
            }
        }
    }

    let mut warnings = Vec::new();
    if !report.empty_frames.is_empty() {
        warnings.push(format!(
            "{}: {} intentional empty SWF display-list frames ({:?})",
            character.id,
            report.empty_frames.len(),
            report.empty_frames
        ));
    }

    let proj_path = char_dir.join("projectiles.json");
    let projectiles: ProjectilesFile = if proj_path.is_file() {
        read_json_file(&proj_path)?
    } else {
        ProjectilesFile::default()
    };

    let proj_atlas_path = char_dir.join("projectile_atlas.json");
    let projectile_atlas: Option<SubAtlasFile> = if proj_atlas_path.is_file() {
        let sub: SubAtlasFile = read_json_file(&proj_atlas_path)?;
        validate_sub_atlas(&sub, char_dir, &character.id, "projectile_atlas")?;
        Some(sub)
    } else {
        None
    };

    let nested_path = char_dir.join("nested_animations.json");
    let nested_animations: NestedAnimationsFile = if nested_path.is_file() {
        read_json_file(&nested_path)?
    } else {
        warnings.push(format!(
            "{}: nested_animations.json not found; nested child clips disabled",
            character.id
        ));
        NestedAnimationsFile::default()
    };

    let nested_atlas_path = char_dir.join("nested_atlas.json");
    let nested_atlas: Option<SubAtlasFile> = if nested_atlas_path.is_file() {
        let sub: SubAtlasFile = read_json_file(&nested_atlas_path)?;
        validate_sub_atlas(&sub, char_dir, &character.id, "nested_atlas")?;
        Some(sub)
    } else {
        if !nested_animations.children.is_empty() {
            warnings.push(format!(
                "{}: nested_atlas.json missing despite {} nested children",
                character.id,
                nested_animations.children.len()
            ));
        }
        None
    };

    let sound_cues_path = char_dir.join("sound_cues.json");
    let sound_cues: SoundCuesFile = if sound_cues_path.is_file() {
        read_json_file(&sound_cues_path)?
    } else {
        SoundCuesFile::default()
    };

    let internal_stances_path = char_dir.join("internal_stances.json");
    let internal_stances: Vec<InternalStanceDef> = if internal_stances_path.is_file() {
        let parsed: InternalStancesFile = read_json_file(&internal_stances_path)?;
        if parsed.character_id != character.id {
            return Err(AssetLoadError::ValidationError(format!(
                "internal_stances character_id mismatch inside {}",
                char_dir.display()
            )));
        }
        for stance in &parsed.stances {
            for (idx, page) in stance.atlas.pages.iter().enumerate() {
                if page.page != idx {
                    return Err(AssetLoadError::ValidationError(format!(
                        "{} stance {} atlas page index mismatch",
                        character.id, stance.root_frame
                    )));
                }
                let png_path = char_dir.join(&page.file);
                if !png_path.is_file() {
                    return Err(AssetLoadError::MissingFile(png_path.display().to_string()));
                }
            }
            for (frame_key, frame) in &stance.atlas.frames {
                if frame.empty {
                    continue;
                }
                let page_idx = frame.page.ok_or_else(|| {
                    AssetLoadError::ValidationError(format!(
                        "{} stance {} frame {frame_key} has no page",
                        character.id, stance.root_frame
                    ))
                })?;
                let page = stance.atlas.pages.get(page_idx).ok_or_else(|| {
                    AssetLoadError::ValidationError(format!(
                        "{} stance {} frame {frame_key} references missing page {page_idx}",
                        character.id, stance.root_frame
                    ))
                })?;
                if frame.w == 0
                    || frame.h == 0
                    || frame.x + frame.w > page.width
                    || frame.y + frame.h > page.height
                {
                    return Err(AssetLoadError::ValidationError(format!(
                        "{} stance {} frame {frame_key} rect out of bounds",
                        character.id, stance.root_frame
                    )));
                }
            }
            for clip in &stance.clips {
                if clip.frames.is_empty() {
                    return Err(AssetLoadError::ValidationError(format!(
                        "{} stance {} clip '{}' has 0 frames",
                        character.id, stance.root_frame, clip.label
                    )));
                }
                for frame_id in &clip.frames {
                    if !stance.atlas.frames.contains_key(&frame_id.to_string()) {
                        return Err(AssetLoadError::ValidationError(format!(
                            "{} stance {} clip '{}' references missing frame {frame_id}",
                            character.id, stance.root_frame, clip.label
                        )));
                    }
                }
            }
            if let Some(sub) = stance.projectile_atlas.as_ref() {
                validate_sub_atlas(
                    sub,
                    char_dir,
                    &character.id,
                    &format!("stance_{}_projectile_atlas", stance.root_frame),
                )?;
            }
        }
        parsed.stances
    } else {
        Vec::new()
    };

    Ok(LoadedCharacterAssets {
        root_dir: char_dir.to_path_buf(),
        character,
        animations,
        atlas,
        collision,
        report,
        projectiles,
        projectile_atlas,
        nested_animations,
        nested_atlas,
        sound_cues,
        internal_stances,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_character_dir_returns_missing_file() {
        let err = load_character_assets(Path::new("nonexistent_char_dir_xyz"))
            .expect_err("should fail when character.json is missing");
        assert!(matches!(err, AssetLoadError::MissingFile(_)));
    }

    #[test]
    fn loads_ichigo_and_ichigo_bankai_if_generated() {
        for (cid, exp_sprite, exp_frames, exp_clips, exp_pages) in [
            ("ichigo", 1541, 1172, 38, 2),
            ("ichigo_bankai", 499, 1112, 44, 3),
        ] {
            let dir = Path::new("generated/characters").join(cid);
            if !dir.is_dir() {
                continue;
            }
            let loaded = load_character_assets(&dir).expect("valid Phase 2 native assets");
            assert_eq!(loaded.character.id, cid);
            assert_eq!(loaded.character.sprite_id, exp_sprite);
            assert_eq!(loaded.character.timeline_frames, exp_frames);
            assert_eq!(loaded.animations.clips.len(), exp_clips);
            assert_eq!(loaded.atlas.pages.len(), exp_pages);
            assert_eq!(loaded.character.fps_animate, ANIMATION_FPS);
            assert_eq!(loaded.character.fps_simulation, SIMULATION_FPS);
            if cid == "ichigo" {
                assert_eq!(loaded.character.movement.speed, 8 * 256);
                assert_eq!(loaded.character.movement.jump_power, 15 * 256);
            } else if cid == "ichigo_bankai" {
                assert_eq!(loaded.character.movement.speed, 12 * 256);
                assert_eq!(loaded.character.movement.jump_power, 17 * 256);
            }

            // Verify multi-page atlas distribution (frames exist on multiple pages)
            let used_pages: std::collections::BTreeSet<usize> = loaded
                .atlas
                .frames
                .values()
                .filter_map(|f| f.page)
                .collect();
            assert_eq!(used_pages.len(), exp_pages);

            // Verify Bankai empty frames are preserved as empty == true and fractional hity (-0.5) converts to -128 fp
            if cid == "ichigo_bankai" {
                for empty_f in [608_u32, 609, 610, 1112] {
                    let fe = &loaded.atlas.frames[&empty_f.to_string()];
                    assert!(fe.empty);
                    assert_eq!(fe.page, None);
                }
                let sbs = loaded
                    .character
                    .skills
                    .iter()
                    .find(|s| s.id == "sbs")
                    .expect("Bankai sbs skill exists");
                assert_eq!(sbs.hit_y_fp, -128);
            }
        }
    }

    #[test]
    fn rejects_out_of_bounds_atlas_rect() {
        let dir = std::env::temp_dir().join("bvn_test_bad_atlas_rect");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("atlas_0.png"), b"not-used-for-dims").unwrap();
        fs::write(
            dir.join("character.json"),
            r#"{"id":"x","name":"x","comic_type":0,"source_swf":"x.swf","start_frame":1,"root_frame":2,"sprite_id":1,"timeline_frames":1,"labels_count":1,"fps_animate":30,"fps_simulation":60,"faces":{},"bgm":null,"skills":[]}"#,
        ).unwrap();
        fs::write(
            dir.join("animations.json"),
            r#"{"character_id":"x","fps":30,"union_visual_bounds":null,"frame_visual_bounds":{},"clips":[{"label":"idle","start_frame":1,"end_frame":1,"frame_count":1,"fps":30,"duration_ticks_60hz":2,"loop_behavior":"none","loop_target":null,"frames":[1],"events":[]}]}"#,
        ).unwrap();
        fs::write(
            dir.join("atlas.json"),
            r#"{"character_id":"x","max_page_size":64,"padding":2,"canvas_origin":{"x":0,"y":0},"pages":[{"page":0,"file":"atlas_0.png","width":16,"height":16,"size_bytes":10}],"frames":{"1":{"empty":false,"hash":"a","w":32,"h":10,"pivot_x":0,"pivot_y":0,"offset_x":0,"offset_y":0,"page":0,"x":0,"y":0}}}"#,
        ).unwrap();
        fs::write(
            dir.join("collision.json"),
            r#"{"character_id":"x","coordinate_space":"character_origin_pixels","frames":{}}"#,
        )
        .unwrap();
        fs::write(
            dir.join("conversion_report.json"),
            r#"{"character_id":"x","expected_frames":1,"exported_frames":1,"missing_frames":[],"empty_frames":[],"unique_sprites":1,"deduplicated_frames":0,"atlas_pages":1,"total_atlas_bytes":10}"#,
        ).unwrap();

        let err = load_character_assets(&dir).expect_err("must reject rect exceeding page width");
        assert!(matches!(err, AssetLoadError::ValidationError(_)));
        let _ = fs::remove_dir_all(&dir);
    }
}
