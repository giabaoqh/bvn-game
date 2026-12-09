//! Data-driven combat definitions (HitVO), fixed-point 2D collision geometry,
//! and verified skill support table.

use crate::assets::{FrameCollision, LoadedCharacterAssets, RectI32, SkillDef};
use crate::simulation::FP_SCALE;
use serde::{Deserialize, Serialize};

/// Axis-aligned rectangle in fixed-point SWF world coordinates (Y-down, Q24.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldRect {
    pub x_fp: i32,
    pub y_fp: i32,
    pub w_fp: i32,
    pub h_fp: i32,
}

impl WorldRect {
    /// Convert origin-relative SWF pixel rect into world-space fixed-point rect,
    /// mirroring horizontally around `fighter_x_fp` when `facing_right == false`
    /// (`FighterCtrler.getCurrentRect`).
    pub fn from_swf_rect(
        rect: &RectI32,
        fighter_x_fp: i32,
        fighter_y_fp: i32,
        facing_right: bool,
    ) -> Self {
        let w_fp = rect.w * FP_SCALE;
        let h_fp = rect.h * FP_SCALE;
        let x_fp = if facing_right {
            fighter_x_fp + rect.x * FP_SCALE
        } else {
            fighter_x_fp - rect.x * FP_SCALE - w_fp
        };
        let y_fp = fighter_y_fp + rect.y * FP_SCALE;
        Self {
            x_fp,
            y_fp,
            w_fp,
            h_fp,
        }
    }

    pub fn intersects(&self, other: &Self) -> bool {
        if self.w_fp <= 0 || self.h_fp <= 0 || other.w_fp <= 0 || other.h_fp <= 0 {
            return false;
        }
        self.x_fp < other.x_fp + other.w_fp
            && self.x_fp + self.w_fp > other.x_fp
            && self.y_fp < other.y_fp + other.h_fp
            && self.y_fp + self.h_fp > other.y_fp
    }
}

/// Active hitbox paired with its resolved `SkillDef` (`HitVO`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveHitbox {
    pub hit_id: String,
    pub rect: WorldRect,
    pub skill: SkillDef,
}

/// Resolve hurtbox (`bdmn`) in world coordinates for the given frame.
pub fn resolve_hurtboxes(
    col: Option<&FrameCollision>,
    fighter_x_fp: i32,
    fighter_y_fp: i32,
    facing_right: bool,
) -> Vec<WorldRect> {
    let Some(col) = col else {
        return Vec::new();
    };
    col.hurtboxes
        .iter()
        .map(|r| WorldRect::from_swf_rect(r, fighter_x_fp, fighter_y_fp, facing_right))
        .collect()
}

/// Resolve active hitboxes (`*atm`) paired with `SkillDef` from `character.json`
/// (`FighterHitModel.getHitVOByDisplayName`: strips `"atm"` suffix).
pub fn resolve_active_hitboxes(
    assets: &LoadedCharacterAssets,
    source_frame: u32,
    fighter_x_fp: i32,
    fighter_y_fp: i32,
    facing_right: bool,
) -> Vec<ActiveHitbox> {
    resolve_active_hitboxes_for_stance(
        assets,
        0,
        source_frame,
        fighter_x_fp,
        fighter_y_fp,
        facing_right,
    )
}

/// Resolve active hitboxes (`*atm`) paired with `SkillDef` for the active stance.
pub fn resolve_active_hitboxes_for_stance(
    assets: &LoadedCharacterAssets,
    stance_frame: u16,
    source_frame: u32,
    fighter_x_fp: i32,
    fighter_y_fp: i32,
    facing_right: bool,
) -> Vec<ActiveHitbox> {
    let Some(col) = assets
        .active_collision(stance_frame)
        .frames
        .get(&source_frame.to_string())
    else {
        return Vec::new();
    };
    let skills = assets.active_skills(stance_frame);
    let mut out = Vec::new();
    for hb in &col.hitboxes {
        let hit_id = hb.id.strip_suffix("atm").unwrap_or(&hb.id);
        let Some(skill) = skills.iter().find(|s| s.id == hit_id) else {
            // e.g. `zh20atm` is a hit_check sensor without a HitVO entry
            continue;
        };
        let rect = WorldRect::from_swf_rect(
            &RectI32 {
                x: hb.x,
                y: hb.y,
                w: hb.w,
                h: hb.h,
            },
            fighter_x_fp,
            fighter_y_fp,
            facing_right,
        );
        out.push(ActiveHitbox {
            hit_id: hit_id.to_string(),
            rect,
            skill: skill.clone(),
        });
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkillSupportStatus {
    Supported,
    PartiallySupported(&'static str),
    Unsupported(&'static str),
    MissingAssets(&'static str),
}

/// Resolve a projectile's scaled `main` hit box into world coordinates (Q24.8).
pub fn resolve_projectile_hit_rect(
    local_hit_area: &RectI32,
    proj_x_fp: i32,
    proj_y_fp: i32,
    facing_right: bool,
    scale_x_fp: i32,
    scale_y_fp: i32,
) -> WorldRect {
    let sx = ((local_hit_area.x as i64 * scale_x_fp as i64) / FP_SCALE as i64) as i32;
    let sy = ((local_hit_area.y as i64 * scale_y_fp as i64) / FP_SCALE as i64) as i32;
    let sw = (((local_hit_area.w as i64 * scale_x_fp as i64) / FP_SCALE as i64) as i32).max(1);
    let sh = (((local_hit_area.h as i64 * scale_y_fp as i64) / FP_SCALE as i64) as i32).max(1);
    let scaled = RectI32 {
        x: sx,
        y: sy,
        w: sw,
        h: sh,
    };
    WorldRect::from_swf_rect(&scaled, proj_x_fp, proj_y_fp, facing_right)
}

/// Explicit Phase 4D support classification per (character_id, clip_label).
pub fn classify_skill_support(character_id: &str, clip_label: &str) -> SkillSupportStatus {
    match (character_id, clip_label) {
        (
            _,
            "砍1" | "砍2" | "砍3" | "砍4" | "砍5" | "跳砍" | "砍技1" | "砍技2" | "招2" | "招21"
            | "招3" | "跳招" | "必杀" | "上必杀" | "超必杀" | "摔1" | "摔2" | "防御",
        ) => SkillSupportStatus::Supported,
        ("ichigo", "招1" | "万解") => SkillSupportStatus::Supported,
        ("ichigo", "万解S") => {
            SkillSupportStatus::MissingAssets("targets ichigo_vizored_half (not in Phase 4D scope)")
        }
        ("ichigo_bankai", "招1" | "招12" | "招13" | "跳招2" | "跳招3" | "砍技2x" | "万解") => {
            SkillSupportStatus::Supported
        }
        ("ichigo_vizored", "招1" | "招12" | "跳招2" | "空中必杀") => {
            SkillSupportStatus::Supported
        }
        (
            "naruto",
            "招1" | "砍技12" | "跳招2" | "跳招3" | "必杀1" | "必杀0" | "超必杀1" | "超必杀2"
            | "万解",
        ) => SkillSupportStatus::Supported,
        (
            "naruto_oneTail",
            "砍技2HIT" | "招1" | "招2x" | "招3x" | "跳招x" | "空中必杀" | "万解",
        ) => SkillSupportStatus::Supported,
        ("naruto_fourTail", "招1") => SkillSupportStatus::Supported,
        ("chad", "砍技11" | "超必杀1" | "超必杀0" | "跳招2") => {
            SkillSupportStatus::Supported
        }
        ("deidara_old", "招1" | "砍技21") => SkillSupportStatus::Supported,
        ("killerbee", "招1" | "砍技21" | "跳招2" | "跳招3" | "跳招4") => {
            SkillSupportStatus::Supported
        }
        (
            "orochimaru",
            "招1" | "跳砍2" | "跳招11" | "跳招2" | "砍11" | "砍技12" | "必杀1" | "必杀2"
            | "必杀MISS",
        ) => SkillSupportStatus::Supported,
        _ => SkillSupportStatus::Unsupported("clip not active or not mapped"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrored_world_rect_matches_fighter_ctrler_get_current_rect() {
        let local = RectI32 {
            x: 10,
            y: -20,
            w: 30,
            h: 40,
        };
        let right = WorldRect::from_swf_rect(&local, 100 * FP_SCALE, 150 * FP_SCALE, true);
        assert_eq!(
            right,
            WorldRect {
                x_fp: 110 * FP_SCALE,
                y_fp: 130 * FP_SCALE,
                w_fp: 30 * FP_SCALE,
                h_fp: 40 * FP_SCALE,
            }
        );

        // Facing left: x = fighter_x - local.x - width = 100 - 10 - 30 = 60
        let left = WorldRect::from_swf_rect(&local, 100 * FP_SCALE, 150 * FP_SCALE, false);
        assert_eq!(
            left,
            WorldRect {
                x_fp: 60 * FP_SCALE,
                y_fp: 130 * FP_SCALE,
                w_fp: 30 * FP_SCALE,
                h_fp: 40 * FP_SCALE,
            }
        );
    }

    #[test]
    fn world_rect_intersection_detects_overlap_and_separation() {
        let a = WorldRect {
            x_fp: 0,
            y_fp: 0,
            w_fp: 20 * FP_SCALE,
            h_fp: 40 * FP_SCALE,
        };
        let b = WorldRect {
            x_fp: 15 * FP_SCALE,
            y_fp: 10 * FP_SCALE,
            w_fp: 20 * FP_SCALE,
            h_fp: 20 * FP_SCALE,
        };
        let c = WorldRect {
            x_fp: 25 * FP_SCALE,
            y_fp: 0,
            w_fp: 20 * FP_SCALE,
            h_fp: 40 * FP_SCALE,
        };
        assert!(a.intersects(&b));
        assert!(!a.intersects(&c));
    }
}
