//! Application state machine, menu selection session, real MatchLoading queue,
//! Best-of-3 match series tracking, and UI audio cues.

use crate::asset_root::AssetRoot;
use crate::assets::AssetLoadError;
use crate::assist::AssistRegistry;
use crate::character::{CharacterMetadataSummary, CharacterRegistry};
use crate::config::{
    classify_select_role, resolve_random_character_id, select_xml_submenu_parent, GameModeKind,
    MatchConfig, MatchConfigError, RosterSelectRole,
};
use crate::rendering::{
    build_assist_render_registry_with_root, build_render_registry_with_root,
    build_stage_render_registry_for_stage, AssistRegistryResource, AssistRenderRegistry,
    CharacterRegistryResource, CharacterRenderRegistry, MatchRuntimeState, StageRegistryResource,
    StageRenderRegistry,
};
use crate::simulation::{
    compute_match_asset_fingerprint_with_closures, MatchSimState, StageSimConfig,
};
use crate::stage::{StageManifestEntry, StageRegistry};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Top-level Bevy application states strictly separated from `MatchSimState`.
#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppState {
    #[default]
    Boot,
    AssetValidation,
    MainMenu,
    MultiplayerMenu,
    InternetP2pMenu,
    CreateInternetRoom,
    JoinInternetRoom,
    InternetFallback,
    HostRoom,
    JoinRoom,
    DiscoverRooms,
    RoomLobby,
    NetworkSettings,
    ConnectionDiagnostics,
    CharacterSelection,
    AssistSelection,
    StageSelection,
    LanConnecting,
    MatchLoading,
    InMatch,
    Paused,
    RoundResult,
    MatchResult,
    LanDisconnected,
    Settings,
}

/// Resource marking whether the app started via CLI direct-launch flags (`--p1`, `--stage`, ...).
#[derive(Resource, Clone, Debug, Default)]
pub struct StartupLaunchOptions {
    pub direct_match: bool,
    pub p1: Option<String>,
    pub p2: Option<String>,
    pub stage: Option<String>,
    pub p1_assist: Option<String>,
    pub p2_assist: Option<String>,
    pub training: bool,
}

/// Discovered metadata catalog kept lightweight across menu transitions (zero character atlases in VRAM).
#[derive(Resource, Clone, Debug, Default)]
pub struct AssetCatalogResource {
    pub char_summaries: Vec<CharacterMetadataSummary>,
    pub stage_entries: Vec<StageManifestEntry>,
    pub assist_playable_ids: Vec<String>,
    pub validation_errors: Vec<String>,
    pub warnings: Vec<String>,
    pub ui_manifest: Option<UiAssetManifest>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct UiTextureInfo {
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub source_swf: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct UiAssetManifest {
    pub version: u32,
    pub textures: BTreeMap<String, UiTextureInfo>,
    pub sounds: BTreeMap<String, String>,
    pub bgm: BTreeMap<String, String>,
    pub font_json: String,
    #[serde(default)]
    pub select_xml_sha256: String,
}

impl UiAssetManifest {
    pub fn load_or_default(path: &Path) -> (Option<Self>, Vec<String>) {
        if !path.is_file() {
            return (
                None,
                vec![format!("missing UI manifest: {}", path.display())],
            );
        }
        match std::fs::read_to_string(path) {
            Ok(raw) => match serde_json::from_str::<Self>(&raw) {
                Ok(m) => (Some(m), Vec::new()),
                Err(e) => (None, vec![format!("invalid {}: {e}", path.display())]),
            },
            Err(e) => (
                None,
                vec![format!("failed reading {}: {e}", path.display())],
            ),
        }
    }
}

/// Character card option in `CharacterSelection` (`Registered` native bundle vs deterministic `Random`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CharGridSlot {
    Character {
        id: String,
        name: String,
        comic_type: u8,
        portrait_path: Option<String>,
        is_base_roster: bool,
        select_role: RosterSelectRole,
        submenu_parent: Option<String>,
        compat_label: String,
        selectable: bool,
    },
    Random {
        id: String,
        label: String,
        comic_filter: Option<u8>,
        portrait_path: Option<String>,
    },
}

/// Assist card option in `AssistSelection`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssistGridSlot {
    Assist {
        id: String,
        name: String,
        comic_type: i8,
        portrait_path: Option<String>,
        playable: bool,
        compat_label: String,
    },
    Random {
        label: String,
        portrait_path: Option<String>,
    },
    None,
}

/// Stage card option in `StageSelection` (`random` + playable stages ordered by `manifest.json`).
#[derive(Clone, Debug, PartialEq)]
pub enum StageGridSlot {
    Playable {
        id: String,
        name: String,
        floors_len: usize,
        width: f32,
        player_bottom: f32,
        left: f32,
        right: f32,
        bgm: Option<String>,
        preview_img: Option<String>,
    },
    Random {
        label: String,
        preview_img: Option<String>,
    },
}

/// Mutable interactive menu cursors & current selections before `MatchConfig` is locked in.
#[derive(Resource, Clone, Debug)]
pub struct MenuSelectionSession {
    pub mode: GameModeKind,
    pub main_menu_index: usize,
    pub char_slots: Vec<CharGridSlot>,
    pub p1_char_cursor: usize,
    pub p2_char_cursor: usize,
    pub p1_char_confirmed: Option<String>,
    pub p2_char_confirmed: Option<String>,
    pub assist_slots: Vec<AssistGridSlot>,
    pub p1_assist_cursor: usize,
    pub p2_assist_cursor: usize,
    pub p1_assist_confirmed: Option<Option<String>>,
    pub p2_assist_confirmed: Option<Option<String>>,
    pub stage_slots: Vec<StageGridSlot>,
    pub stage_cursor: usize,
    pub stage_page: usize,
    pub pause_menu_index: usize,
    pub result_menu_index: usize,
    pub seed_counter: u64,
    pub pending_match_config: MatchConfig,
    pub validation_banner: Option<String>,
    /// Tracks whether Settings was opened from MainMenu or Paused.
    pub settings_return_state: AppState,
    /// Temporary rebinding state in Settings (`(player 0|1, action index 0..10)`).
    pub settings_selected_row: usize,
    pub awaiting_rebind: Option<(usize, usize)>,
    pub settings_status: Option<String>,
}

impl Default for MenuSelectionSession {
    fn default() -> Self {
        Self {
            mode: GameModeKind::LocalMultiplayer,
            main_menu_index: 0,
            char_slots: Vec::new(),
            p1_char_cursor: 0,
            p2_char_cursor: 1,
            p1_char_confirmed: None,
            p2_char_confirmed: None,
            assist_slots: Vec::new(),
            p1_assist_cursor: 0,
            p2_assist_cursor: 1,
            p1_assist_confirmed: None,
            p2_assist_confirmed: None,
            stage_slots: Vec::new(),
            stage_cursor: 0,
            stage_page: 0,
            pause_menu_index: 0,
            result_menu_index: 0,
            seed_counter: 0x4256_4E33_3500_0001,
            pending_match_config: MatchConfig::default(),
            validation_banner: None,
            settings_return_state: AppState::MainMenu,
            settings_selected_row: 0,
            awaiting_rebind: None,
            settings_status: None,
        }
    }
}

impl MenuSelectionSession {
    pub fn build_character_slots(&mut self, summaries: &[CharacterMetadataSummary]) {
        self.char_slots.clear();
        // Classify using authentic `select.xml` selection hierarchy (`RootGrid`/`DualListed` vs `SubmenuOnly`/`LegacyOldVariant`).
        for s in summaries {
            let role = classify_select_role(&s.id, summaries);
            if role == RosterSelectRole::ExcludedInternal {
                continue;
            }
            let is_base = role.is_root_playable();
            let submenu_parent = select_xml_submenu_parent(&s.id).map(str::to_string);
            let mut missing_targets = Vec::new();
            for tr in &s.transformations {
                if let Some(tid) = &tr.target_character_id {
                    if !summaries.iter().any(|x| x.id == *tid) {
                        missing_targets.push(tid.clone());
                    }
                }
            }
            let mut partial_notes = Vec::new();
            if !missing_targets.is_empty() {
                partial_notes.push(format!("missing: {}", missing_targets.join(", ")));
            }
            let proj_path = s.root_dir.join("projectiles.json");
            if proj_path.is_file() {
                if let Ok(proj_file) =
                    crate::assets::read_json_file::<crate::assets::ProjectilesFile>(&proj_path)
                {
                    let empty_atk: Vec<String> = proj_file
                        .attackers
                        .iter()
                        .filter(|a| a.hitboxes_by_frame.is_empty())
                        .map(|a| a.id.clone())
                        .collect();
                    if !empty_atk.is_empty() {
                        partial_notes.push(format!("empty SWF hitbox: {}", empty_atk.join(", ")));
                    }
                }
            }
            let compat = if partial_notes.is_empty() {
                "Supported".to_string()
            } else {
                format!("Partial ({})", partial_notes.join("; "))
            };
            self.char_slots.push(CharGridSlot::Character {
                id: s.id.clone(),
                name: s.name.clone(),
                comic_type: s.comic_type,
                portrait_path: s.portrait_path.clone(),
                is_base_roster: is_base,
                select_role: role,
                submenu_parent,
                compat_label: compat,
                selectable: true,
            });
        }
        // Verified deterministic random selectors matching select.xml
        self.char_slots.push(CharGridSlot::Random {
            id: "random".into(),
            label: "Random (All)".into(),
            comic_filter: None,
            portrait_path: Some("imported/assets/face/random.png".into()),
        });
        if summaries.iter().any(|s| s.comic_type == 0) {
            self.char_slots.push(CharGridSlot::Random {
                id: "random_bleach".into(),
                label: "Random (Bleach)".into(),
                comic_filter: Some(0),
                portrait_path: Some("imported/assets/face/random_bleach.png".into()),
            });
        }
        if summaries.iter().any(|s| s.comic_type == 1) {
            self.char_slots.push(CharGridSlot::Random {
                id: "random_naruto".into(),
                label: "Random (Naruto)".into(),
                comic_filter: Some(1),
                portrait_path: Some("imported/assets/face/random_naruto.png".into()),
            });
        }
        let max_idx = self.char_slots.len().saturating_sub(1);
        self.p1_char_cursor = self.p1_char_cursor.min(max_idx);
        let default_p2 = summaries
            .iter()
            .position(|s| s.id == "naruto")
            .unwrap_or_else(|| 1.min(max_idx));
        self.p2_char_cursor = default_p2.min(max_idx);
    }

    pub fn build_assist_slots(&mut self, assists: &AssistRegistry) {
        self.assist_slots.clear();
        for a in &assists.assists {
            self.assist_slots.push(AssistGridSlot::Assist {
                id: a.assist.id.clone(),
                name: a.assist.name.clone(),
                comic_type: a.assist.comic_type,
                portrait_path: a.assist.portrait_path.clone(),
                playable: true,
                compat_label: "Supported".to_string(),
            });
        }
        if !assists.assists.is_empty() {
            self.assist_slots.push(AssistGridSlot::Random {
                label: "Random Assist".into(),
                portrait_path: Some("imported/assets/face/random.png".into()),
            });
        }
        self.assist_slots.push(AssistGridSlot::None);

        let max_idx = self.assist_slots.len().saturating_sub(1);
        self.p1_assist_cursor = self.p1_assist_cursor.min(max_idx);
        self.p2_assist_cursor = if assists.assists.len() > 1 { 1 } else { 0 }.min(max_idx);
    }

    pub fn resolve_char_slot(
        &mut self,
        slot_idx: usize,
        summaries: &[CharacterMetadataSummary],
    ) -> Option<String> {
        let slot = self.char_slots.get(slot_idx)?;
        match slot {
            CharGridSlot::Character { id, selectable, .. } if *selectable => Some(id.clone()),
            CharGridSlot::Character { .. } => None,
            CharGridSlot::Random { comic_filter, .. } => {
                self.seed_counter = self.seed_counter.wrapping_add(1);
                resolve_random_character_id(summaries, *comic_filter, self.seed_counter)
            }
        }
    }

    pub fn resolve_assist_slot(
        &mut self,
        slot_idx: usize,
        assists: &AssistRegistry,
    ) -> Option<String> {
        let slot = self.assist_slots.get(slot_idx)?;
        match slot {
            AssistGridSlot::Assist { id, playable, .. } if *playable => Some(id.clone()),
            AssistGridSlot::Random { .. } if !assists.assists.is_empty() => {
                self.seed_counter = self.seed_counter.wrapping_add(1);
                let idx = (self.seed_counter % assists.assists.len() as u64) as usize;
                Some(assists.assists[idx].assist.id.clone())
            }
            _ => None,
        }
    }

    pub fn build_stage_slots(&mut self, stages: &StageRegistry) {
        self.stage_slots.clear();
        let has_manifest_order = !stages.manifest.stages.is_empty();
        if has_manifest_order {
            for m in &stages.manifest.stages {
                if m.id == "random" {
                    if !stages.stages.is_empty() {
                        self.stage_slots.push(StageGridSlot::Random {
                            label: "Random Stage".into(),
                            preview_img: m.preview_img.clone(),
                        });
                    }
                    continue;
                }
                if let Some((_, st)) = stages.get_by_id(&m.id) {
                    self.stage_slots.push(StageGridSlot::Playable {
                        id: st.stage.id.clone(),
                        name: st.stage.name.clone(),
                        floors_len: st.floors.floors.len(),
                        width: st.stage.width,
                        player_bottom: st.stage.player_bottom,
                        left: st.stage.left,
                        right: st.stage.right,
                        bgm: st.stage.bgm.clone(),
                        preview_img: m.preview_img.clone(),
                    });
                }
            }
        }
        // Fallback if manifest omitted a discovered stage bundle
        for st in &stages.stages {
            if !self
                .stage_slots
                .iter()
                .any(|s| matches!(s, StageGridSlot::Playable { id, .. } if id == &st.stage.id))
            {
                self.stage_slots.push(StageGridSlot::Playable {
                    id: st.stage.id.clone(),
                    name: st.stage.name.clone(),
                    floors_len: st.floors.floors.len(),
                    width: st.stage.width,
                    player_bottom: st.stage.player_bottom,
                    left: st.stage.left,
                    right: st.stage.right,
                    bgm: st.stage.bgm.clone(),
                    preview_img: None,
                });
            }
        }
        if !self.stage_slots.is_empty() {
            self.stage_cursor = self.stage_cursor.min(self.stage_slots.len() - 1);
            // Default cursor to `xianshi` or first playable if currently pointing out of range
            if self.stage_cursor == 0
                && matches!(self.stage_slots.first(), Some(StageGridSlot::Random { .. }))
                && self.stage_slots.len() > 1
            {
                self.stage_cursor = 1;
            }
        } else {
            self.stage_cursor = 0;
        }
    }

    pub fn resolve_stage_slot(
        &mut self,
        slot_idx: usize,
        stages: &StageRegistry,
    ) -> Option<String> {
        let slot = self.stage_slots.get(slot_idx)?;
        match slot {
            StageGridSlot::Playable { id, .. } => Some(id.clone()),
            StageGridSlot::Random { .. } => {
                self.seed_counter = self.seed_counter.wrapping_add(1);
                stages.resolve_random_stage_id(self.seed_counter)
            }
        }
    }
}

/// Real data-driven loading steps during `AppState::MatchLoading` (no fake timers).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadTaskStep {
    LoadCharacter(String),
    LoadStage(String),
    LoadAssists,
    BuildAtlases,
    ValidateCompatibility,
    VerifyTextures,
}

#[derive(Resource, Clone, Default)]
pub struct MatchLoadingState {
    pub steps: Vec<LoadTaskStep>,
    pub completed: usize,
    pub current_label: String,
    pub error: Option<String>,
    pub working_char_registry: Option<CharacterRegistry>,
    pub required_textures: Vec<(String, Handle<Image>)>,
    pub pending_bundle: Option<LoadedMatchAssetsBundle>,
}

/// Loaded GPU/simulation resources produced once `MatchLoadingState` finishes.
pub type LoadedMatchAssetsBundle = (
    CharacterRegistry,
    CharacterRenderRegistry,
    StageRenderRegistry,
    AssistRenderRegistry,
    MatchSimState,
);

impl MatchLoadingState {
    pub fn progress_ratio(&self) -> f32 {
        if self.steps.is_empty() {
            1.0
        } else {
            (self.completed as f32 / self.steps.len() as f32).clamp(0.0, 1.0)
        }
    }

    pub fn prepare_for_config(
        &mut self,
        cfg: &MatchConfig,
        summaries: &[CharacterMetadataSummary],
    ) -> Result<(), MatchConfigError> {
        let mut required_chars =
            MatchConfig::collect_required_character_ids(&cfg.p1_character_id, summaries);
        for cid in MatchConfig::collect_required_character_ids(&cfg.p2_character_id, summaries) {
            if !required_chars.contains(&cid) {
                required_chars.push(cid);
            }
        }
        if required_chars.is_empty() {
            return Err(MatchConfigError::MissingCharacter(
                cfg.p1_character_id.clone(),
            ));
        }

        let mut steps = Vec::new();
        for cid in required_chars {
            steps.push(LoadTaskStep::LoadCharacter(cid));
        }
        steps.push(LoadTaskStep::LoadStage(cfg.stage_id.clone()));
        steps.push(LoadTaskStep::LoadAssists);
        steps.push(LoadTaskStep::BuildAtlases);
        steps.push(LoadTaskStep::ValidateCompatibility);
        steps.push(LoadTaskStep::VerifyTextures);

        self.steps = steps;
        self.completed = 0;
        self.current_label = "Initializing match asset loader...".to_string();
        self.error = None;
        self.required_textures.clear();
        self.pending_bundle = None;
        self.working_char_registry = Some(CharacterRegistry::from_summaries(summaries.to_vec()));
        Ok(())
    }

    /// Execute one concrete loading step per frame so progress UI renders real work honestly.
    #[allow(clippy::too_many_arguments)]
    pub fn advance_one_step(
        &mut self,
        cfg: &mut MatchConfig,
        stage_reg: &StageRegistry,
        assist_reg: &AssistRegistry,
        asset_server: &AssetServer,
        layouts: &mut Assets<TextureAtlasLayout>,
        asset_root: Option<&AssetRoot>,
    ) -> Result<Option<LoadedMatchAssetsBundle>, String> {
        if self.error.is_some() {
            return Ok(None);
        }
        let Some(step) = self.steps.get(self.completed).cloned() else {
            return Ok(None);
        };

        match &step {
            LoadTaskStep::LoadCharacter(cid) => {
                self.current_label = format!("Loading fighter bundle `{cid}`...");
                let reg = self
                    .working_char_registry
                    .as_mut()
                    .ok_or_else(|| "missing character loader state".to_string())?;
                reg.ensure_loaded(cid).map_err(|e| e.to_string())?;
                self.completed += 1;
            }
            LoadTaskStep::LoadStage(sid) => {
                self.current_label = format!("Validating stage `{sid}` geometry & BGM...");
                if stage_reg.get_by_id(sid).is_none() {
                    return Err(format!("Missing stage bundle `{sid}`"));
                }
                self.completed += 1;
            }
            LoadTaskStep::LoadAssists => {
                self.current_label = "Validating assist bundles...".to_string();
                if let Some(a1) = &cfg.p1_assist_id {
                    if assist_reg.get_by_id(a1).is_none() {
                        return Err(format!("Missing P1 assist `{a1}`"));
                    }
                }
                if let Some(a2) = &cfg.p2_assist_id {
                    if assist_reg.get_by_id(a2).is_none() {
                        return Err(format!("Missing P2 assist `{a2}`"));
                    }
                }
                self.completed += 1;
            }
            LoadTaskStep::BuildAtlases => {
                self.current_label = "Uploading required atlases to GPU...".to_string();
                self.completed += 1;
            }
            LoadTaskStep::ValidateCompatibility => {
                self.current_label =
                    "Checking compatibility & computing fingerprint...".to_string();
                let char_reg = self
                    .working_char_registry
                    .take()
                    .ok_or_else(|| "missing character registry".to_string())?;
                let (p1_idx, p2_idx, stage_idx, p1_a, p2_a) = cfg
                    .validate_loaded(&char_reg, stage_reg, assist_reg)
                    .map_err(|e| e.to_string())?;

                let st_asset = stage_reg.get(stage_idx);
                let stage_cfg = st_asset
                    .map(|s| StageSimConfig::from_stage(&s.stage, &s.floors))
                    .unwrap_or_else(StageSimConfig::default_sandbox);
                let mut sim = MatchSimState::new_match_configured(
                    p1_idx,
                    p2_idx,
                    stage_cfg,
                    p1_a,
                    p2_a,
                    &char_reg.variants,
                    &assist_reg.assists,
                );
                sim.round_timer_secs = cfg.round_rules.round_time_secs;
                let hp_scale = cfg.round_rules.hp_scale_pct.max(1) as i32;
                for f in &mut sim.fighters {
                    f.hp_max = (f.hp_max * hp_scale) / 100;
                    f.hp = f.hp_max;
                }
                if cfg.mode == GameModeKind::Training {
                    for f in &mut sim.fighters {
                        f.qi = f.qi_max;
                    }
                }
                let fp = compute_match_asset_fingerprint_with_closures(
                    p1_idx,
                    p2_idx,
                    &char_reg.variants,
                    st_asset.map(|s| &s.stage),
                    p1_a.and_then(|i| assist_reg.get(i)),
                    p2_a.and_then(|i| assist_reg.get(i)),
                );
                sim.asset_fingerprint = fp;
                cfg.asset_fingerprint = fp;

                let char_render = build_render_registry_with_root(
                    char_reg.clone(),
                    asset_server,
                    layouts,
                    asset_root,
                );
                let stage_render = build_stage_render_registry_for_stage(
                    stage_reg.clone(),
                    Some(stage_idx),
                    asset_server,
                    layouts,
                    asset_root,
                );
                let selected_assists: Vec<usize> = [p1_a, p2_a].into_iter().flatten().collect();
                let assist_render = build_assist_render_registry_with_root(
                    assist_reg.clone(),
                    asset_server,
                    layouts,
                    asset_root,
                    Some(&selected_assists),
                );

                // Track all required gameplay textures (fighters, selected stage, selected assists)
                let mut req_tex = Vec::new();
                for (v_idx, v) in char_reg.variants.iter().enumerate() {
                    if let Some(atlas) = char_render.atlases.get(v_idx) {
                        for (p_idx, page) in atlas.pages.iter().enumerate() {
                            req_tex.push((
                                format!("character:{}:atlas_{p_idx}", v.character.id),
                                page.image.clone(),
                            ));
                        }
                        for (s_frame, sb) in &atlas.stances {
                            for (p_idx, page) in sb.pages.iter().enumerate() {
                                req_tex.push((
                                    format!(
                                        "character:{}:stance_{s_frame}:atlas_{p_idx}",
                                        v.character.id
                                    ),
                                    page.image.clone(),
                                ));
                            }
                            for (p_idx, page) in sb.projectile_pages.iter().enumerate() {
                                req_tex.push((
                                    format!(
                                        "character:{}:stance_{s_frame}:proj_atlas_{p_idx}",
                                        v.character.id
                                    ),
                                    page.image.clone(),
                                ));
                            }
                        }
                    }
                }
                if let Some(st_atlas) = stage_render.atlases.get(stage_idx) {
                    for (p_idx, page) in st_atlas.pages.iter().enumerate() {
                        req_tex.push((
                            format!("stage:{}:atlas_{p_idx}", cfg.stage_id),
                            page.image.clone(),
                        ));
                    }
                }
                for a_idx in [p1_a, p2_a].into_iter().flatten() {
                    if let Some(a_atlas) = assist_render.atlases.get(a_idx) {
                        for (p_idx, page) in a_atlas.pages.iter().enumerate() {
                            req_tex.push((
                                format!("assist#{a_idx}:atlas_{p_idx}"),
                                page.image.clone(),
                            ));
                        }
                    }
                }

                self.required_textures = req_tex;
                self.pending_bundle =
                    Some((char_reg, char_render, stage_render, assist_render, sim));
                self.completed += 1;
            }
            LoadTaskStep::VerifyTextures => {
                let total = self.required_textures.len();
                let mut loaded = 0usize;
                for (label, handle) in &self.required_textures {
                    match asset_server.get_load_state(handle) {
                        Some(bevy::asset::LoadState::Loaded) => {
                            loaded += 1;
                        }
                        Some(bevy::asset::LoadState::Failed(err)) => {
                            self.pending_bundle = None;
                            return Err(format!(
                                "Required gameplay texture `{label}` failed to load: {err}"
                            ));
                        }
                        _ => {}
                    }
                }
                self.current_label = format!("Verifying required textures ({loaded}/{total})...");
                if loaded == total {
                    println!(
                        "[match-loading] verified {total} required textures (LoadState::Loaded)"
                    );
                    let bundle = self
                        .pending_bundle
                        .take()
                        .ok_or_else(|| "missing pending match bundle".to_string())?;
                    self.required_textures.clear();
                    self.completed += 1;
                    return Ok(Some(bundle));
                }
            }
        }
        Ok(None)
    }
}

/// Best-of-3 round/series progression (`GameCtrl.as:734-744`) + non-intrusive HUD combo observer.
#[derive(Resource, Clone, Debug)]
pub struct MatchSeriesState {
    pub round_number: u8,
    pub p1_wins: u8,
    pub p2_wins: u8,
    pub last_round_winner: Option<usize>,
    pub match_winner: Option<usize>,
    pub result_hold_ticks: u16,
    pub p1_combo_display: u16,
    pub p2_combo_display: u16,
    pub prev_p1_hp: i32,
    pub prev_p2_hp: i32,
}

impl Default for MatchSeriesState {
    fn default() -> Self {
        Self {
            round_number: 1,
            p1_wins: 0,
            p2_wins: 0,
            last_round_winner: None,
            match_winner: None,
            result_hold_ticks: 0,
            p1_combo_display: 0,
            p2_combo_display: 0,
            prev_p1_hp: 1000,
            prev_p2_hp: 1000,
        }
    }
}

impl MatchSeriesState {
    pub fn reset_for_new_match(&mut self, p1_hp: i32, p2_hp: i32) {
        *self = Self {
            prev_p1_hp: p1_hp,
            prev_p2_hp: p2_hp,
            ..Default::default()
        };
    }

    pub fn update_combos_from_sim(&mut self, sim: &MatchSimState) {
        let f0 = &sim.fighters[0];
        let f1 = &sim.fighters[1];
        if f1.state.is_hurting() {
            if f1.hp < self.prev_p2_hp {
                self.p1_combo_display = self.p1_combo_display.saturating_add(1);
            }
        } else {
            self.p1_combo_display = 0;
        }
        if f0.state.is_hurting() {
            if f0.hp < self.prev_p1_hp {
                self.p2_combo_display = self.p2_combo_display.saturating_add(1);
            }
        } else {
            self.p2_combo_display = 0;
        }
        self.prev_p1_hp = f0.hp;
        self.prev_p2_hp = f1.hp;
    }

    pub fn record_round_result(&mut self, winner: Option<usize>, wins_to_win: u8) -> bool {
        self.last_round_winner = winner;
        match winner {
            Some(0) => self.p1_wins = self.p1_wins.saturating_add(1),
            Some(1) => self.p2_wins = self.p2_wins.saturating_add(1),
            _ => {}
        }
        if wins_to_win > 0 && (self.p1_wins >= wins_to_win || self.p2_wins >= wins_to_win) {
            self.match_winner = winner;
            true
        } else {
            self.match_winner = None;
            false
        }
    }
}

/// Pure helper to clear loaded heavy GPU/character resources on returning to Menus.
pub fn cleanup_loaded_match_resources(commands: &mut Commands) {
    commands.remove_resource::<CharacterRenderRegistry>();
    commands.remove_resource::<StageRenderRegistry>();
    commands.remove_resource::<AssistRenderRegistry>();
    commands.remove_resource::<CharacterRegistryResource>();
    commands.remove_resource::<StageRegistryResource>();
    commands.remove_resource::<AssistRegistryResource>();
    commands.remove_resource::<MatchRuntimeState>();
}

/// Validates discovered catalog summaries + manifests cleanly during `AssetValidation`.
pub fn run_startup_catalog_discovery() -> AssetCatalogResource {
    if let Ok(root) = AssetRoot::resolve(None) {
        return run_startup_catalog_discovery_at(&root);
    }
    run_startup_catalog_discovery_dirs(
        Path::new("generated/characters"),
        Path::new("generated/stages"),
        Path::new("generated/assists"),
        Path::new("generated/ui/manifest.json"),
    )
}

pub fn run_startup_catalog_discovery_at(asset_root: &AssetRoot) -> AssetCatalogResource {
    run_startup_catalog_discovery_dirs(
        &asset_root.generated_characters(),
        &asset_root.generated_stages(),
        &asset_root.generated_assists(),
        &asset_root.generated_ui_manifest(),
    )
}

fn run_startup_catalog_discovery_dirs(
    chars_dir: &Path,
    stages_dir: &Path,
    assists_dir: &Path,
    ui_manifest_path: &Path,
) -> AssetCatalogResource {
    let mut out = AssetCatalogResource::default();
    match CharacterRegistry::discover_metadata_only(chars_dir) {
        Ok(reg) => {
            out.warnings.extend(reg.discovery_warnings);
            out.char_summaries = reg.summaries;
            if out.char_summaries.is_empty() {
                out.validation_errors
                    .push("No character bundles discovered in generated/characters/".into());
            }
        }
        Err(AssetLoadError::ValidationError(e)) => out.validation_errors.push(e),
        Err(e) => out.validation_errors.push(e.to_string()),
    }
    match StageRegistry::load_default(stages_dir) {
        Ok(sreg) => {
            out.stage_entries = sreg.manifest.stages;
            if sreg.stages.is_empty() {
                out.validation_errors
                    .push("No playable stage bundles discovered in generated/stages/".into());
            }
        }
        Err(e) => out.warnings.push(format!("Stages manifest warning: {e}")),
    }
    match AssistRegistry::load_default(assists_dir) {
        Ok(areg) => {
            out.assist_playable_ids = areg.all_ids().into_iter().map(|s| s.to_string()).collect();
        }
        Err(e) => out.warnings.push(format!("Assists load warning: {e}")),
    }
    let (ui_m, ui_warns) = UiAssetManifest::load_or_default(ui_manifest_path);
    out.ui_manifest = ui_m;
    out.warnings.extend(ui_warns);
    out
}
