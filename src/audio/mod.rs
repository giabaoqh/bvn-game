//! Native MP3/BGM/SFX/Voice audio subsystem loaded from `generated/audio/manifest.json`
//! with deterministic rollback event deduplication and safe missing-asset fallback.

use crate::asset_root::AssetRoot;
use crate::character::CharacterRegistry;
use crate::simulation::{AudioCueEvent, AudioCueKind, MatchSimState};
use bevy::audio::{
    AudioPlayer, AudioSink, AudioSinkPlayback, AudioSource, PlaybackSettings, Volume,
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BgmManifestEntry {
    pub id: String,
    pub url: String,
    pub source: String,
    pub path: String,
    pub exists: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfxManifestEntry {
    pub id: String,
    pub url: String,
    pub path: String,
    pub exists: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterVoiceManifestEntry {
    pub symbol: String,
    pub swf_sound_id: Option<u32>,
    pub path: Option<String>,
    pub exists: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterSoundManifestEntry {
    pub swf_sound_id: u32,
    pub path: Option<String>,
    pub exists: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterAudioManifest {
    pub sprite_id: u16,
    pub voices: BTreeMap<String, Vec<CharacterVoiceManifestEntry>>,
    pub sounds: Vec<CharacterSoundManifestEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingAudioAssets {
    pub bgm: Vec<String>,
    pub sfx: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistAudioManifest {
    pub sprite_id: u16,
    pub sounds: Vec<CharacterSoundManifestEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioManifest {
    pub version: u32,
    pub bgm: Vec<BgmManifestEntry>,
    pub sfx: Vec<SfxManifestEntry>,
    pub characters: BTreeMap<String, CharacterAudioManifest>,
    #[serde(default)]
    pub assists: BTreeMap<String, AssistAudioManifest>,
    pub missing_assets: MissingAudioAssets,
}

impl AudioManifest {
    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.is_file() {
            return Err(format!("missing audio manifest: {}", path.display()));
        }
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        serde_json::from_str(&raw).map_err(|e| format!("failed to parse {}: {e}", path.display()))
    }

    pub fn load_or_default(path: &Path) -> (Self, Vec<String>) {
        match Self::load(path) {
            Ok(m) => {
                let mut warnings = Vec::new();
                for url in &m.missing_assets.bgm {
                    warnings.push(format!("missing optional BGM referenced in config: {url}"));
                }
                for url in &m.missing_assets.sfx {
                    warnings.push(format!("missing optional SFX referenced in config: {url}"));
                }
                (m, warnings)
            }
            Err(err) => (Self::default(), vec![err]),
        }
    }

    pub fn resolve_bgm_path(&self, url: &str) -> Option<&str> {
        self.bgm
            .iter()
            .find(|b| b.url == url && b.exists)
            .map(|b| b.path.as_str())
    }
}

#[derive(Resource, Clone, Debug)]
pub struct AudioConfigResource {
    pub manifest: AudioManifest,
    pub muted: bool,
    pub master_volume: f32,
    pub bgm_volume: f32,
    pub sfx_volume: f32,
    pub voice_volume: f32,
    pub warnings: Vec<String>,
    pub played_cues_total: usize,
}

impl Default for AudioConfigResource {
    fn default() -> Self {
        Self {
            manifest: AudioManifest::default(),
            muted: false,
            master_volume: 0.80,
            bgm_volume: 0.65,
            sfx_volume: 0.90,
            voice_volume: 0.95,
            warnings: Vec::new(),
            played_cues_total: 0,
        }
    }
}

impl AudioConfigResource {
    pub fn from_manifest(manifest: AudioManifest, warnings: Vec<String>) -> Self {
        Self {
            manifest,
            warnings,
            ..Default::default()
        }
    }

    pub fn effective_bgm(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            (self.master_volume * self.bgm_volume).clamp(0.0, 1.0)
        }
    }

    pub fn effective_sfx(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            (self.master_volume * self.sfx_volume).clamp(0.0, 1.0)
        }
    }

    pub fn effective_voice(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            (self.master_volume * self.voice_volume).clamp(0.0, 1.0)
        }
    }

    pub fn adjust_master(&mut self, delta: f32) {
        self.master_volume = (self.master_volume + delta).clamp(0.0, 1.0);
    }
}

/// Rollback-safe deduplicator keyed by deterministic `(tick, fighter_id, seq, sound_key)`.
#[derive(Resource, Default, Debug)]
pub struct AudioEventDeduplicator {
    seen: BTreeSet<(u64, u8, u16, String)>,
}

impl AudioEventDeduplicator {
    pub fn accept(&mut self, cue: &AudioCueEvent) -> bool {
        let cutoff = cue.tick.saturating_sub(180);
        self.seen.retain(|(t, _, _, _)| *t >= cutoff);
        self.seen
            .insert((cue.tick, cue.fighter_id, cue.seq, cue.sound_key.clone()))
    }

    pub fn len(&self) -> usize {
        self.seen.len()
    }

    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }

    pub fn clear(&mut self) {
        self.seen.clear();
    }
}

#[derive(Component)]
pub struct BgmTrackMarker;

#[derive(Resource, Default, Debug)]
pub struct AudioHandlesResource {
    pub bgm_handles: HashMap<String, Handle<AudioSource>>,
    pub step_handles: Vec<Handle<AudioSource>>,
    pub char_swf_handles: HashMap<(String, u32), Handle<AudioSource>>,
    pub assist_swf_handles: HashMap<(String, u32), Handle<AudioSource>>,
    pub char_voice_handles: HashMap<(String, String), Vec<Handle<AudioSource>>>,
    pub ui_sfx_handles: HashMap<String, Handle<AudioSource>>,
    pub current_bgm_path: Option<String>,
}

pub fn load_audio_handles(
    asset_server: &AssetServer,
    audio_cfg: &AudioConfigResource,
) -> AudioHandlesResource {
    load_audio_handles_at(asset_server, audio_cfg, None)
}

pub fn load_audio_handles_at(
    asset_server: &AssetServer,
    audio_cfg: &AudioConfigResource,
    asset_root: Option<&AssetRoot>,
) -> AudioHandlesResource {
    let mut handles = AudioHandlesResource::default();

    for entry in &audio_cfg.manifest.sfx {
        if entry.exists {
            handles
                .step_handles
                .push(asset_server.load(entry.path.clone()));
        }
    }

    for (cid, cdata) in &audio_cfg.manifest.characters {
        for snd in &cdata.sounds {
            if snd.exists {
                if let Some(p) = &snd.path {
                    handles.char_swf_handles.insert(
                        (cid.clone(), snd.swf_sound_id),
                        asset_server.load(p.clone()),
                    );
                }
            }
        }
        for (vkind, list) in &cdata.voices {
            let mut vec_h = Vec::new();
            for item in list {
                if item.exists {
                    if let Some(p) = &item.path {
                        vec_h.push(asset_server.load(p.clone()));
                    }
                }
            }
            if !vec_h.is_empty() {
                handles
                    .char_voice_handles
                    .insert((cid.clone(), vkind.clone()), vec_h);
            }
        }
    }

    for (aid, adata) in &audio_cfg.manifest.assists {
        for snd in &adata.sounds {
            if snd.exists {
                if let Some(p) = &snd.path {
                    handles.assist_swf_handles.insert(
                        (aid.clone(), snd.swf_sound_id),
                        asset_server.load(p.clone()),
                    );
                }
            }
        }
    }

    for (key, rel_file) in [
        ("menu_select", "generated/audio/ui/menu_select.mp3"),
        ("menu_confirm", "generated/audio/ui/menu_confirm.mp3"),
        ("menu_enter", "generated/audio/ui/menu_enter.mp3"),
        ("ko", "generated/audio/ui/ko.mp3"),
        ("ko_bisha", "generated/audio/ui/ko_bisha.mp3"),
        ("gameover", "generated/audio/ui/gameover.mp3"),
    ] {
        let fs_path = asset_root
            .map(|r| r.path(rel_file))
            .unwrap_or_else(|| PathBuf::from(rel_file));
        if fs_path.is_file() {
            handles
                .ui_sfx_handles
                .insert(key.to_string(), asset_server.load(rel_file));
        }
    }

    handles
}

pub fn setup_audio_scene(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    audio_cfg: Res<AudioConfigResource>,
    asset_root: Option<Res<AssetRoot>>,
) {
    let handles = load_audio_handles_at(&asset_server, &audio_cfg, asset_root.as_deref());
    commands.insert_resource(handles);
}

/// Switch BGM cleanly without creating duplicate BGM tracks (no-op if already playing the same path).
pub fn switch_bgm_path(
    commands: &mut Commands,
    asset_server: &AssetServer,
    audio_cfg: &AudioConfigResource,
    handles: &mut AudioHandlesResource,
    existing_bgm: &Query<Entity, With<BgmTrackMarker>>,
    desired_path: Option<&str>,
) {
    switch_bgm_path_at(
        commands,
        asset_server,
        audio_cfg,
        handles,
        existing_bgm,
        desired_path,
        None,
    );
}

pub fn switch_bgm_path_at(
    commands: &mut Commands,
    asset_server: &AssetServer,
    audio_cfg: &AudioConfigResource,
    handles: &mut AudioHandlesResource,
    existing_bgm: &Query<Entity, With<BgmTrackMarker>>,
    desired_path: Option<&str>,
    asset_root: Option<&AssetRoot>,
) {
    if handles.current_bgm_path.as_deref() == desired_path {
        return;
    }
    for e in existing_bgm.iter() {
        commands.entity(e).despawn();
    }
    handles.current_bgm_path = desired_path.map(str::to_string);
    if let Some(path) = desired_path {
        let fs_path = asset_root
            .map(|r| r.path(path))
            .unwrap_or_else(|| PathBuf::from(path));
        if fs_path.is_file() {
            let handle = handles
                .bgm_handles
                .entry(path.to_string())
                .or_insert_with(|| asset_server.load(path.to_string()))
                .clone();
            commands.spawn((
                BgmTrackMarker,
                AudioPlayer::new(handle),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(audio_cfg.effective_bgm())),
            ));
        }
    }
}

pub fn play_ui_sfx(
    commands: &mut Commands,
    audio_cfg: &AudioConfigResource,
    handles: Option<&AudioHandlesResource>,
    key: &str,
) {
    if audio_cfg.muted {
        return;
    }
    let Some(h) = handles.and_then(|res| res.ui_sfx_handles.get(key)) else {
        return;
    };
    let vol = audio_cfg.effective_sfx();
    if vol > 0.0 {
        commands.spawn((
            AudioPlayer::new(h.clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(vol)),
        ));
    }
}

pub fn dispatch_sim_audio_events(
    mut commands: Commands,
    mut audio_cfg: ResMut<AudioConfigResource>,
    mut dedup: ResMut<AudioEventDeduplicator>,
    handles: Option<Res<AudioHandlesResource>>,
    registry: Option<Res<crate::rendering::CharacterRegistryResource>>,
    sim_state: Option<ResMut<crate::rendering::MatchRuntimeState>>,
) {
    let Some(mut sim_state) = sim_state else {
        return;
    };
    let pending = std::mem::take(&mut sim_state.sim.tick_audio_events);
    if pending.is_empty() {
        return;
    }
    let (Some(handles), Some(registry)) = (handles, registry) else {
        return;
    };

    for cue in &pending {
        if !dedup.accept(cue) {
            continue;
        }
        if audio_cfg.muted {
            continue;
        }
        let cid = resolve_fighter_id(&sim_state.sim, &registry.0, cue.fighter_id);
        let maybe_play: Option<(Handle<AudioSource>, f32)> = match cue.kind {
            AudioCueKind::StartSound => cue.swf_sound_id.and_then(|sid| {
                if let Some(rest) = cue.sound_key.strip_prefix("assist:") {
                    let aid = rest.split(':').next().unwrap_or("");
                    handles
                        .assist_swf_handles
                        .get(&(aid.to_string(), sid))
                        .map(|h| (h.clone(), audio_cfg.effective_sfx()))
                } else {
                    handles
                        .char_swf_handles
                        .get(&(cid.to_string(), sid))
                        .map(|h| (h.clone(), audio_cfg.effective_sfx()))
                }
            }),
            AudioCueKind::Footstep => {
                if handles.step_handles.is_empty() {
                    None
                } else {
                    let idx = (cue.tick as usize) % handles.step_handles.len();
                    Some((handles.step_handles[idx].clone(), audio_cfg.effective_sfx()))
                }
            }
            AudioCueKind::HurtVoice | AudioCueKind::HurtFlyVoice | AudioCueKind::DieVoice => {
                let vkey = match cue.kind {
                    AudioCueKind::HurtVoice => "hurt",
                    AudioCueKind::HurtFlyVoice => "hurt_fly",
                    AudioCueKind::DieVoice => "die",
                    _ => "hurt",
                };
                handles
                    .char_voice_handles
                    .get(&(cid.to_string(), vkey.to_string()))
                    .and_then(|list| {
                        list.get((cue.tick as usize) % list.len())
                            .map(|h| (h.clone(), audio_cfg.effective_voice()))
                    })
            }
            _ => None,
        };

        if let Some((source, vol)) = maybe_play {
            if vol > 0.0 {
                commands.spawn((
                    AudioPlayer::new(source),
                    PlaybackSettings::DESPAWN.with_volume(Volume::Linear(vol)),
                ));
                audio_cfg.played_cues_total += 1;
            }
        }
    }
}

fn resolve_fighter_id<'a>(
    sim: &MatchSimState,
    reg: &'a CharacterRegistry,
    fighter_id: u8,
) -> &'a str {
    let f = &sim.fighters[(fighter_id as usize).min(1)];
    reg.get(f.variant_index)
        .map(|v| v.character.id.as_str())
        .unwrap_or("ichigo")
}

pub fn sync_bgm_volume(
    audio_cfg: Res<AudioConfigResource>,
    mut sinks: Query<&mut AudioSink, With<BgmTrackMarker>>,
) {
    if !audio_cfg.is_changed() {
        return;
    }
    let vol = audio_cfg.effective_bgm();
    for mut sink in &mut sinks {
        if audio_cfg.muted {
            sink.mute();
        } else {
            sink.unmute();
            sink.set_volume(Volume::Linear(vol));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_flags_missing_naruto_bgm_cleanly() {
        let p = Path::new("generated/audio/manifest.json");
        if !p.is_file() {
            return;
        }
        let (manifest, warnings) = AudioManifest::load_or_default(p);
        assert!(manifest
            .resolve_bgm_path("bgm/character/ichigo.mp3")
            .is_some());
        assert!(manifest.resolve_bgm_path("bgm/naruto.mp3").is_none());
        assert!(warnings.iter().any(|w| w.contains("bgm/naruto.mp3")));
    }

    #[test]
    fn deduplicator_drops_duplicate_rollback_cue_ids() {
        let mut dedup = AudioEventDeduplicator::default();
        let cue = AudioCueEvent {
            tick: 42,
            seq: 0,
            fighter_id: 0,
            kind: AudioCueKind::StartSound,
            swf_sound_id: Some(865),
            sound_key: "swf:ichigo:865".to_string(),
        };
        assert!(dedup.accept(&cue));
        assert!(!dedup.accept(&cue));
        // Distinct valid event with identical `(tick, fighter_id, sound_key)` but next `seq` must NOT be dropped
        let cue2 = AudioCueEvent {
            seq: 1,
            ..cue.clone()
        };
        assert!(dedup.accept(&cue2));
        assert!(!dedup.accept(&cue2));
    }
}
