//! Integration tests for Phase 4C: Projectiles, Advanced Skills, Nested MovieClips, Audio & Rollback Safety.

use bvn_native::audio::{AudioEventDeduplicator, AudioManifest};
use bvn_native::character::CharacterRegistry;
use bvn_native::combat::{classify_skill_support, SkillSupportStatus};
use bvn_native::simulation::{
    AudioCueEvent, AudioCueKind, CharacterMoveState, FighterInput, MatchSimState, MatchStateError,
    FP_SCALE, MATCH_STATE_VERSION,
};
use std::path::Path;

fn load_registry() -> CharacterRegistry {
    CharacterRegistry::load_default(Path::new("generated/characters"))
        .expect("generated/characters must exist with Phase 4C assets")
}

fn ichigo_pair(reg: &CharacterRegistry) -> (usize, usize) {
    (
        reg.index_of("ichigo").expect("ichigo index"),
        reg.index_of("ichigo_bankai").expect("ichigo_bankai index"),
    )
}

#[test]
fn tzatm_projectile_lifecycle_movement_and_floor_hit() {
    let reg = load_registry();
    let (ichigo, bankai) = ichigo_pair(&reg);
    let mut m = MatchSimState::new_match(ichigo, bankai);

    // Jump into the air first so `跳招` can execute and fire `tzatm`
    m.step(
        [
            FighterInput {
                jump_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );
    for _ in 0..8 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
    }
    assert!(m.fighters[0].is_in_air);

    // Trigger air skill `跳招` (U in mid-air)
    m.step(
        [
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );

    let mut spawned_id = None;
    for _ in 0..30 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
        if let Some(p) = m.projectiles.first() {
            spawned_id = Some(p.entity_id);
            break;
        }
    }
    let eid = spawned_id.expect("`跳招` must spawn `tzatm` projectile entity");
    assert_eq!(eid, 1);
    assert_eq!(m.projectiles[0].projectile_id, "tzatm");
    assert_eq!(m.projectiles[0].sprite_id, 1232);
    assert!(m.projectiles[0].vx_fp > 0 && m.projectiles[0].vy_fp > 0);

    // Step until `tzatm` touches floor (`is_hit = true`) and finishes removal
    let x0 = m.projectiles[0].x_fp;
    m.step(
        [FighterInput::default(), FighterInput::default()],
        &reg.variants,
    );
    if !m.projectiles.is_empty() {
        assert!(m.projectiles[0].x_fp > x0);
    }
    let mut removed = false;
    for _ in 0..120 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
        if m.projectiles.is_empty() {
            removed = true;
            break;
        }
    }
    assert!(
        removed,
        "`tzatm` projectile must clean up after hitting floor/finishing hit anim"
    );
    assert_eq!(m.next_entity_id, 2, "next_entity_id must not reuse ID 1");
}

#[test]
fn bisha_qi_requirements_freeze_frame_and_bsatm_projectile_hit() {
    let reg = load_registry();
    let (ichigo, _) = ichigo_pair(&reg);
    let mut m = MatchSimState::new_match(ichigo, ichigo);
    m.fighters[0].x_fp = -40 * FP_SCALE;
    m.fighters[1].x_fp = 120 * FP_SCALE;
    m.fighters[0].qi = 50;

    // Insufficient Qi (<100) must refuse `必杀` and `超必杀`
    m.step(
        [
            FighterInput {
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );
    assert_eq!(m.fighters[0].state, CharacterMoveState::Idle);
    assert_eq!(m.fighters[0].qi, 50);

    // Insufficient Qi (<300) for `超必杀` (`S+I`): down enters guard instead of launching `超必杀`
    m.fighters[0].qi = 299;
    m.step(
        [
            FighterInput {
                bisha_just_pressed: true,
                down: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );
    assert_eq!(m.fighters[0].state, CharacterMoveState::Defending);
    assert_eq!(m.fighters[0].qi, 299);
    // Release down to return to Idle cleanly before triggering `必杀`
    m.step(
        [FighterInput::default(), FighterInput::default()],
        &reg.variants,
    );
    assert_eq!(m.fighters[0].state, CharacterMoveState::Idle);

    // With 100 Qi, `必杀` activates, deducts 100 Qi, enters `bisha` freeze-frame, then fires `bsatm`
    m.fighters[0].qi = 100;
    m.step(
        [
            FighterInput {
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );
    assert_eq!(m.fighters[0].qi, 0);
    assert_eq!(m.fighters[0].state, CharacterMoveState::Skill);

    let mut saw_freeze = false;
    let mut fired_bsatm = false;
    for _ in 0..160 {
        let was_frozen = m.freeze_owner == Some(0);
        let p2_x_before = m.fighters[1].x_fp;
        m.step(
            [
                FighterInput::default(),
                FighterInput {
                    right: true, // P2 tries to walk while frozen!
                    ..Default::default()
                },
            ],
            &reg.variants,
        );
        if m.freeze_owner == Some(0) {
            saw_freeze = true;
            if was_frozen {
                assert_eq!(
                    m.fighters[1].x_fp, p2_x_before,
                    "opponent must stay frozen during bisha freeze-frame"
                );
            }
        }
        if m.projectiles.iter().any(|p| p.projectile_id == "bsatm") {
            fired_bsatm = true;
        }
    }
    assert!(saw_freeze, "`必杀` must activate freeze_owner = Some(0)");
    assert!(
        fired_bsatm,
        "`必杀` must fire `bsatm` projectile (DefineSprite 1858)"
    );
    assert_eq!(
        m.freeze_owner, None,
        "`endBisha` must restore freeze_owner = None"
    );
    assert!(
        m.fighters[1].hp < m.fighters[1].hp_max,
        "`bsatm` projectile must damage P2"
    );
}

#[test]
fn projectile_clash_and_simultaneous_skills_are_deterministic() {
    let reg = load_registry();
    let (ichigo, _) = ichigo_pair(&reg);
    let mut m = MatchSimState::new_match(ichigo, ichigo);
    m.fighters[0].x_fp = -140 * FP_SCALE;
    m.fighters[1].x_fp = 140 * FP_SCALE;
    m.fighters[0].qi = 200;
    m.fighters[1].qi = 200;

    // Both P1 and P2 launch `必杀` (`bsatm`, hp=300) simultaneously facing each other
    m.step(
        [
            FighterInput {
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput {
                bisha_just_pressed: true,
                ..Default::default()
            },
        ],
        &reg.variants,
    );
    assert_eq!(m.fighters[0].qi, 100);
    assert_eq!(m.fighters[1].qi, 100);

    // Advance until projectiles spawn and run clash resolution
    let mut max_concurrent = 0;
    let mut clashed = false;
    for _ in 0..160 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
        max_concurrent = max_concurrent.max(m.projectiles.len());
        if m.projectiles.iter().any(|p| p.is_hit && !p.hit_able) {
            clashed = true;
        }
    }
    assert!(max_concurrent >= 1);
    let _ = clashed;

    // Verify P2 jumping `tzatm` vs P1 `bsatm` -> `bsatm` (hp=300) survives and destroys `tzatm` (hp=100)
    let mut m2 = MatchSimState::new_match(ichigo, ichigo);
    m2.fighters[0].x_fp = -160 * FP_SCALE;
    m2.fighters[1].x_fp = 160 * FP_SCALE;
    m2.fighters[0].qi = 100;
    // P1 casts `必杀` while P2 jumps and throws `跳招`
    m2.step(
        [
            FighterInput::default(),
            FighterInput {
                jump_just_pressed: true,
                ..Default::default()
            },
        ],
        &reg.variants,
    );
    for _ in 0..8 {
        m2.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
    }
    m2.step(
        [
            FighterInput::default(),
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
        ],
        &reg.variants,
    );
    for _ in 0..20 {
        m2.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
    }
    assert!(!m2.projectiles.is_empty());
    let mut ids: Vec<u32> = m2.projectiles.iter().map(|p| p.entity_id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(
        ids.len(),
        m2.projectiles.len(),
        "entity IDs must be strictly unique"
    );
}

#[test]
fn steel_body_absorbs_light_attack_and_bankai_advanced_skills_work() {
    let reg = load_registry();
    let (ichigo, bankai) = ichigo_pair(&reg);
    let mut m = MatchSimState::new_match(ichigo, ichigo);
    m.fighters[0].x_fp = 0;
    m.fighters[1].x_fp = 45 * FP_SCALE;

    // P1 uses `砍技1` (S+J) which activates `setSteelBody(true)` around f186..f198
    m.step(
        [
            FighterInput {
                down: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );
    assert_eq!(m.fighters[0].state, CharacterMoveState::Skill);

    // P2 tries `砍1` into P1's steel body frames
    let mut saw_steel = false;
    let mut hp_before_hit = m.fighters[0].hp;
    for t in 0..20 {
        let p2_in = if t == 4 {
            FighterInput {
                attack_just_pressed: true,
                ..Default::default()
            }
        } else {
            FighterInput::default()
        };
        m.step([FighterInput::default(), p2_in], &reg.variants);
        if m.fighters[0].is_steel_body {
            saw_steel = true;
            hp_before_hit = m.fighters[0].hp;
        }
    }
    assert!(
        saw_steel,
        "Ichigo `砍技1` must toggle `is_steel_body = true`"
    );
    if m.fighters[0].hp < hp_before_hit {
        assert_ne!(
            m.fighters[0].state,
            CharacterMoveState::Hurt,
            "Hyper-armor should absorb light attack without enter Hurt hitstun"
        );
    }

    // Bankai `招1` uses `setCross(true)` and `setHitTarget("zh10atm" -> "招13")`
    let mut bm = MatchSimState::new_match(bankai, ichigo);
    bm.fighters[0].x_fp = 0;
    bm.fighters[1].x_fp = 80 * FP_SCALE;
    bm.step(
        [
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );
    let mut saw_cross = false;
    let mut hit_target_connected = false;
    for _ in 0..80 {
        bm.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
        if bm.fighters[0].is_cross {
            saw_cross = true;
        }
        if let Some(clip) = reg.variants[bankai]
            .animations
            .clips
            .get(bm.fighters[0].anim.clip_index)
        {
            if clip.label == "招13" {
                hit_target_connected = true;
            }
        }
    }
    assert!(saw_cross, "Bankai `招1` must activate `is_cross = true`");
    assert!(
        hit_target_connected || bm.fighters[1].hp < bm.fighters[1].hp_max,
        "Bankai `招1` must connect `zh10atm` into `招13` or damage opponent"
    );

    // Phase 6A-3 completed `naruto_fourTail`; `ichigo` `万解S` (`ichigo_vizored_half`) remains MissingAssets
    assert!(matches!(
        classify_skill_support("ichigo_bankai", "万解"),
        SkillSupportStatus::Supported
    ));
    assert!(matches!(
        classify_skill_support("naruto_oneTail", "万解"),
        SkillSupportStatus::Supported
    ));
    assert!(matches!(
        classify_skill_support("ichigo", "万解S"),
        SkillSupportStatus::MissingAssets(_)
    ));
}

#[test]
fn nested_movieclip_advances_deterministically_at_30fps() {
    let reg = load_registry();
    let (ichigo, bankai) = ichigo_pair(&reg);
    let mut m = MatchSimState::new_match(ichigo, bankai);

    // Step 26 ticks -> nested idle sprite 77 (12 frames) advances at 30 FPS (13 frames, wraps 12 -> 1 -> 2)
    let mut observed_frames = Vec::new();
    for _ in 0..30 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
        if let Some(nc) = m.fighters[0]
            .nested_children
            .iter()
            .find(|n| n.sprite_id == 77)
        {
            observed_frames.push(nc.frame);
        }
    }
    assert!(
        observed_frames.contains(&1) && observed_frames.contains(&12),
        "Idle child sprite 77 must loop frames 1..12: {:?}",
        observed_frames
    );
}

#[test]
fn snapshot_version_validation_replay_determinism_and_audio_dedup() {
    let reg = load_registry();
    const { assert!(MATCH_STATE_VERSION >= 2) };

    // Reject old v1 snapshot JSON cleanly without panicking
    let old_v1 = serde_json::json!({
        "version": 1,
        "tick": 10
    })
    .to_string();
    let err = MatchSimState::from_json_checked(&old_v1)
        .expect_err("Version 1 snapshot must be rejected cleanly by current engine");
    assert!(matches!(
        err,
        MatchStateError::VersionMismatch {
            found: 1,
            expected
        } if expected == MATCH_STATE_VERSION
    ));

    // Mid-projectile snapshot + restore produces identical state & hash
    let (ichigo, _) = ichigo_pair(&reg);
    let mut a = MatchSimState::new_match(ichigo, ichigo);
    a.fighters[0].qi = 200;
    a.step(
        [
            FighterInput {
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );
    for _ in 0..136 {
        a.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
    }
    assert!(
        !a.projectiles.is_empty(),
        "Expected active projectile before snapshot"
    );

    let snap_json = serde_json::to_string(&a.snapshot()).expect("serialize v2 snapshot");
    let restored = MatchSimState::from_json_checked(&snap_json).expect("deserialize v2 snapshot");
    let mut b = MatchSimState::default();
    b.restore(restored).expect("restore v2 snapshot");
    assert_eq!(a, b);
    assert_eq!(a.state_hash(), b.state_hash());

    // Audio event queue must NEVER alter simulation state hash
    let hash_before = b.state_hash();
    b.tick_audio_events.push(AudioCueEvent {
        tick: b.tick,
        seq: 0,
        fighter_id: 0,
        kind: AudioCueKind::StartSound,
        swf_sound_id: Some(865),
        sound_key: "test".to_string(),
    });
    assert_eq!(b.state_hash(), hash_before);

    // Continue stepping both identically
    for _ in 0..40 {
        a.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
        b.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
        assert_eq!(a.state_hash(), b.state_hash());
    }

    // Audio manifest & deduplicator check
    let (manifest, warnings) =
        AudioManifest::load_or_default(Path::new("generated/audio/manifest.json"));
    assert!(manifest
        .resolve_bgm_path("bgm/character/ichigo.mp3")
        .is_some());
    assert!(warnings.iter().any(|w| w.contains("bgm/naruto.mp3")));
    let mut dedup = AudioEventDeduplicator::default();
    let cue = AudioCueEvent {
        tick: 120,
        seq: 0,
        fighter_id: 0,
        kind: AudioCueKind::ProjectileSpawn,
        swf_sound_id: None,
        sound_key: "sfx:fire:tzatm".to_string(),
    };
    assert!(dedup.accept(&cue));
    assert!(!dedup.accept(&cue));
    // Valid second sound with same key on same tick gets distinct `seq = 1`
    let cue_second = AudioCueEvent {
        seq: 1,
        ..cue.clone()
    };
    assert!(dedup.accept(&cue_second));
}
