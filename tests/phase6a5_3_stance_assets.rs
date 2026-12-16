//! Phase 6A-5.3D: Internal Stance Assets, Validation, Fingerprint Closure & Version Rejection.

use bvn_native::assets::{
    AtlasFile, CollisionFile, InternalStanceDef, MovementStats, PointI32, ProjectilesFile,
    SoundCuesFile,
};
use bvn_native::character::CharacterRegistry;
use bvn_native::simulation::{
    compute_match_asset_fingerprint_with_closures, MatchSimState, FP_SCALE, MATCH_STATE_VERSION,
};
use std::collections::BTreeMap;
use std::path::Path;

#[test]
fn internal_stance_fingerprint_closure_detects_stance_data_tampering() {
    assert_eq!(MATCH_STATE_VERSION, 15);
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("ichigo/character.json").is_file() {
        return;
    }

    let mut reg_a = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
    reg_a.ensure_loaded("ichigo").unwrap();
    reg_a.ensure_loaded("naruto").unwrap();
    let mut reg_b = reg_a.clone();

    let fp_base =
        compute_match_asset_fingerprint_with_closures(0, 1, &reg_a.variants, None, None, None);

    reg_b.variants[0]
        .character
        .internal_stances
        .push(bvn_native::assets::InternalStanceSummary {
            root_frame: 3,
            sprite_id: 807,
            name: "form_susanoo".into(),
            gameplay_fingerprint_sha256: "aaaabbbbccccdddd".repeat(4),
        });
    let fp_modified =
        compute_match_asset_fingerprint_with_closures(0, 1, &reg_b.variants, None, None, None);
    assert_ne!(
        fp_base, fp_modified,
        "peer fingerprint MUST diverge when internal_stances summary differs"
    );

    // Check active_movement/active_clips fallback and stance lookup
    reg_b.variants[0].internal_stances.push(InternalStanceDef {
        root_frame: 3,
        sprite_id: 807,
        name: "form_susanoo".into(),
        start_steel_body: true,
        defense_type: 1,
        movement: MovementStats {
            speed: 10 * FP_SCALE,
            jump_power: 17 * FP_SCALE,
            heavy: 4 * FP_SCALE,
            jump_times: 2,
            air_hit_times: 1,
        },
        skills: vec![],
        clips: vec![],
        enter_events: vec![],
        collision: CollisionFile {
            character_id: "ichigo".into(),
            coordinate_space: "character_origin_pixels".into(),
            frames: BTreeMap::new(),
        },
        atlas: AtlasFile {
            character_id: "ichigo".into(),
            max_page_size: 2048,
            padding: 2,
            canvas_origin: PointI32 { x: 0, y: 0 },
            pages: vec![],
            frames: BTreeMap::new(),
        },
        projectiles: ProjectilesFile::default(),
        projectile_atlas: None,
        sound_cues: SoundCuesFile::default(),
        gameplay_fingerprint_sha256: "aaaabbbbccccdddd".repeat(4),
    });
    assert_eq!(reg_b.variants[0].active_movement(0).speed, 8 * FP_SCALE);
    assert_eq!(reg_b.variants[0].active_movement(2).speed, 8 * FP_SCALE);
    assert_eq!(reg_b.variants[0].active_movement(3).speed, 10 * FP_SCALE);

    // Snapshot rejects v11 and v13 cleanly
    for old_ver in [11u32, 13] {
        let mut legacy = MatchSimState::default();
        legacy.version = old_ver;
        let err = MatchSimState::default().restore(legacy).unwrap_err();
        assert!(
            err.to_string()
                .contains(&format!("{old_ver} != expected {MATCH_STATE_VERSION}")),
            "{err}"
        );
    }
}

#[test]
fn sasuke_susanoo_internal_stance_bundle_validates_if_built() {
    let dir = Path::new("generated/characters/sasuke_susanoo");
    if !dir.join("character.json").is_file() {
        return;
    }
    let loaded = bvn_native::assets::load_character_assets(dir)
        .expect("sasuke_susanoo + internal_stances.json must load & validate cleanly");
    assert_eq!(loaded.character.id, "sasuke_susanoo");
    assert_eq!(loaded.character.root_frame, 2);
    assert!(
        loaded
            .internal_stances
            .iter()
            .any(|s| s.root_frame == 3 && s.sprite_id == 807),
        "sasuke_susanoo must load internal stance 3 (sprite 807)"
    );
    let st3 = loaded.active_stance(3).unwrap();
    assert!(!st3.clips.is_empty());
    assert!(!st3.atlas.pages.is_empty());
    assert!(st3.start_steel_body);
}
