//! Cross-platform AssetRootResolver for BVN Native Online.
//!
//! Ensures Rust `std::fs` loaders and Bevy `AssetServer` (`AssetPlugin.file_path`)
//! always resolve against the same validated asset root whether launched via `cargo run`,
//! direct executable (`./target/debug/bvn-native`), packaged distribution, or another CWD.

use bevy::prelude::Resource;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AssetRootSource {
    CliArg,
    EnvBevyAssetRoot,
    EnvCargoManifestDir,
    ExecutableDir,
    WorkingDir,
    WorkingDirAncestor,
}

impl fmt::Display for AssetRootSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CliArg => write!(f, "CLI --asset-root"),
            Self::EnvBevyAssetRoot => write!(f, "BEVY_ASSET_ROOT"),
            Self::EnvCargoManifestDir => write!(f, "CARGO_MANIFEST_DIR"),
            Self::ExecutableDir => write!(f, "executable directory"),
            Self::WorkingDir => write!(f, "working directory"),
            Self::WorkingDirAncestor => write!(f, "working directory / exe ancestor"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetRootError {
    pub message: String,
}

impl fmt::Display for AssetRootError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for AssetRootError {}

/// Validated root directory containing `generated/` and `imported/`.
///
/// Never included in `MatchSimState::state_hash()` or `MatchConfig::asset_fingerprint`.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct AssetRoot {
    pub root: PathBuf,
    pub source: AssetRootSource,
}

impl AssetRoot {
    /// Resolve and validate the asset root using strict priority:
    /// 1. CLI `--asset-root` (fail fast if invalid)
    /// 2. `BEVY_ASSET_ROOT` env var (fail fast if invalid)
    /// 3. `CARGO_MANIFEST_DIR` env var (if valid)
    /// 4. Executable parent directory & ancestors (packaged / developer `target/debug` builds)
    /// 5. Current working directory & ancestors
    pub fn resolve(cli_asset_root: Option<&Path>) -> Result<Self, AssetRootError> {
        if let Some(cli_path) = cli_asset_root {
            return Self::validate_candidate(cli_path, AssetRootSource::CliArg);
        }

        if let Ok(env_root) = std::env::var("BEVY_ASSET_ROOT") {
            let trimmed = env_root.trim();
            if !trimmed.is_empty() {
                return Self::validate_candidate(
                    Path::new(trimmed),
                    AssetRootSource::EnvBevyAssetRoot,
                );
            }
        }

        if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
            let p = Path::new(&manifest_dir);
            if let Ok(ok) = Self::validate_candidate(p, AssetRootSource::EnvCargoManifestDir) {
                return Ok(ok);
            }
        }

        let mut tried = Vec::new();

        if let Ok(exe) = std::env::current_exe() {
            if let Some(exe_dir) = exe.parent() {
                tried.push(exe_dir.display().to_string());
                if let Ok(ok) = Self::validate_candidate(exe_dir, AssetRootSource::ExecutableDir) {
                    return Ok(ok);
                }
                let mut cur = exe_dir.to_path_buf();
                for _ in 0..4 {
                    if let Some(parent) = cur.parent() {
                        tried.push(parent.display().to_string());
                        if let Ok(ok) =
                            Self::validate_candidate(parent, AssetRootSource::WorkingDirAncestor)
                        {
                            return Ok(ok);
                        }
                        cur = parent.to_path_buf();
                    } else {
                        break;
                    }
                }
            }
        }

        if let Ok(cwd) = std::env::current_dir() {
            tried.push(cwd.display().to_string());
            if let Ok(ok) = Self::validate_candidate(&cwd, AssetRootSource::WorkingDir) {
                return Ok(ok);
            }
            let mut cur = cwd;
            for _ in 0..4 {
                if let Some(parent) = cur.parent() {
                    tried.push(parent.display().to_string());
                    if let Ok(ok) =
                        Self::validate_candidate(parent, AssetRootSource::WorkingDirAncestor)
                    {
                        return Ok(ok);
                    }
                    cur = parent.to_path_buf();
                } else {
                    break;
                }
            }
        }

        Err(AssetRootError {
            message: format!(
                "Could not locate valid BVN asset root (expected generated/ and imported/assets/). Checked: [{}]. Pass --asset-root <dir> or set BEVY_ASSET_ROOT.",
                tried.join(", ")
            ),
        })
    }

    /// Validate that `dir` contains the required `generated/` manifests and `imported/assets/`.
    pub fn validate_candidate(dir: &Path, source: AssetRootSource) -> Result<Self, AssetRootError> {
        let canonical = std::fs::canonicalize(dir).map_err(|e| AssetRootError {
            message: format!(
                "Asset root '{}' ({source}) is inaccessible: {e}",
                dir.display()
            ),
        })?;
        if !canonical.is_dir() {
            return Err(AssetRootError {
                message: format!(
                    "Asset root '{}' ({source}) is not a directory",
                    canonical.display()
                ),
            });
        }

        let required_dirs = [
            "generated/characters",
            "generated/stages",
            "generated/assists",
            "imported/assets",
        ];
        for rel in required_dirs {
            if !canonical.join(rel).is_dir() {
                return Err(AssetRootError {
                    message: format!(
                        "Asset root '{}' ({source}) missing required directory '{rel}'",
                        canonical.display()
                    ),
                });
            }
        }

        let required_files = [
            "generated/stages/manifest.json",
            "generated/assists/manifest.json",
            "generated/ui/manifest.json",
            "generated/audio/manifest.json",
        ];
        for rel in required_files {
            if !canonical.join(rel).is_file() {
                return Err(AssetRootError {
                    message: format!(
                        "Asset root '{}' ({source}) missing required manifest '{rel}'",
                        canonical.display()
                    ),
                });
            }
        }

        // Require at least one character bundle directory with character.json
        let has_char_bundle = std::fs::read_dir(canonical.join("generated/characters"))
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .any(|ent| ent.path().join("character.json").is_file());
        if !has_char_bundle {
            return Err(AssetRootError {
                message: format!(
                    "Asset root '{}' ({source}) has no character bundles under generated/characters/",
                    canonical.display()
                ),
            });
        }

        Ok(Self {
            root: canonical,
            source,
        })
    }

    pub fn path(&self, rel: impl AsRef<Path>) -> PathBuf {
        self.root.join(rel)
    }

    pub fn generated_characters(&self) -> PathBuf {
        self.root.join("generated/characters")
    }

    pub fn generated_stages(&self) -> PathBuf {
        self.root.join("generated/stages")
    }

    pub fn generated_assists(&self) -> PathBuf {
        self.root.join("generated/assists")
    }

    pub fn generated_ui_manifest(&self) -> PathBuf {
        self.root.join("generated/ui/manifest.json")
    }

    pub fn generated_audio_manifest(&self) -> PathBuf {
        self.root.join("generated/audio/manifest.json")
    }

    /// Absolute path string passed to `AssetPlugin { file_path, .. }` so Bevy `FileAssetReader`
    /// resolves all relative asset paths against this exact root regardless of CWD or exe location.
    pub fn bevy_file_path(&self) -> String {
        self.root.to_string_lossy().into_owned()
    }

    /// Convert an absolute or relative path into a forward-slash relative path for `AssetServer::load`.
    pub fn to_bevy_rel_path(&self, path: &Path) -> String {
        let rel = path.strip_prefix(&self.root).unwrap_or(path);
        rel.components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/")
    }
}

/// Extract `--asset-root <dir>` from CLI arguments if present.
pub fn parse_asset_root_arg(args: &[String]) -> Option<PathBuf> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--asset-root" {
            if let Some(val) = args.get(i + 1) {
                return Some(PathBuf::from(val));
            }
        }
        i += 1;
    }
    None
}
