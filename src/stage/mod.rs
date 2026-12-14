//! Native stage definitions, normalized FloorVO platforms, layer atlases, and StageRegistry.

use crate::assets::{read_json_file, AssetLoadError, AtlasPageInfo};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StagePointF32 {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageSizeU32 {
    pub w: u32,
    pub h: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageManifestEntry {
    pub id: String,
    pub name: String,
    pub source_swf: Option<String>,
    pub preview_img: Option<String>,
    pub bgm: Option<String>,
    pub has_swf_geometry: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageManifestFile {
    pub version: u32,
    pub stages: Vec<StageManifestEntry>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StageDef {
    pub id: String,
    pub name: String,
    pub source_swf: Option<String>,
    pub bgm: Option<String>,
    #[serde(default)]
    pub thumbnail: Option<String>,
    pub game_size: StageSizeU32,
    pub left: f32,
    pub right: f32,
    pub width: f32,
    pub bottom: f32,
    pub player_bottom: f32,
    pub shift_y: f32,
    pub p1_spawn: StagePointF32,
    pub p2_spawn: StagePointF32,
    #[serde(default)]
    pub gameplay_fingerprint_sha256: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FloorVo {
    pub id: String,
    pub x_from: f32,
    pub x_to: f32,
    pub y: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FloorsFile {
    pub stage_id: String,
    pub player_bottom: f32,
    pub floors: Vec<FloorVo>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StageLayerDef {
    pub name: String,
    pub sprite_id: u32,
    pub z_order: i32,
    pub parallax: f32,
    pub pinned_to_camera: bool,
    pub world_x: f32,
    pub world_y: f32,
    pub w: u32,
    pub h: u32,
    pub hash: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayersFile {
    pub stage_id: String,
    pub layers: Vec<StageLayerDef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageAtlasFrame {
    pub page: usize,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub hash: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageAtlasFile {
    pub stage_id: String,
    pub max_page_size: u32,
    pub padding: u32,
    pub pages: Vec<AtlasPageInfo>,
    pub frames: BTreeMap<String, StageAtlasFrame>,
}

#[derive(Clone, Debug)]
pub struct LoadedStageAssets {
    pub root_dir: PathBuf,
    pub stage: StageDef,
    pub floors: FloorsFile,
    pub layers: LayersFile,
    pub atlas: StageAtlasFile,
}

pub fn load_stage_assets(stage_dir: &Path) -> Result<LoadedStageAssets, AssetLoadError> {
    let stage: StageDef = read_json_file(&stage_dir.join("stage.json"))?;
    let floors: FloorsFile = read_json_file(&stage_dir.join("floors.json"))?;
    let layers: LayersFile = read_json_file(&stage_dir.join("layers.json"))?;
    let atlas: StageAtlasFile = read_json_file(&stage_dir.join("atlas.json"))?;

    if stage.right <= stage.left {
        return Err(AssetLoadError::ValidationError(format!(
            "stage '{}': right ({}) must exceed left ({})",
            stage.id, stage.right, stage.left
        )));
    }
    for fl in &floors.floors {
        if fl.x_to <= fl.x_from {
            return Err(AssetLoadError::ValidationError(format!(
                "stage '{}' floor '{}': x_to <= x_from",
                stage.id, fl.id
            )));
        }
    }

    let page_dims: BTreeMap<usize, (u32, u32)> = atlas
        .pages
        .iter()
        .map(|p| (p.page, (p.width, p.height)))
        .collect();
    for p in &atlas.pages {
        let p_path = stage_dir.join(&p.file);
        if !p_path.is_file() {
            return Err(AssetLoadError::MissingFile(p_path.display().to_string()));
        }
    }
    for (k, fv) in &atlas.frames {
        let Some(&(pw, ph)) = page_dims.get(&fv.page) else {
            return Err(AssetLoadError::ValidationError(format!(
                "stage '{}' frame '{k}': invalid page {}",
                stage.id, fv.page
            )));
        };
        if fv.x + fv.w > pw || fv.y + fv.h > ph {
            return Err(AssetLoadError::ValidationError(format!(
                "stage '{}' frame '{k}': rect exceeds page bounds",
                stage.id
            )));
        }
    }

    Ok(LoadedStageAssets {
        root_dir: stage_dir.to_path_buf(),
        stage,
        floors,
        layers,
        atlas,
    })
}

#[derive(Clone, Debug, Default)]
pub struct StageRegistry {
    pub manifest: StageManifestFile,
    pub stages: Vec<LoadedStageAssets>,
}

impl StageRegistry {
    pub fn load_default(stages_root: &Path) -> Result<Self, AssetLoadError> {
        if !stages_root.is_dir() {
            return Err(AssetLoadError::MissingFile(
                stages_root.display().to_string(),
            ));
        }
        let manifest_path = stages_root.join("manifest.json");
        let manifest: StageManifestFile = if manifest_path.is_file() {
            read_json_file(&manifest_path)?
        } else {
            StageManifestFile::default()
        };

        let mut dirs: Vec<PathBuf> = fs::read_dir(stages_root)
            .map_err(|e| AssetLoadError::IoError(format!("{}: {e}", stages_root.display())))?
            .filter_map(|e| e.ok().map(|de| de.path()))
            .filter(|p| {
                let hidden = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with('.'));
                !hidden && p.is_dir() && p.join("stage.json").is_file()
            })
            .collect();
        // Order deterministically by canonical `manifest.json` UI ordering, fallback alphabetical.
        dirs.sort_by(|a, b| {
            let aid = a.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let bid = b.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let apos = manifest
                .stages
                .iter()
                .position(|m| m.id == aid)
                .unwrap_or(usize::MAX);
            let bpos = manifest
                .stages
                .iter()
                .position(|m| m.id == bid)
                .unwrap_or(usize::MAX);
            apos.cmp(&bpos).then_with(|| aid.cmp(bid))
        });

        let mut stages = Vec::with_capacity(dirs.len());
        for d in dirs {
            stages.push(load_stage_assets(&d)?);
        }
        if stages.is_empty() {
            return Err(AssetLoadError::ValidationError(format!(
                "no stage bundles found under {}",
                stages_root.display()
            )));
        }
        Ok(Self { manifest, stages })
    }

    pub fn get(&self, idx: usize) -> Option<&LoadedStageAssets> {
        self.stages.get(idx)
    }

    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.stages.iter().position(|s| s.stage.id == id)
    }

    pub fn get_by_id(&self, id: &str) -> Option<(usize, &LoadedStageAssets)> {
        self.stages
            .iter()
            .enumerate()
            .find(|(_, s)| s.stage.id == id)
    }

    pub fn all_ids(&self) -> Vec<&str> {
        self.stages.iter().map(|s| s.stage.id.as_str()).collect()
    }

    /// Deterministically resolve a concrete playable stage ID from `seed` (never `"random"`).
    pub fn resolve_random_stage_id(&self, seed: u64) -> Option<String> {
        if self.stages.is_empty() {
            return None;
        }
        let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        let idx = (x as usize) % self.stages.len();
        Some(self.stages[idx].stage.id.clone())
    }
}
