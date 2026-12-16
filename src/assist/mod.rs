//! Native assist bundles, timeline events, hitboxes, and AssistRegistry.

use crate::assets::{
    read_json_file, validate_sub_atlas, AssetLoadError, AtlasFrameEntry, AtlasPageInfo, HitboxRect,
    PointI32, ProjectilesFile, SkillDef, SubAtlasFile, TimelineSoundCue,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Timeline methods with native gameplay semantics in `MatchSimState::step_assists`.
pub const ASSIST_GAMEPLAY_METHODS: &[&str] = &[
    "addAttacker",
    "addHp",
    "attackUp",
    "bisha",
    "damping",
    "defenseUp",
    "endAct",
    "endBisha",
    "finish",
    "fire",
    "gotoAndPlay",
    "justHit",
    "move",
    "moveToTarget",
    "removeSelf",
    "setApplyG",
    "setDirectToTarget",
    "setHitTarget",
    "slowDown",
    "speedUp",
];

/// Timeline methods that are presentation-only in the original (`FighterEffectCtrl`).
pub const ASSIST_PRESENTATION_METHODS: &[&str] = &["dash", "endShadow", "shadow", "shine", "walk"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistManifestEntry {
    pub id: String,
    pub name: String,
    pub comic_type: i8,
    pub source_swf: Option<String>,
    pub portrait_path: Option<String>,
    pub has_swf_bundle: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistManifestFile {
    pub version: u32,
    pub assists: Vec<AssistManifestEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistTimelineEvent {
    pub frame: u32,
    pub method: String,
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistDef {
    pub id: String,
    pub name: String,
    pub comic_type: i8,
    pub source_swf: Option<String>,
    pub sprite_id: u16,
    pub total_frames: u32,
    pub fps: u16,
    #[serde(default)]
    pub portrait_path: Option<String>,
    #[serde(default)]
    pub faces: BTreeMap<String, String>,
    pub skills: Vec<SkillDef>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, u32>,
    #[serde(default)]
    pub timeline_events: Vec<AssistTimelineEvent>,
    #[serde(default)]
    pub hitboxes_by_frame: BTreeMap<String, Vec<HitboxRect>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub check_rects_by_frame: BTreeMap<String, Vec<HitboxRect>>,
    #[serde(default)]
    pub sound_cues: Vec<TimelineSoundCue>,
    #[serde(default)]
    pub gameplay_fingerprint_sha256: String,
}

impl AssistDef {
    /// Resolve an assist timeline target (`"attack2"` label or 1-based numeric frame string).
    pub fn resolve_frame_target(&self, target: &str) -> Option<u32> {
        if let Some(&frame) = self.labels.get(target) {
            return (1..=self.total_frames).contains(&frame).then_some(frame);
        }
        if let Ok(frame) = target.parse::<u32>() {
            return (1..=self.total_frames).contains(&frame).then_some(frame);
        }
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistAtlasFile {
    pub assist_id: String,
    pub max_page_size: u32,
    pub padding: u32,
    pub canvas_origin: PointI32,
    pub pages: Vec<AtlasPageInfo>,
    pub frames: BTreeMap<String, AtlasFrameEntry>,
}

#[derive(Clone, Debug)]
pub struct LoadedAssistAssets {
    pub root_dir: PathBuf,
    pub assist: AssistDef,
    pub atlas: AssistAtlasFile,
    pub projectiles: ProjectilesFile,
    pub projectile_atlas: Option<SubAtlasFile>,
}

pub fn load_assist_assets(assist_dir: &Path) -> Result<LoadedAssistAssets, AssetLoadError> {
    let assist: AssistDef = read_json_file(&assist_dir.join("assist.json"))?;
    let atlas: AssistAtlasFile = read_json_file(&assist_dir.join("atlas.json"))?;
    let proj_path = assist_dir.join("projectiles.json");
    let projectiles: ProjectilesFile = if proj_path.is_file() {
        read_json_file(&proj_path)?
    } else {
        ProjectilesFile::default()
    };
    let proj_atlas_path = assist_dir.join("projectile_atlas.json");
    let projectile_atlas: Option<SubAtlasFile> = if proj_atlas_path.is_file() {
        let sub: SubAtlasFile = read_json_file(&proj_atlas_path)?;
        validate_sub_atlas(&sub, assist_dir, &assist.id, "projectile_atlas")?;
        Some(sub)
    } else {
        None
    };
    if assist.skills.is_empty() {
        return Err(AssetLoadError::ValidationError(format!(
            "assist '{}': missing defineAction skills",
            assist.id
        )));
    }
    for (lbl, &frame) in &assist.labels {
        if frame < 1 || frame > assist.total_frames {
            return Err(AssetLoadError::ValidationError(format!(
                "assist '{}': label '{lbl}' frame {frame} out of 1..={}",
                assist.id, assist.total_frames
            )));
        }
    }
    let has_checker = |checker: &str| -> bool {
        assist
            .check_rects_by_frame
            .values()
            .chain(assist.hitboxes_by_frame.values())
            .any(|rects| rects.iter().any(|r| r.id == checker))
    };
    for ev in &assist.timeline_events {
        let m = ev.method.as_str();
        if !ASSIST_GAMEPLAY_METHODS.contains(&m) && !ASSIST_PRESENTATION_METHODS.contains(&m) {
            return Err(AssetLoadError::ValidationError(format!(
                "assist '{}' frame {}: unsupported timeline method '{m}'",
                assist.id, ev.frame
            )));
        }
        match m {
            "gotoAndPlay" => {
                let target = ev.args.first().map(String::as_str).unwrap_or("");
                if assist.resolve_frame_target(target).is_none() {
                    return Err(AssetLoadError::ValidationError(format!(
                        "assist '{}' frame {}: gotoAndPlay unresolved target '{target}'",
                        assist.id, ev.frame
                    )));
                }
            }
            "setHitTarget" => {
                let checker = ev.args.first().map(String::as_str).unwrap_or("");
                let target = ev.args.get(1).map(String::as_str).unwrap_or("");
                if checker.is_empty()
                    || !has_checker(checker)
                    || assist.resolve_frame_target(target).is_none()
                {
                    return Err(AssetLoadError::ValidationError(format!(
                        "assist '{}' frame {}: setHitTarget invalid ({checker:?}, {target:?})",
                        assist.id, ev.frame
                    )));
                }
            }
            "justHit" => {
                let hit_id = ev.args.first().map(String::as_str).unwrap_or("");
                if hit_id.is_empty() {
                    return Err(AssetLoadError::ValidationError(format!(
                        "assist '{}' frame {}: justHit missing hit_id",
                        assist.id, ev.frame
                    )));
                }
                if let Some(target) = ev
                    .args
                    .get(1)
                    .map(String::as_str)
                    .filter(|t| !t.is_empty() && *t != "null")
                {
                    if assist.resolve_frame_target(target).is_none() {
                        return Err(AssetLoadError::ValidationError(format!(
                            "assist '{}' frame {}: justHit unresolved target '{target}'",
                            assist.id, ev.frame
                        )));
                    }
                }
            }
            "fire" => {
                let target = ev.args.first().map(String::as_str).unwrap_or("");
                if target.is_empty() || !projectiles.projectiles.iter().any(|p| p.id == target) {
                    return Err(AssetLoadError::ValidationError(format!(
                        "assist '{}' frame {}: fire unresolved projectile '{target}'",
                        assist.id, ev.frame
                    )));
                }
            }
            "addAttacker" => {
                let target = ev.args.first().map(String::as_str).unwrap_or("");
                if target.is_empty() || !projectiles.attackers.iter().any(|a| a.id == target) {
                    return Err(AssetLoadError::ValidationError(format!(
                        "assist '{}' frame {}: addAttacker unresolved attacker '{target}'",
                        assist.id, ev.frame
                    )));
                }
            }
            _ => {}
        }
    }
    for (fk, hbs) in &assist.hitboxes_by_frame {
        for hb in hbs {
            if !assist.skills.iter().any(|s| s.id == hb.id) {
                return Err(AssetLoadError::ValidationError(format!(
                    "assist '{}' frame {fk}: hitbox '{}' has no defineAction HitVO",
                    assist.id, hb.id
                )));
            }
        }
    }
    let page_dims: BTreeMap<usize, (u32, u32)> = atlas
        .pages
        .iter()
        .map(|p| (p.page, (p.width, p.height)))
        .collect();
    for p in &atlas.pages {
        let p_path = assist_dir.join(&p.file);
        if !p_path.is_file() {
            return Err(AssetLoadError::MissingFile(p_path.display().to_string()));
        }
    }
    for (fk, fv) in &atlas.frames {
        if fv.empty {
            continue;
        }
        let Some(page_idx) = fv.page else {
            return Err(AssetLoadError::ValidationError(format!(
                "assist '{}' frame '{fk}': missing page index",
                assist.id
            )));
        };
        let Some(&(pw, ph)) = page_dims.get(&page_idx) else {
            return Err(AssetLoadError::ValidationError(format!(
                "assist '{}' frame '{fk}': invalid page {page_idx}",
                assist.id
            )));
        };
        if fv.x + fv.w > pw || fv.y + fv.h > ph {
            return Err(AssetLoadError::ValidationError(format!(
                "assist '{}' frame '{fk}': atlas rect out of bounds",
                assist.id
            )));
        }
    }

    Ok(LoadedAssistAssets {
        root_dir: assist_dir.to_path_buf(),
        assist,
        atlas,
        projectiles,
        projectile_atlas,
    })
}

#[derive(Clone, Debug, Default)]
pub struct AssistRegistry {
    pub manifest: AssistManifestFile,
    pub assists: Vec<LoadedAssistAssets>,
}

impl AssistRegistry {
    pub fn load_default(assists_root: &Path) -> Result<Self, AssetLoadError> {
        if !assists_root.is_dir() {
            return Err(AssetLoadError::MissingFile(
                assists_root.display().to_string(),
            ));
        }
        let manifest_path = assists_root.join("manifest.json");
        let manifest: AssistManifestFile = if manifest_path.is_file() {
            read_json_file(&manifest_path)?
        } else {
            AssistManifestFile::default()
        };

        let mut dirs: Vec<PathBuf> = fs::read_dir(assists_root)
            .map_err(|e| AssetLoadError::IoError(format!("{}: {e}", assists_root.display())))?
            .filter_map(|e| e.ok().map(|de| de.path()))
            .filter(|p| p.is_dir() && p.join("assist.json").is_file())
            .collect();
        dirs.sort();

        let mut assists = Vec::with_capacity(dirs.len());
        for d in dirs {
            assists.push(load_assist_assets(&d)?);
        }
        if assists.is_empty() {
            return Err(AssetLoadError::ValidationError(format!(
                "no assist bundles found under {}",
                assists_root.display()
            )));
        }
        Ok(Self { manifest, assists })
    }

    pub fn get(&self, idx: usize) -> Option<&LoadedAssistAssets> {
        self.assists.get(idx)
    }

    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.assists.iter().position(|a| a.assist.id == id)
    }

    pub fn get_by_id(&self, id: &str) -> Option<(usize, &LoadedAssistAssets)> {
        self.assists
            .iter()
            .enumerate()
            .find(|(_, a)| a.assist.id == id)
    }

    pub fn all_ids(&self) -> Vec<&str> {
        self.assists.iter().map(|a| a.assist.id.as_str()).collect()
    }
}
