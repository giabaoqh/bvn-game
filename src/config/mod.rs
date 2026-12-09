//! Match configuration bridge, persistent user settings (XDG), and Training mode options.
//! Strictly decoupled from deterministic `MatchSimState`.

use crate::assist::AssistRegistry;
use crate::character::{
    validate_transformation_graph, CharacterMetadataSummary, CharacterRegistry,
};
use crate::input::P2ControlMode;
use crate::simulation::{StageSimConfig, DEFAULT_ROUND_TIME_SECS, FP_SCALE, MATCH_STATE_VERSION};
use crate::stage::StageRegistry;
use bevy::prelude::*;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn fnv1a64_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Supported playable game modes in Phase 4E (no fake networking modes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GameModeKind {
    #[default]
    LocalMultiplayer,
    Training,
}

impl GameModeKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::LocalMultiplayer => "LOCAL VERSUS (2P)",
            Self::Training => "TRAINING MODE",
        }
    }
}

/// Round and match rules verified against BVN 3.5 `GameCtrl.as` (`SINGLE_VS_PEOPLE` / `TRAINING`) and `ConfigVO.as`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RoundRulesConfig {
    /// Number of round wins required to win the match (`2` = Best-of-3 in BVN 3.5; `0` = endless/training).
    pub wins_to_win: u8,
    /// Round timer in seconds (`60` default in `ConfigVO.as`; `-1` = unlimited).
    pub round_time_secs: i32,
    /// HP multiplier percentage (`100` = 1.0x = 1000 HP).
    pub hp_scale_pct: u16,
}

impl Default for RoundRulesConfig {
    fn default() -> Self {
        Self {
            wins_to_win: 2,
            round_time_secs: DEFAULT_ROUND_TIME_SECS,
            hp_scale_pct: 100,
        }
    }
}

impl RoundRulesConfig {
    pub fn for_mode(mode: GameModeKind) -> Self {
        match mode {
            GameModeKind::LocalMultiplayer => Self::default(),
            GameModeKind::Training => Self {
                wins_to_win: 0,
                round_time_secs: -1,
                hp_scale_pct: 100,
            },
        }
    }
}

/// Complete serializable, roll-back/netplay-ready match blueprint created by menus or CLI.
#[derive(Resource, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchConfig {
    pub schema_version: u32,
    pub mode: GameModeKind,
    pub p1_character_id: String,
    pub p2_character_id: String,
    pub p1_assist_id: Option<String>,
    pub p2_assist_id: Option<String>,
    pub stage_id: String,
    pub round_rules: RoundRulesConfig,
    pub seed: u64,
    pub asset_fingerprint: u64,
}

impl Default for MatchConfig {
    fn default() -> Self {
        Self {
            schema_version: MATCH_STATE_VERSION,
            mode: GameModeKind::LocalMultiplayer,
            p1_character_id: "ichigo".to_string(),
            p2_character_id: "naruto".to_string(),
            p1_assist_id: Some("kon".to_string()),
            p2_assist_id: Some("uryuu".to_string()),
            stage_id: "shuangji".to_string(),
            round_rules: RoundRulesConfig::default(),
            seed: 0x4256_4E33_3500_0001,
            asset_fingerprint: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedMatchSummary {
    pub p1_char_id: String,
    pub p2_char_id: String,
    pub stage_id: String,
    pub p1_assist_id: Option<String>,
    pub p2_assist_id: Option<String>,
    pub expected_fingerprint: u64,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatchConfigError {
    MissingCharacter(String),
    MissingStage(String),
    MissingAssist(String),
    InvalidRules(String),
    InvalidBundle(String),
    FingerprintMismatch { expected: u64, found: u64 },
    Serialization(String),
}

impl std::fmt::Display for MatchConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingCharacter(id) => write!(f, "Missing or unloaded character bundle: '{id}'"),
            Self::MissingStage(id) => write!(f, "Missing or invalid stage bundle: '{id}'"),
            Self::MissingAssist(id) => write!(f, "Missing or invalid assist bundle: '{id}'"),
            Self::InvalidRules(msg) => write!(f, "Invalid round rules: {msg}"),
            Self::InvalidBundle(msg) => write!(f, "Invalid asset bundle: {msg}"),
            Self::FingerprintMismatch { expected, found } => write!(
                f,
                "MatchConfig asset fingerprint mismatch (expected {expected:#018x}, found {found:#018x})"
            ),
            Self::Serialization(msg) => write!(f, "MatchConfig JSON error: {msg}"),
        }
    }
}

impl std::error::Error for MatchConfigError {}

/// Compute deterministic compatibility hash including full transitive transformation closures
/// from discovered character metadata summaries, stage metadata, assists, and round rules.
pub fn compute_config_fingerprint_with_closures(
    p1_meta: &CharacterMetadataSummary,
    p2_meta: &CharacterMetadataSummary,
    char_summaries: &[CharacterMetadataSummary],
    stage_id: &str,
    p1_assist_id: Option<&str>,
    p2_assist_id: Option<&str>,
    round_rules: &RoundRulesConfig,
) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= b as u64;
            *h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    let hash_char_closure = |h: &mut u64, root_meta: &CharacterMetadataSummary| {
        let closure_ids =
            MatchConfig::collect_required_character_ids(&root_meta.id, char_summaries);
        if closure_ids.is_empty() {
            mix(h, root_meta.id.as_bytes());
            mix(h, root_meta.gameplay_fingerprint_sha256.as_bytes());
        } else {
            for cid in closure_ids {
                if let Some(meta) = char_summaries.iter().find(|s| s.id == cid) {
                    mix(h, meta.id.as_bytes());
                    mix(h, meta.gameplay_fingerprint_sha256.as_bytes());
                    mix(h, b",");
                }
            }
        }
    };
    hash_char_closure(&mut h, p1_meta);
    mix(&mut h, b"|");
    hash_char_closure(&mut h, p2_meta);
    mix(&mut h, b"|");
    mix(&mut h, stage_id.as_bytes());
    mix(&mut h, b"|");
    mix(&mut h, p1_assist_id.unwrap_or("none").as_bytes());
    mix(&mut h, b"|");
    mix(&mut h, p2_assist_id.unwrap_or("none").as_bytes());
    h ^= round_rules.wins_to_win as u64;
    h = h.wrapping_mul(0x0000_0100_0000_01b3);
    h ^= round_rules.round_time_secs as u64;
    h ^ ((round_rules.hp_scale_pct as u64) << 16)
}

/// Compute deterministic compatibility hash from character metadata summaries, stage metadata, and assist manifest/ids.
pub fn compute_config_fingerprint(
    p1_meta: &CharacterMetadataSummary,
    p2_meta: &CharacterMetadataSummary,
    stage_id: &str,
    p1_assist_id: Option<&str>,
    p2_assist_id: Option<&str>,
    round_rules: &RoundRulesConfig,
) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    h ^= fnv1a64_str(&p1_meta.id);
    h = h.wrapping_mul(0x0000_0100_0000_01b3);
    h ^= fnv1a64_str(&p1_meta.gameplay_fingerprint_sha256);
    h = h.wrapping_mul(0x0000_0100_0000_01b3);
    h ^= fnv1a64_str(&p2_meta.id);
    h = h.wrapping_mul(0x0000_0100_0000_01b3);
    h ^= fnv1a64_str(&p2_meta.gameplay_fingerprint_sha256);
    h = h.wrapping_mul(0x0000_0100_0000_01b3);
    h ^= fnv1a64_str(stage_id);
    h = h.wrapping_mul(0x0000_0100_0000_01b3);
    h ^= fnv1a64_str(p1_assist_id.unwrap_or("none"));
    h = h.wrapping_mul(0x0000_0100_0000_01b3);
    h ^= fnv1a64_str(p2_assist_id.unwrap_or("none"));
    h = h.wrapping_mul(0x0000_0100_0000_01b3);
    h ^= round_rules.wins_to_win as u64;
    h = h.wrapping_mul(0x0000_0100_0000_01b3);
    h ^= round_rules.round_time_secs as u64;
    h ^ ((round_rules.hp_scale_pct as u64) << 16)
}

pub type ResolvedMatchTuple = (usize, usize, usize, Option<usize>, Option<usize>);

impl MatchConfig {
    pub fn to_json_string(&self) -> Result<String, MatchConfigError> {
        serde_json::to_string_pretty(self)
            .map_err(|e| MatchConfigError::Serialization(e.to_string()))
    }

    pub fn from_json_checked(raw: &str) -> Result<Self, MatchConfigError> {
        let cfg: Self = serde_json::from_str(raw)
            .map_err(|e| MatchConfigError::Serialization(e.to_string()))?;
        if cfg.schema_version != MATCH_STATE_VERSION {
            return Err(MatchConfigError::InvalidRules(format!(
                "unsupported schema_version {} (expected {})",
                cfg.schema_version, MATCH_STATE_VERSION
            )));
        }
        Ok(cfg)
    }

    /// Collect the character ID and its transitive transformation targets inside `summaries`.
    pub fn collect_required_character_ids(
        root_id: &str,
        summaries: &[CharacterMetadataSummary],
    ) -> Vec<String> {
        let mut out = Vec::new();
        let mut queue = vec![root_id.to_string()];
        while let Some(cur) = queue.pop() {
            if out.iter().any(|x| x == &cur) {
                continue;
            }
            if let Some(meta) = summaries.iter().find(|s| s.id == cur) {
                out.push(cur.clone());
                for tr in &meta.transformations {
                    if let Some(tid) = &tr.target_character_id {
                        if summaries.iter().any(|s| s.id == *tid) && !out.contains(tid) {
                            queue.push(tid.clone());
                        }
                    }
                }
            }
        }
        out
    }

    /// Validate against discovered metadata summaries + stage + assist registries without requiring full textures loaded yet.
    pub fn validate_against_catalog(
        &self,
        char_summaries: &[CharacterMetadataSummary],
        stages: &StageRegistry,
        assists: &AssistRegistry,
    ) -> Result<ValidatedMatchSummary, MatchConfigError> {
        if self.round_rules.hp_scale_pct == 0 || self.round_rules.hp_scale_pct > 500 {
            return Err(MatchConfigError::InvalidRules(format!(
                "hp_scale_pct {} out of valid range 1..=500",
                self.round_rules.hp_scale_pct
            )));
        }
        if self.round_rules.round_time_secs == 0 || self.round_rules.round_time_secs < -1 {
            return Err(MatchConfigError::InvalidRules(format!(
                "round_time_secs {} must be >0 or -1",
                self.round_rules.round_time_secs
            )));
        }
        let warnings = validate_transformation_graph(char_summaries, false)
            .map_err(|e| MatchConfigError::InvalidBundle(e.to_string()))?;

        let p1_meta = char_summaries
            .iter()
            .find(|c| c.id == self.p1_character_id)
            .ok_or_else(|| MatchConfigError::MissingCharacter(self.p1_character_id.clone()))?;
        let p2_meta = char_summaries
            .iter()
            .find(|c| c.id == self.p2_character_id)
            .ok_or_else(|| MatchConfigError::MissingCharacter(self.p2_character_id.clone()))?;

        let st = stages
            .get_by_id(&self.stage_id)
            .map(|x| x.1)
            .ok_or_else(|| MatchConfigError::MissingStage(self.stage_id.clone()))?;
        let sim_stage = StageSimConfig::from_stage(&st.stage, &st.floors);
        if sim_stage.right_fp <= sim_stage.left_fp + 60 * FP_SCALE {
            return Err(MatchConfigError::InvalidBundle(format!(
                "stage '{}' has invalid horizontal bounds",
                self.stage_id
            )));
        }

        if let Some(a1) = &self.p1_assist_id {
            if assists.get_by_id(a1).is_none() {
                return Err(MatchConfigError::MissingAssist(a1.clone()));
            }
        }
        if let Some(a2) = &self.p2_assist_id {
            if assists.get_by_id(a2).is_none() {
                return Err(MatchConfigError::MissingAssist(a2.clone()));
            }
        }

        let expected_fp = compute_config_fingerprint_with_closures(
            p1_meta,
            p2_meta,
            char_summaries,
            &self.stage_id,
            self.p1_assist_id.as_deref(),
            self.p2_assist_id.as_deref(),
            &self.round_rules,
        );
        if self.asset_fingerprint != 0 && self.asset_fingerprint != expected_fp {
            return Err(MatchConfigError::FingerprintMismatch {
                expected: expected_fp,
                found: self.asset_fingerprint,
            });
        }

        Ok(ValidatedMatchSummary {
            p1_char_id: p1_meta.id.clone(),
            p2_char_id: p2_meta.id.clone(),
            stage_id: self.stage_id.clone(),
            p1_assist_id: self.p1_assist_id.clone(),
            p2_assist_id: self.p2_assist_id.clone(),
            expected_fingerprint: expected_fp,
            warnings,
        })
    }

    /// Validate against a fully loaded `CharacterRegistry` (for example after `MatchLoading`).
    pub fn validate_loaded(
        &self,
        chars: &CharacterRegistry,
        stages: &StageRegistry,
        assists: &AssistRegistry,
    ) -> Result<ResolvedMatchTuple, MatchConfigError> {
        let _ = self.validate_against_catalog(&chars.summaries, stages, assists)?;
        let p1_idx = chars
            .index_of(&self.p1_character_id)
            .ok_or_else(|| MatchConfigError::MissingCharacter(self.p1_character_id.clone()))?;
        let p2_idx = chars
            .index_of(&self.p2_character_id)
            .ok_or_else(|| MatchConfigError::MissingCharacter(self.p2_character_id.clone()))?;
        let stage_idx = stages
            .index_of(&self.stage_id)
            .ok_or_else(|| MatchConfigError::MissingStage(self.stage_id.clone()))?;
        let p1_assist = match &self.p1_assist_id {
            Some(aid) => Some(
                assists
                    .index_of(aid)
                    .ok_or_else(|| MatchConfigError::MissingAssist(aid.clone()))?,
            ),
            None => None,
        };
        let p2_assist = match &self.p2_assist_id {
            Some(aid) => Some(
                assists
                    .index_of(aid)
                    .ok_or_else(|| MatchConfigError::MissingAssist(aid.clone()))?,
            ),
            None => None,
        };
        Ok((p1_idx, p2_idx, stage_idx, p1_assist, p2_assist))
    }
}

/// Authentic `select.xml` selection hierarchy classification (decoupled from `doWanKai` transform graph).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RosterSelectRole {
    /// Appears directly on `select.xml` root character-select grid.
    RootGrid,
    /// Appears on BOTH `select.xml` root grid AND a parent fighter's `moreFighter` submenu (e.g. `ichigo_bankai`, `naruto_oneTail`).
    DualListed,
    /// Only accessible inside a parent fighter's `moreFighter` submenu (e.g. `ichigo_vizored`, `naruto_fourTail`).
    SubmenuOnly,
    /// Legacy `_old` character listed under a parent fighter's `moreFighter` submenu (e.g. `deidara_old`).
    LegacyOldVariant,
    /// Internal form or unlinked NPC/boss entry excluded from playable character selection.
    ExcludedInternal,
}

impl RosterSelectRole {
    pub fn is_root_playable(self) -> bool {
        matches!(self, Self::RootGrid | Self::DualListed)
    }
}

/// Parent base character for `moreFighter` submenu/legacy entries per `imported/assets/config/select.xml`.
pub fn select_xml_submenu_parent(id: &str) -> Option<&'static str> {
    match id {
        "ichigo_bankai" | "ichigo_vizored_half" | "ichigo_vizored" => Some("ichigo"),
        "naruto_oneTail" | "naruto_fourTail" => Some("naruto"),
        "deidara_old" => Some("deidara"),
        "rukia_shikai" => Some("rukia"),
        "ogihci_bankai" => Some("ogihci"),
        "naruto_kurama" => Some("naruto_hermit"),
        "sasuke_mantra" => Some("sasuke"),
        "gaara_old" => Some("gaara"),
        "sasuke_susanoo_old" => Some("sasuke_susanoo"),
        "toushirou_bankai" => Some("toushirou"),
        "byakuya_bankai" => Some("byakuya"),
        "uryuu_ginreigojiaku" => Some("uryuu"),
        "lee_domen" => Some("lee"),
        "kakashi_kamui" => Some("kakashi"),
        "ulquiorra_resurreccion" => Some("ulquiorra"),
        "obito_trueColors" => Some("obito"),
        "pain_old" => Some("pain"),
        "kenshin_slash" => Some("kenshin"),
        "itachi_old" => Some("itachi"),
        _ => None,
    }
}

/// Classify a character ID using the original `select.xml` roster hierarchy rather than
/// inferring base-roster membership solely from `doWanKai` transformation targets.
pub fn classify_select_role(id: &str, summaries: &[CharacterMetadataSummary]) -> RosterSelectRole {
    if id == "minato" || id.contains("::") {
        return RosterSelectRole::ExcludedInternal;
    }
    if matches!(
        id,
        "ichigo_bankai"
            | "naruto_oneTail"
            | "rukia_shikai"
            | "byakuya_bankai"
            | "toushirou_bankai"
            | "sasuke_mantra"
            | "ogihci"
            | "obito_trueColors"
    ) {
        return RosterSelectRole::DualListed;
    }
    if id.ends_with("_old") {
        return RosterSelectRole::LegacyOldVariant;
    }
    if id == "sasuke_susanoo" {
        return RosterSelectRole::RootGrid;
    }
    if matches!(
        id,
        "ichigo_vizored"
            | "ichigo_vizored_half"
            | "naruto_fourTail"
            | "uryuu_ginreigojiaku"
            | "lee_domen"
            | "kakashi_kamui"
            | "naruto_kurama"
            | "ulquiorra_resurreccion"
            | "kenshin_slash"
            | "ogihci_bankai"
    ) {
        return RosterSelectRole::SubmenuOnly;
    }
    let is_transform_target = summaries.iter().any(|s| {
        s.transformations
            .iter()
            .any(|t| t.target_character_id.as_deref() == Some(id))
    });
    if is_transform_target {
        RosterSelectRole::SubmenuOnly
    } else {
        RosterSelectRole::RootGrid
    }
}

/// Deterministic random character pick filtered by optional `comic_type` (`0`=Bleach, `1`=Naruto, `None`=Any).
/// Selects from `select.xml` root-grid & dual-listed candidates (`RootGrid | DualListed`) when present,
/// excluding submenu-only, legacy `_old`, and internal entries.
pub fn resolve_random_character_id(
    summaries: &[CharacterMetadataSummary],
    comic_filter: Option<u8>,
    seed: u64,
) -> Option<String> {
    let root_candidates: Vec<&CharacterMetadataSummary> = summaries
        .iter()
        .filter(|s| {
            comic_filter.is_none_or(|c| s.comic_type == c)
                && classify_select_role(&s.id, summaries).is_root_playable()
        })
        .collect();
    if !root_candidates.is_empty() {
        let idx = (seed % root_candidates.len() as u64) as usize;
        return Some(root_candidates[idx].id.clone());
    }
    let fallback: Vec<&CharacterMetadataSummary> = summaries
        .iter()
        .filter(|s| {
            comic_filter.is_none_or(|c| s.comic_type == c)
                && classify_select_role(&s.id, summaries) != RosterSelectRole::ExcludedInternal
        })
        .collect();
    if !fallback.is_empty() {
        let idx = (seed % fallback.len() as u64) as usize;
        return Some(fallback[idx].id.clone());
    }
    summaries.first().map(|s| s.id.clone())
}

/// Graphics window configuration persisted in user settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowDisplayMode {
    #[default]
    Windowed,
    BorderlessFullscreen,
    Fullscreen,
}

impl WindowDisplayMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Windowed => "Windowed",
            Self::BorderlessFullscreen => "Borderless Fullscreen",
            Self::Fullscreen => "Fullscreen",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Windowed => Self::BorderlessFullscreen,
            Self::BorderlessFullscreen => Self::Fullscreen,
            Self::Fullscreen => Self::Windowed,
        }
    }
}

pub const RESOLUTION_PRESETS: [[u32; 2]; 7] = [
    [800, 600],
    [1024, 768],
    [1280, 720],
    [1366, 768],
    [1600, 900],
    [1920, 1080],
    [2560, 1440],
];

/// Actions per player mapped to keyboard bindings (`ConfigVO.as` defaults).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ControlAction {
    Up,
    Down,
    Left,
    Right,
    Attack,
    Jump,
    Dash,
    Skill,
    Bisha,
    Assist,
}

impl ControlAction {
    pub const ALL: [Self; 10] = [
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::Attack,
        Self::Jump,
        Self::Dash,
        Self::Skill,
        Self::Bisha,
        Self::Assist,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Up => "Up (W)",
            Self::Down => "Down / Guard (S)",
            Self::Left => "Left (A)",
            Self::Right => "Right (D)",
            Self::Attack => "Attack (J)",
            Self::Jump => "Jump (K)",
            Self::Dash => "Dash (L)",
            Self::Skill => "Skill (U)",
            Self::Bisha => "Super / Bisha (I)",
            Self::Assist => "Assist (O)",
        }
    }
}

mod serde_keycode {
    use super::*;

    pub fn serialize<S: Serializer>(key: &KeyCode, ser: S) -> Result<S::Ok, S::Error> {
        ser.serialize_str(&keycode_to_str(*key))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<KeyCode, D::Error> {
        let s = String::deserialize(de)?;
        str_to_keycode(&s).ok_or_else(|| serde::de::Error::custom(format!("unknown KeyCode '{s}'")))
    }
}

pub fn keycode_to_str(key: KeyCode) -> String {
    format!("{key:?}")
}

pub fn str_to_keycode(s: &str) -> Option<KeyCode> {
    Some(match s {
        "KeyA" => KeyCode::KeyA,
        "KeyB" => KeyCode::KeyB,
        "KeyC" => KeyCode::KeyC,
        "KeyD" => KeyCode::KeyD,
        "KeyE" => KeyCode::KeyE,
        "KeyF" => KeyCode::KeyF,
        "KeyG" => KeyCode::KeyG,
        "KeyH" => KeyCode::KeyH,
        "KeyI" => KeyCode::KeyI,
        "KeyJ" => KeyCode::KeyJ,
        "KeyK" => KeyCode::KeyK,
        "KeyL" => KeyCode::KeyL,
        "KeyM" => KeyCode::KeyM,
        "KeyN" => KeyCode::KeyN,
        "KeyO" => KeyCode::KeyO,
        "KeyP" => KeyCode::KeyP,
        "KeyQ" => KeyCode::KeyQ,
        "KeyR" => KeyCode::KeyR,
        "KeyS" => KeyCode::KeyS,
        "KeyT" => KeyCode::KeyT,
        "KeyU" => KeyCode::KeyU,
        "KeyV" => KeyCode::KeyV,
        "KeyW" => KeyCode::KeyW,
        "KeyX" => KeyCode::KeyX,
        "KeyY" => KeyCode::KeyY,
        "KeyZ" => KeyCode::KeyZ,
        "Digit0" => KeyCode::Digit0,
        "Digit1" => KeyCode::Digit1,
        "Digit2" => KeyCode::Digit2,
        "Digit3" => KeyCode::Digit3,
        "Digit4" => KeyCode::Digit4,
        "Digit5" => KeyCode::Digit5,
        "Digit6" => KeyCode::Digit6,
        "Digit7" => KeyCode::Digit7,
        "Digit8" => KeyCode::Digit8,
        "Digit9" => KeyCode::Digit9,
        "ArrowUp" => KeyCode::ArrowUp,
        "ArrowDown" => KeyCode::ArrowDown,
        "ArrowLeft" => KeyCode::ArrowLeft,
        "ArrowRight" => KeyCode::ArrowRight,
        "Numpad0" => KeyCode::Numpad0,
        "Numpad1" => KeyCode::Numpad1,
        "Numpad2" => KeyCode::Numpad2,
        "Numpad3" => KeyCode::Numpad3,
        "Numpad4" => KeyCode::Numpad4,
        "Numpad5" => KeyCode::Numpad5,
        "Numpad6" => KeyCode::Numpad6,
        "Numpad7" => KeyCode::Numpad7,
        "Numpad8" => KeyCode::Numpad8,
        "Numpad9" => KeyCode::Numpad9,
        "Space" => KeyCode::Space,
        "ShiftLeft" => KeyCode::ShiftLeft,
        "ShiftRight" => KeyCode::ShiftRight,
        "ControlLeft" => KeyCode::ControlLeft,
        "ControlRight" => KeyCode::ControlRight,
        "AltLeft" => KeyCode::AltLeft,
        "AltRight" => KeyCode::AltRight,
        "Tab" => KeyCode::Tab,
        "Slash" => KeyCode::Slash,
        "Semicolon" => KeyCode::Semicolon,
        "Comma" => KeyCode::Comma,
        "Period" => KeyCode::Period,
        "Backslash" => KeyCode::Backslash,
        "BracketLeft" => KeyCode::BracketLeft,
        "BracketRight" => KeyCode::BracketRight,
        "Quote" => KeyCode::Quote,
        "Backquote" => KeyCode::Backquote,
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerBindings {
    #[serde(with = "serde_keycode")]
    pub up: KeyCode,
    #[serde(with = "serde_keycode")]
    pub down: KeyCode,
    #[serde(with = "serde_keycode")]
    pub left: KeyCode,
    #[serde(with = "serde_keycode")]
    pub right: KeyCode,
    #[serde(with = "serde_keycode")]
    pub attack: KeyCode,
    #[serde(with = "serde_keycode")]
    pub jump: KeyCode,
    #[serde(with = "serde_keycode")]
    pub dash: KeyCode,
    #[serde(with = "serde_keycode")]
    pub skill: KeyCode,
    #[serde(with = "serde_keycode")]
    pub bisha: KeyCode,
    #[serde(with = "serde_keycode")]
    pub assist: KeyCode,
}

impl PlayerBindings {
    pub fn default_p1() -> Self {
        Self {
            up: KeyCode::KeyW,
            down: KeyCode::KeyS,
            left: KeyCode::KeyA,
            right: KeyCode::KeyD,
            attack: KeyCode::KeyJ,
            jump: KeyCode::KeyK,
            dash: KeyCode::KeyL,
            skill: KeyCode::KeyU,
            bisha: KeyCode::KeyI,
            assist: KeyCode::KeyO,
        }
    }

    pub fn default_p2() -> Self {
        Self {
            up: KeyCode::ArrowUp,
            down: KeyCode::ArrowDown,
            left: KeyCode::ArrowLeft,
            right: KeyCode::ArrowRight,
            attack: KeyCode::Numpad1,
            jump: KeyCode::Numpad2,
            dash: KeyCode::Numpad3,
            skill: KeyCode::Numpad4,
            bisha: KeyCode::Numpad5,
            assist: KeyCode::Numpad6,
        }
    }

    pub fn get(&self, action: ControlAction) -> KeyCode {
        match action {
            ControlAction::Up => self.up,
            ControlAction::Down => self.down,
            ControlAction::Left => self.left,
            ControlAction::Right => self.right,
            ControlAction::Attack => self.attack,
            ControlAction::Jump => self.jump,
            ControlAction::Dash => self.dash,
            ControlAction::Skill => self.skill,
            ControlAction::Bisha => self.bisha,
            ControlAction::Assist => self.assist,
        }
    }

    pub fn set(&mut self, action: ControlAction, key: KeyCode) {
        match action {
            ControlAction::Up => self.up = key,
            ControlAction::Down => self.down = key,
            ControlAction::Left => self.left = key,
            ControlAction::Right => self.right = key,
            ControlAction::Attack => self.attack = key,
            ControlAction::Jump => self.jump = key,
            ControlAction::Dash => self.dash = key,
            ControlAction::Skill => self.skill = key,
            ControlAction::Bisha => self.bisha = key,
            ControlAction::Assist => self.assist = key,
        }
    }

    pub fn all_keys(&self) -> [KeyCode; 10] {
        ControlAction::ALL.map(|a| self.get(a))
    }
}

/// Human-readable short key label for HUD and Settings rebinding.
pub fn format_keycode(key: KeyCode) -> String {
    let raw = format!("{key:?}");
    if let Some(rest) = raw.strip_prefix("Key") {
        return rest.to_string();
    }
    raw
}

pub const DEFAULT_LAN_PORT: u16 = 7000;
pub const DEFAULT_DISCOVERY_PORT: u16 = 7070;

/// Persistent network settings for LAN multiplayer rooms, discovery, and rollback netcode.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkSettingsConfig {
    pub default_lan_port: u16,
    pub discovery_port: u16,
    pub input_delay: usize,
    pub max_prediction_window: usize,
    pub connection_timeout_ms: u64,
    pub show_network_overlay: bool,
    #[serde(default)]
    pub stun_enabled: bool,
    #[serde(default)]
    pub stun_server: String,
    #[serde(default)]
    pub stun_consented: bool,
}

impl Default for NetworkSettingsConfig {
    fn default() -> Self {
        Self {
            default_lan_port: DEFAULT_LAN_PORT,
            discovery_port: DEFAULT_DISCOVERY_PORT,
            input_delay: 2,
            max_prediction_window: 8,
            connection_timeout_ms: 10_000,
            show_network_overlay: true,
            stun_enabled: false,
            stun_server: String::new(),
            stun_consented: false,
        }
    }
}

impl NetworkSettingsConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.default_lan_port < 1024 {
            return Err(format!(
                "Default LAN port {} must be between 1024 and 65535",
                self.default_lan_port
            ));
        }
        if self.discovery_port < 1024 {
            return Err(format!(
                "Discovery port {} must be between 1024 and 65535",
                self.discovery_port
            ));
        }
        if self.default_lan_port == self.discovery_port {
            return Err(format!(
                "Default LAN port and Discovery port cannot share port {}",
                self.default_lan_port
            ));
        }
        if self.input_delay > 6 {
            return Err(format!(
                "Input delay {} must be between 0 and 6 frames",
                self.input_delay
            ));
        }
        if !(2..=12).contains(&self.max_prediction_window) {
            return Err(format!(
                "Max prediction window {} must be between 2 and 12 frames",
                self.max_prediction_window
            ));
        }
        if !(3000..=30_000).contains(&self.connection_timeout_ms) {
            return Err(format!(
                "Connection timeout {} ms must be between 3000 and 30000 ms",
                self.connection_timeout_ms
            ));
        }
        Ok(())
    }

    pub fn sanitize(&mut self) {
        if self.default_lan_port < 1024 {
            self.default_lan_port = DEFAULT_LAN_PORT;
        }
        if self.discovery_port < 1024 || self.discovery_port == self.default_lan_port {
            self.discovery_port = if self.default_lan_port == DEFAULT_DISCOVERY_PORT {
                DEFAULT_DISCOVERY_PORT + 1
            } else {
                DEFAULT_DISCOVERY_PORT
            };
        }
        self.input_delay = self.input_delay.min(6);
        self.max_prediction_window = self.max_prediction_window.clamp(2, 12);
        self.connection_timeout_ms = self.connection_timeout_ms.clamp(3000, 30_000);
    }
}

/// Complete user settings saved in XDG config (`$XDG_CONFIG_HOME/bvn-native/settings.json`).
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SettingsConfig {
    pub display_mode: WindowDisplayMode,
    pub resolution: [u32; 2],
    pub vsync: bool,
    pub pixel_art_filtering: bool,
    pub master_volume: f32,
    pub bgm_volume: f32,
    pub sfx_volume: f32,
    pub muted: bool,
    pub p1_bindings: PlayerBindings,
    pub p2_bindings: PlayerBindings,
    #[serde(default)]
    pub network: NetworkSettingsConfig,
}

impl Default for SettingsConfig {
    fn default() -> Self {
        Self {
            display_mode: WindowDisplayMode::Windowed,
            resolution: [800, 600],
            vsync: true,
            pixel_art_filtering: true,
            master_volume: 0.80,
            bgm_volume: 0.70,
            sfx_volume: 0.85,
            muted: false,
            p1_bindings: PlayerBindings::default_p1(),
            p2_bindings: PlayerBindings::default_p2(),
            network: NetworkSettingsConfig::default(),
        }
    }
}

impl SettingsConfig {
    /// Cross-platform config file path adhering to XDG Base Directory on Linux.
    pub fn default_config_path() -> PathBuf {
        #[cfg(target_os = "windows")]
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata)
                .join("bvn-native")
                .join("settings.json");
        }
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("bvn-native").join("settings.json");
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("bvn-native")
                .join("settings.json");
        }
        PathBuf::from("bvn-native-settings.json")
    }

    /// Directory where Connection Diagnostics JSON/TXT reports are saved locally.
    pub fn default_diagnostics_dir() -> PathBuf {
        Self::default_config_path()
            .parent()
            .map(|p| p.join("diagnostics"))
            .unwrap_or_else(|| PathBuf::from("diagnostics"))
    }

    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        if !path.is_file() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        let mut cfg: Self = serde_json::from_str(&raw)
            .map_err(|e| format!("failed to parse {}: {e}", path.display()))?;
        cfg.master_volume = cfg.master_volume.clamp(0.0, 1.0);
        cfg.bgm_volume = cfg.bgm_volume.clamp(0.0, 1.0);
        cfg.sfx_volume = cfg.sfx_volume.clamp(0.0, 1.0);
        cfg.network.sanitize();
        cfg.validate_no_duplicate_keys()?;
        cfg.network.validate()?;
        Ok(cfg)
    }

    pub fn load_or_default() -> (Self, Option<String>) {
        let path = Self::default_config_path();
        match Self::load_from_path(&path) {
            Ok(cfg) => (cfg, None),
            Err(err) => (Self::default(), Some(err)),
        }
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        self.validate_no_duplicate_keys()?;
        self.network.validate()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("failed to serialize settings: {e}"))?;
        fs::write(path, json).map_err(|e| format!("failed to write {}: {e}", path.display()))
    }

    /// Ensure no two P1/P2 gameplay actions share the same primary `KeyCode`.
    pub fn validate_no_duplicate_keys(&self) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        for (player, action, key) in ControlAction::ALL
            .iter()
            .map(|&a| ("P1", a, self.p1_bindings.get(a)))
            .chain(
                ControlAction::ALL
                    .iter()
                    .map(|&a| ("P2", a, self.p2_bindings.get(a))),
            )
        {
            let dbg = format!("{key:?}");
            if !seen.insert(dbg) {
                return Err(format!(
                    "Duplicate key binding '{}' on {} {:?}",
                    format_keycode(key),
                    player,
                    action
                ));
            }
        }
        Ok(())
    }

    /// Attempt to rebind `(player_slot 0|1, action)` -> `new_key`, rejecting duplicates across both players.
    pub fn try_rebind(
        &mut self,
        player_slot: usize,
        action: ControlAction,
        new_key: KeyCode,
    ) -> Result<(), String> {
        if matches!(
            new_key,
            KeyCode::Escape | KeyCode::F1 | KeyCode::F11 | KeyCode::Enter
        ) {
            return Err(format!(
                "Key '{}' is reserved for menu/system controls",
                format_keycode(new_key)
            ));
        }
        let mut candidate = self.clone();
        if player_slot == 0 {
            candidate.p1_bindings.set(action, new_key);
        } else {
            candidate.p2_bindings.set(action, new_key);
        }
        candidate.validate_no_duplicate_keys()?;
        *self = candidate;
        Ok(())
    }

    pub fn restore_default_controls(&mut self) {
        self.p1_bindings = PlayerBindings::default_p1();
        self.p2_bindings = PlayerBindings::default_p2();
    }
}

/// Separate Training Mode runtime options (`TrainingCtrler.as`), completely isolated from `MatchConfig` & Local Versus rules.
#[derive(Resource, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrainingConfig {
    pub dummy_mode: P2ControlMode,
    pub recover_hp: bool,
    pub recover_qi: bool,
    pub recover_fzqi: bool,
    pub infinite_resources: bool,
    pub show_hitboxes: bool,
    pub idle_recovery_ticks: [u16; 2],
    pub qi_recovery_ticks: [u16; 2],
    pub fz_recovery_ticks: [u16; 2],
}

impl Default for TrainingConfig {
    fn default() -> Self {
        Self {
            dummy_mode: P2ControlMode::DummyStand,
            recover_hp: true,
            recover_qi: true,
            recover_fzqi: true,
            infinite_resources: false,
            show_hitboxes: true,
            idle_recovery_ticks: [0, 0],
            qi_recovery_ticks: [0, 0],
            fz_recovery_ticks: [0, 0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_reject_duplicate_bindings_and_roundtrip_json() {
        let mut s = SettingsConfig::default();
        assert!(s.validate_no_duplicate_keys().is_ok());

        // Binding P2 attack to P1's KeyJ must be rejected
        let err = s
            .try_rebind(1, ControlAction::Attack, KeyCode::KeyJ)
            .expect_err("duplicate binding across P1/P2 must fail");
        assert!(err.contains("Duplicate key binding"));

        // Valid unique rebind succeeds
        s.try_rebind(0, ControlAction::Attack, KeyCode::KeyG)
            .expect("unique key G succeeds");
        assert_eq!(s.p1_bindings.attack, KeyCode::KeyG);

        // Save/load roundtrip via temp dir
        let tmp = std::env::temp_dir().join("bvn_native_test_settings.json");
        let _ = fs::remove_file(&tmp);
        s.save_to_path(&tmp).expect("save settings");
        let loaded = SettingsConfig::load_from_path(&tmp).expect("load settings");
        assert_eq!(loaded, s);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn match_config_serialization_checks_version_and_rules() {
        let cfg = MatchConfig::default();
        let json = cfg.to_json_string().unwrap();
        let parsed = MatchConfig::from_json_checked(&json).unwrap();
        assert_eq!(parsed, cfg);

        let bad_ver = json.replace(
            &format!("\"schema_version\": {}", MATCH_STATE_VERSION),
            "\"schema_version\": 99",
        );
        assert!(MatchConfig::from_json_checked(&bad_ver).is_err());
    }
}
