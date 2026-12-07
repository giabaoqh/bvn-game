//! Data-driven character variant registry with bundle discovery, transformation graph validation,
//! optional on-demand loading, and deterministic asset fingerprints.

use crate::assets::{
    load_character_assets, read_json_file, AssetLoadError, CharacterData, LoadedCharacterAssets,
    TransformationDef,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Lightweight metadata discovered from `<bundle>/character.json` without decoding full sprite atlases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacterMetadataSummary {
    pub id: String,
    pub name: String,
    pub comic_type: u8,
    pub portrait_path: Option<String>,
    pub transformations: Vec<TransformationDef>,
    pub gameplay_fingerprint_sha256: String,
    pub root_dir: PathBuf,
}

#[derive(Clone, Debug)]
pub struct CharacterRegistry {
    pub variants: Vec<LoadedCharacterAssets>,
    pub summaries: Vec<CharacterMetadataSummary>,
    pub discovery_warnings: Vec<String>,
    bundle_dirs: BTreeMap<String, PathBuf>,
}

impl CharacterRegistry {
    /// Discover all valid character bundles under `generated_root` sorted alphabetically by ID,
    /// validate transformation graphs for cycles, and load them into memory.
    pub fn load_default(generated_root: &Path) -> Result<Self, AssetLoadError> {
        let mut reg = Self::discover_metadata_only(generated_root)?;
        let ids: Vec<String> = reg.bundle_dirs.keys().cloned().collect();
        for id in ids {
            reg.ensure_loaded(&id)?;
        }
        Ok(reg)
    }

    /// Discover character metadata summaries without eagerly validating/loading atlases (for menus / on-demand loading).
    pub fn discover_metadata_only(generated_root: &Path) -> Result<Self, AssetLoadError> {
        if !generated_root.is_dir() {
            return Err(AssetLoadError::MissingFile(
                generated_root.display().to_string(),
            ));
        }
        let mut bundle_dirs = BTreeMap::new();
        let mut summaries = Vec::new();
        let entries = fs::read_dir(generated_root)
            .map_err(|e| AssetLoadError::IoError(format!("{}: {e}", generated_root.display())))?;

        let mut candidate_dirs: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|de| de.path()))
            .filter(|p| p.is_dir() && p.join("character.json").is_file())
            .collect();
        candidate_dirs.sort();

        for dir in candidate_dirs {
            let char_path = dir.join("character.json");
            let data: CharacterData = read_json_file(&char_path)?;
            if bundle_dirs.contains_key(&data.id) {
                return Err(AssetLoadError::ValidationError(format!(
                    "duplicate character id '{}' at {}",
                    data.id,
                    dir.display()
                )));
            }
            bundle_dirs.insert(data.id.clone(), dir.clone());
            summaries.push(CharacterMetadataSummary {
                id: data.id,
                name: data.name,
                comic_type: data.comic_type,
                portrait_path: data.portrait_path,
                transformations: data.transformations,
                gameplay_fingerprint_sha256: data.gameplay_fingerprint_sha256,
                root_dir: dir,
            });
        }

        if summaries.is_empty() {
            return Err(AssetLoadError::ValidationError(format!(
                "no character bundles found under {}",
                generated_root.display()
            )));
        }

        let warnings = validate_transformation_graph(&summaries, false)?;
        Ok(Self {
            variants: Vec::new(),
            summaries,
            discovery_warnings: warnings,
            bundle_dirs,
        })
    }

    /// Construct an on-demand lazy registry from already-discovered `CharacterMetadataSummary` entries.
    pub fn from_summaries(summaries: Vec<CharacterMetadataSummary>) -> Self {
        let bundle_dirs = summaries
            .iter()
            .map(|s| (s.id.clone(), s.root_dir.clone()))
            .collect();
        Self {
            variants: Vec::new(),
            summaries,
            discovery_warnings: Vec::new(),
            bundle_dirs,
        }
    }

    /// Ensure a discovered character variant is loaded into `self.variants` (on-demand cache).
    pub fn ensure_loaded(&mut self, id: &str) -> Result<usize, AssetLoadError> {
        if let Some(idx) = self.index_of(id) {
            return Ok(idx);
        }
        let dir = self.bundle_dirs.get(id).cloned().ok_or_else(|| {
            AssetLoadError::ValidationError(format!("unknown character id '{id}' in registry"))
        })?;
        let loaded = load_character_assets(&dir)?;
        self.variants.push(loaded);
        Ok(self.variants.len() - 1)
    }

    /// Ensure `root_id` and every transitive `transformations` target discovered in
    /// `self.summaries` are loaded into `self.variants`, returning `root_id`'s index.
    pub fn ensure_loaded_closure(&mut self, root_id: &str) -> Result<usize, AssetLoadError> {
        let closure_ids =
            crate::config::MatchConfig::collect_required_character_ids(root_id, &self.summaries);
        if closure_ids.is_empty() {
            return self.ensure_loaded(root_id);
        }
        let root_idx = self.ensure_loaded(&closure_ids[0])?;
        for tid in &closure_ids[1..] {
            self.ensure_loaded(tid)?;
        }
        Ok(root_idx)
    }

    /// Require all transformation targets referenced by discovered characters to exist.
    pub fn validate_transformation_targets_strict(&self) -> Result<(), AssetLoadError> {
        let _ = validate_transformation_graph(&self.summaries, true)?;
        Ok(())
    }

    pub fn get(&self, idx: usize) -> Option<&LoadedCharacterAssets> {
        self.variants.get(idx)
    }

    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.variants.iter().position(|v| v.character.id == id)
    }

    pub fn get_by_id(&self, id: &str) -> Option<(usize, &LoadedCharacterAssets)> {
        self.variants
            .iter()
            .enumerate()
            .find(|(_, v)| v.character.id == id)
    }

    pub fn all_ids(&self) -> Vec<&str> {
        self.variants
            .iter()
            .map(|v| v.character.id.as_str())
            .collect()
    }

    pub fn catalog_fingerprint(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        let mut mix = |bytes: &[u8]| {
            for &b in bytes {
                h ^= b as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
        };
        for s in &self.summaries {
            mix(s.id.as_bytes());
            mix(b":");
            mix(s.gameplay_fingerprint_sha256.as_bytes());
            mix(b";");
        }
        h
    }

    pub fn all_warnings(&self) -> Vec<String> {
        let mut out = self.discovery_warnings.clone();
        out.extend(
            self.variants
                .iter()
                .flat_map(|v| v.warnings.iter().cloned()),
        );
        out
    }
}

/// Detect transformation cycles (always an error) and missing transformation targets.
pub fn validate_transformation_graph(
    summaries: &[CharacterMetadataSummary],
    strict_missing_targets: bool,
) -> Result<Vec<String>, AssetLoadError> {
    let by_id: BTreeMap<&str, &CharacterMetadataSummary> =
        summaries.iter().map(|s| (s.id.as_str(), s)).collect();
    let mut warnings = Vec::new();
    let mut visiting = BTreeSet::new();
    let mut visited = BTreeSet::new();

    fn dfs<'a>(
        id: &'a str,
        by_id: &BTreeMap<&'a str, &'a CharacterMetadataSummary>,
        visiting: &mut BTreeSet<&'a str>,
        visited: &mut BTreeSet<&'a str>,
        strict_missing: bool,
        warnings: &mut Vec<String>,
    ) -> Result<(), AssetLoadError> {
        if visited.contains(id) {
            return Ok(());
        }
        if !visiting.insert(id) {
            return Err(AssetLoadError::ValidationError(format!(
                "transformation cycle detected involving character '{id}'"
            )));
        }
        if let Some(node) = by_id.get(id) {
            for tr in &node.transformations {
                if let Some(target_id) = tr.target_character_id.as_deref() {
                    if let Some(target_summary) = by_id.get(target_id) {
                        dfs(
                            target_summary.id.as_str(),
                            by_id,
                            visiting,
                            visited,
                            strict_missing,
                            warnings,
                        )?;
                    } else {
                        let msg = format!(
                            "character '{id}' transformation '{}' references unloaded target '{target_id}'",
                            tr.clip_label
                        );
                        if strict_missing {
                            return Err(AssetLoadError::ValidationError(msg));
                        }
                        warnings.push(msg);
                    }
                }
            }
        }
        visiting.remove(id);
        visited.insert(id);
        Ok(())
    }

    for s in summaries {
        dfs(
            s.id.as_str(),
            &by_id,
            &mut visiting,
            &mut visited,
            strict_missing_targets,
            &mut warnings,
        )?;
    }

    Ok(warnings)
}
