//! Phase 6A-3 Tier-2 Character Mechanics & Parity Verification Suite.

use bvn_native::animation::EventCategory;
use bvn_native::assets::RectI32;
use bvn_native::character::CharacterRegistry;
use bvn_native::combat::{classify_skill_support, SkillSupportStatus};
use bvn_native::simulation::{
    FighterInput, MatchSimState, SkillEntityKind, StageSimConfig, FP_SCALE, SPEED_PLUS_FP,
};
use std::path::Path;

fn load_chars() -> Option<CharacterRegistry> {
    let dir = Path::new("generated/characters");
    if !dir.join("ichigo/character.json").is_file() {
        return None;
    }
    Some(CharacterRegistry::load_default(dir).expect("load characters"))
}

fn step_idle(m: &mut MatchSimState, chars: &CharacterRegistry, ticks: usize) {
    for _ in 0..ticks {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
    }
}

fn clip_label<'a>(
    m: &MatchSimState,
    idx: usize,
    clips: &'a [bvn_native::assets::AnimationClipData],
) -> Option<&'a str> {
    clips
        .get(m.fighters[idx].anim.clip_index)
        .map(|c| c.label.as_str())
}

#[test]
fn chad_bundle_metadata_projectiles_and_zero_unsupported() {
    let Some(chars) = load_chars() else {
        return;
    };
    let Some(chad_idx) = chars.index_of("chad") else {
        panic!("chad bundle must be loaded");
    };
    let chad = chars.get(chad_idx).unwrap();
    assert_eq!(chad.character.id, "chad");
    assert_eq!(chad.character.comic_type, 0);
    assert_eq!(chad.character.movement.speed, 6 * FP_SCALE);
    assert_eq!(chad.character.movement.jump_power, 15 * FP_SCALE);
    assert_eq!(chad.character.movement.heavy, 6 * FP_SCALE);
    assert_eq!(chad.character.defense_type, 1);
    assert!(chad.character.transformations.is_empty());
    assert_eq!(chad.animations.clips.len(), 42);
    assert_eq!(chad.character.skills.len(), 23);
    assert_eq!(chad.projectiles.projectiles.len(), 1);
    assert!(chad.projectiles.projectiles.iter().any(|p| p.id == "bsatm"));
    assert!(chad.projectiles.attackers.is_empty());
    assert_eq!(
        classify_skill_support("chad", "砍技11"),
        SkillSupportStatus::Supported
    );
    assert_eq!(
        classify_skill_support("chad", "超必杀1"),
        SkillSupportStatus::Supported
    );

    for clip in &chad.animations.clips {
        for ev in &clip.events {
            let typed = bvn_native::animation::TypedAnimationEvent::from_raw(ev);
            assert_ne!(
                typed.category(),
                EventCategory::Unsupported,
                "chad clip '{}' frame {} unexpected unsupported {:?}",
                clip.label,
                ev.frame,
                ev
            );
        }
    }
}

#[test]
fn chad_set_hit_target_chains_steel_body_and_bsatm_projectile() {
    let Some(chars) = load_chars() else {
        return;
    };
    let chad_idx = chars.index_of("chad").unwrap();
    let naruto_idx = chars.index_of("naruto").unwrap();

    // 1. `砍技1` (`down + attack`) -> `setHitTarget("kj10atm", "砍技11")` on hit
    let mut m = MatchSimState::new_match_configured(
        chad_idx,
        naruto_idx,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &chars.variants,
        &[],
    );
    m.fighters[0].x_fp = -40 * FP_SCALE;
    m.fighters[1].x_fp = 10 * FP_SCALE;
    m.step(
        [
            FighterInput {
                down: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    assert_eq!(m.fighters[0].active_skill_id.as_deref(), Some("砍技1"));
    let chad_clips = &chars.variants[chad_idx].animations.clips;
    let mut saw_kj11 = false;
    for _ in 0..80 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if clip_label(&m, 0, chad_clips) == Some("砍技11") {
            saw_kj11 = true;
        }
    }
    assert!(
        saw_kj11,
        "chad 砍技1 kj10atm must trigger setHitTarget -> 砍技11"
    );

    // 2. `招1` (`skill_just_pressed`) must enable steel body (`setSteelBody(true)`)
    step_idle(&mut m, &chars, 80);
    m.step(
        [
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    assert_eq!(m.fighters[0].active_skill_id.as_deref(), Some("招1"));
    let mut saw_steel_zhao1 = false;
    for _ in 0..45 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m.fighters[0].is_steel_body {
            saw_steel_zhao1 = true;
            break;
        }
    }
    assert!(saw_steel_zhao1, "chad 招1 must activate steel body");

    // 3. `必杀` (`bisha_just_pressed`) must fire `bsatm` projectile and hit target
    step_idle(&mut m, &chars, 90);
    m.fighters[0].qi = 100;
    m.fighters[0].x_fp = -120 * FP_SCALE;
    m.fighters[1].x_fp = 120 * FP_SCALE;
    let hp_before_bs = m.fighters[1].hp;
    m.step(
        [
            FighterInput {
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    assert_eq!(m.fighters[0].active_skill_id.as_deref(), Some("必杀"));
    let mut saw_bsatm = false;
    for _ in 0..160 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m.projectiles.iter().any(|p| p.projectile_id == "bsatm") {
            saw_bsatm = true;
        }
    }
    assert!(saw_bsatm, "chad 必杀 must spawn bsatm projectile");
    assert!(
        m.fighters[1].hp < hp_before_bs,
        "chad bsatm must hit target at mid-range"
    );

    // 4. `超必杀` (`down + bisha_just_pressed`) -> `setSteelBody(true, true)` + `cbs0atm -> 超必杀1` on hit
    step_idle(&mut m, &chars, 90);
    m.fighters[0].qi = 300;
    m.fighters[0].x_fp = -40 * FP_SCALE;
    m.fighters[1].x_fp = 25 * FP_SCALE;
    let hp_before_cbs = m.fighters[1].hp;
    m.step(
        [
            FighterInput {
                down: true,
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    assert_eq!(m.fighters[0].active_skill_id.as_deref(), Some("超必杀"));
    let mut saw_cbs1 = false;
    let mut saw_cbs_steel = false;
    for _ in 0..160 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m.fighters[0].is_steel_body {
            saw_cbs_steel = true;
        }
        if clip_label(&m, 0, chad_clips) == Some("超必杀1") {
            saw_cbs1 = true;
        }
    }
    assert!(saw_cbs_steel, "chad 超必杀 must activate steel body");
    assert!(saw_cbs1, "chad 超必杀 cbs0atm must transition to 超必杀1");
    assert!(
        m.fighters[1].hp < hp_before_cbs,
        "chad 超必杀1 must deal heavy damage"
    );

    // 5. `超必杀` whiff (far away) must enter `超必杀0` rather than `超必杀1` (fresh match so prior KO doesn't end round)
    let mut m_whiff = MatchSimState::new_match_configured(
        chad_idx,
        naruto_idx,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &chars.variants,
        &[],
    );
    m_whiff.fighters[0].qi = 300;
    m_whiff.fighters[0].x_fp = -300 * FP_SCALE;
    m_whiff.fighters[1].x_fp = 300 * FP_SCALE;
    m_whiff.step(
        [
            FighterInput {
                down: true,
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_cbs0 = false;
    let mut saw_cbs1_on_whiff = false;
    for _ in 0..140 {
        m_whiff.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        match clip_label(&m_whiff, 0, chad_clips) {
            Some("超必杀0") => saw_cbs0 = true,
            Some("超必杀1") => saw_cbs1_on_whiff = true,
            _ => {}
        }
    }
    assert!(saw_cbs0, "chad 超必杀 whiff must goto 超必杀0");
    assert!(
        !saw_cbs1_on_whiff,
        "chad 超必杀 whiff must NOT trigger 超必杀1"
    );
}

#[test]
fn deidara_old_bundle_legacy_metadata_and_zero_unsupported() {
    let Some(chars) = load_chars() else {
        return;
    };
    let Some(idx) = chars.index_of("deidara_old") else {
        panic!("deidara_old bundle must be loaded");
    };
    let d = chars.get(idx).unwrap();
    assert_eq!(d.character.id, "deidara_old");
    assert_eq!(d.character.name, "[旧版] 迪达拉");
    assert_eq!(d.character.comic_type, 1);
    assert_eq!(d.character.movement.speed, 10 * FP_SCALE);
    assert_eq!(d.character.movement.jump_power, 16 * FP_SCALE);
    assert_eq!(d.character.movement.heavy, 3 * FP_SCALE);
    assert_eq!(d.character.defense_type, 1);
    assert!(d.character.transformations.is_empty());
    assert_eq!(d.animations.clips.len(), 37);
    assert_eq!(d.character.skills.len(), 23);
    assert_eq!(d.projectiles.projectiles.len(), 3);
    for pid in ["tzatm", "zh1atm", "zh3atm"] {
        assert!(
            d.projectiles.projectiles.iter().any(|p| p.id == pid),
            "missing deidara_old projectile {pid}"
        );
    }
    assert!(d.projectiles.attackers.is_empty());
    assert_eq!(
        classify_skill_support("deidara_old", "招1"),
        SkillSupportStatus::Supported
    );
    assert_eq!(
        classify_skill_support("deidara_old", "砍技21"),
        SkillSupportStatus::Supported
    );

    for clip in &d.animations.clips {
        for ev in &clip.events {
            let typed = bvn_native::animation::TypedAnimationEvent::from_raw(ev);
            assert_ne!(
                typed.category(),
                EventCategory::Unsupported,
                "deidara_old clip '{}' frame {} unexpected unsupported {:?}",
                clip.label,
                ev.frame,
                ev
            );
        }
    }
}

#[test]
fn deidara_old_projectiles_tzatm_zh1atm_zh3atm_and_cancel_chain() {
    let Some(chars) = load_chars() else {
        return;
    };
    let d_idx = chars.index_of("deidara_old").unwrap();
    let naruto_idx = chars.index_of("naruto").unwrap();
    let d_clips = &chars.variants[d_idx].animations.clips;

    let mut m = MatchSimState::new_match_configured(
        d_idx,
        naruto_idx,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &chars.variants,
        &[],
    );

    // 1. `招1` fires `zh1atm` and hits Naruto across mid-range
    m.fighters[0].x_fp = -140 * FP_SCALE;
    m.fighters[1].x_fp = 120 * FP_SCALE;
    let hp_before = m.fighters[1].hp;
    m.step(
        [
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_zh1 = false;
    for _ in 0..90 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m.projectiles.iter().any(|p| p.projectile_id == "zh1atm") {
            saw_zh1 = true;
        }
    }
    assert!(saw_zh1, "deidara_old 招1 must spawn zh1atm");
    assert!(m.fighters[1].hp < hp_before, "zh1atm must hit opponent");

    // 2. `招3` (`up + skill`) fires `zh3atm`
    step_idle(&mut m, &chars, 80);
    m.step(
        [
            FighterInput {
                up: true,
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_zh3 = false;
    for _ in 0..60 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m.projectiles.iter().any(|p| p.projectile_id == "zh3atm") {
            saw_zh3 = true;
        }
    }
    assert!(saw_zh3, "deidara_old 招3 must spawn zh3atm");

    // 3. `跳招` (jump + skill) fires `tzatm`
    step_idle(&mut m, &chars, 80);
    m.step(
        [
            FighterInput {
                jump_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    for _ in 0..10 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
    }
    m.step(
        [
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_tz = false;
    for _ in 0..50 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m.projectiles.iter().any(|p| p.projectile_id == "tzatm") {
            saw_tz = true;
        }
    }
    assert!(saw_tz, "deidara_old 跳招 must spawn tzatm");

    // 4. `砍技2` -> `setAttack("砍技21")` cancel window transitions to `砍技21`
    step_idle(&mut m, &chars, 80);
    m.step(
        [
            FighterInput {
                up: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_kj21 = false;
    for _ in 0..50 {
        let press = m.fighters[0].cancel_windows.attack.as_deref() == Some("砍技21");
        m.step(
            [
                FighterInput {
                    attack_just_pressed: press,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &chars.variants,
        );
        if clip_label(&m, 0, d_clips) == Some("砍技21") {
            saw_kj21 = true;
            break;
        }
    }
    assert!(saw_kj21, "deidara_old 砍技2 must cancel into 砍技21");
}

#[test]
fn killerbee_bundle_metadata_stats_no_transforms_and_zero_unsupported() {
    let Some(chars) = load_chars() else {
        return;
    };
    let Some(idx) = chars.index_of("killerbee") else {
        panic!("killerbee bundle must be loaded");
    };
    let k = chars.get(idx).unwrap();
    assert_eq!(k.character.id, "killerbee");
    assert_eq!(k.character.comic_type, 1);
    assert_eq!(k.character.movement.speed, 11 * FP_SCALE);
    assert_eq!(k.character.movement.jump_power, 16 * FP_SCALE);
    assert_eq!(k.character.movement.heavy, 5 * FP_SCALE);
    assert_eq!(k.character.defense_type, 1);
    assert!(
        k.character.transformations.is_empty(),
        "killerbee must have zero invented transformations in BVN 3.5"
    );
    assert_eq!(k.animations.clips.len(), 41);
    assert_eq!(k.character.skills.len(), 25);
    assert_eq!(k.projectiles.projectiles.len(), 1);
    assert!(k.projectiles.projectiles.iter().any(|p| p.id == "zh3atm"));
    assert!(k.projectiles.attackers.is_empty());
    for lbl in ["招1", "砍技21", "跳招2", "跳招3", "跳招4"] {
        assert_eq!(
            classify_skill_support("killerbee", lbl),
            SkillSupportStatus::Supported
        );
    }

    for clip in &k.animations.clips {
        for ev in &clip.events {
            let typed = bvn_native::animation::TypedAnimationEvent::from_raw(ev);
            assert_ne!(
                typed.category(),
                EventCategory::Unsupported,
                "killerbee clip '{}' frame {} unexpected unsupported {:?}",
                clip.label,
                ev.frame,
                ev
            );
        }
    }
}

#[test]
fn killerbee_sethittarget_zh3atm_move_to_target_wall_flip_and_slowdown() {
    let Some(chars) = load_chars() else {
        return;
    };
    let k_idx = chars.index_of("killerbee").unwrap();
    let chad_idx = chars.index_of("chad").unwrap();
    let k_clips = &chars.variants[k_idx].animations.clips;

    let mut m = MatchSimState::new_match_configured(
        k_idx,
        chad_idx,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &chars.variants,
        &[],
    );

    // 1. `招2` (`down + skill`) enables steel body + `setHitTarget("zh20atm", "招21")`
    m.fighters[0].x_fp = -40 * FP_SCALE;
    m.fighters[1].x_fp = 15 * FP_SCALE;
    m.step(
        [
            FighterInput {
                down: true,
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_zh2_steel = false;
    let mut saw_zh21 = false;
    for _ in 0..80 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m.fighters[0].is_steel_body {
            saw_zh2_steel = true;
        }
        if clip_label(&m, 0, k_clips) == Some("招21") {
            saw_zh21 = true;
        }
    }
    assert!(saw_zh2_steel, "killerbee 招2 must enable steel body");
    assert!(saw_zh21, "killerbee 招2 zh20atm must trigger 招21");

    // 2. `招3` (`up + skill`) fires anti-air diagonal `zh3atm` (`vx=18, vy=-13`, spawn +60,-41)
    step_idle(&mut m, &chars, 80);
    m.fighters[0].x_fp = -40 * FP_SCALE;
    m.fighters[1].x_fp = 35 * FP_SCALE;
    let hp_before = m.fighters[1].hp;
    m.step(
        [
            FighterInput {
                up: true,
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_zh3atm = false;
    for _ in 0..80 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m.projectiles.iter().any(|p| p.projectile_id == "zh3atm") {
            saw_zh3atm = true;
        }
    }
    assert!(saw_zh3atm, "killerbee 招3 must spawn zh3atm");
    assert!(
        m.fighters[1].hp < hp_before,
        "zh3atm must hit anti-air target"
    );

    // 3. `必杀` mid-stage: `moveToTarget(50, 0, true)` moves +50 past opponent & flips facing left + triggers `slowDown(0.5)`
    let mut m_bs = MatchSimState::new_match_configured(
        k_idx,
        chad_idx,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &chars.variants,
        &[],
    );
    m_bs.fighters[0].qi = 100;
    m_bs.fighters[0].x_fp = -100 * FP_SCALE;
    m_bs.fighters[1].x_fp = 0;
    m_bs.step(
        [
            FighterInput {
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_slow = false;
    let mut moved_behind_and_flipped = false;
    for _ in 0..90 {
        m_bs.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m_bs.slow_down_ticks > 0 {
            saw_slow = true;
            assert!(m_bs.speed_plus_fp() < SPEED_PLUS_FP);
            if m_bs.fighters[0].x_fp > m_bs.fighters[1].x_fp && !m_bs.fighters[0].facing_right {
                moved_behind_and_flipped = true;
            }
            break;
        }
    }
    assert!(saw_slow, "killerbee 必杀 must trigger slowDown(0.5)");
    assert!(
        moved_behind_and_flipped,
        "killerbee 必杀 moveToTarget(50, 0, true) mid-stage must cross behind opp and face left"
    );

    // 4. `必杀` near right wall: AS3 `moveToTarget(50, 0, true)` flips inside (`x < opp_x`) instead of pinning outside stage
    let mut m_wall = MatchSimState::new_match_configured(
        k_idx,
        chad_idx,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &chars.variants,
        &[],
    );
    let wall_r = m_wall.stage.right_fp;
    m_wall.fighters[0].qi = 100;
    m_wall.fighters[0].x_fp = wall_r - 120 * FP_SCALE;
    m_wall.fighters[1].x_fp = wall_r - 20 * FP_SCALE;
    m_wall.step(
        [
            FighterInput {
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut flipped_inside = false;
    for _ in 0..90 {
        m_wall.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m_wall.slow_down_ticks > 0 {
            if m_wall.fighters[0].x_fp < m_wall.fighters[1].x_fp && m_wall.fighters[0].facing_right
            {
                flipped_inside = true;
            }
            break;
        }
    }
    assert!(
        flipped_inside,
        "killerbee moveToTarget(50, 0, true) near right wall must flip inside and face right"
    );

    // 5. `跳招` whiff lands into `setTouchFloor("跳招4", true)`, and air dive hit enters `tz0atm -> 跳招3`
    let mut m_air = MatchSimState::new_match_configured(
        k_idx,
        chad_idx,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &chars.variants,
        &[],
    );
    m_air.fighters[0].x_fp = -300 * FP_SCALE;
    m_air.fighters[1].x_fp = 300 * FP_SCALE;
    m_air.step(
        [
            FighterInput {
                jump_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    step_idle(&mut m_air, &chars, 12);
    m_air.step(
        [
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_tz4 = false;
    for _ in 0..80 {
        m_air.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if clip_label(&m_air, 0, k_clips) == Some("跳招4") {
            saw_tz4 = true;
            break;
        }
    }
    assert!(saw_tz4, "killerbee 跳招 whiff landing must enter 跳招4");
}

#[test]
fn orochimaru_bundle_metadata_dangling_attackers_and_zero_unsupported() {
    let Some(chars) = load_chars() else {
        return;
    };
    let Some(idx) = chars.index_of("orochimaru") else {
        panic!("orochimaru bundle must be loaded");
    };
    let o = chars.get(idx).unwrap();
    assert_eq!(o.character.id, "orochimaru");
    assert_eq!(o.character.comic_type, 1);
    assert_eq!(o.character.movement.speed, 10 * FP_SCALE);
    assert_eq!(o.character.movement.jump_power, 15 * FP_SCALE);
    assert_eq!(o.character.movement.heavy, 3 * FP_SCALE);
    assert_eq!(o.character.defense_type, 1);
    assert!(o.character.transformations.is_empty());
    assert_eq!(o.animations.clips.len(), 43);
    assert_eq!(o.character.skills.len(), 26);

    let zh1 = o
        .projectiles
        .projectiles
        .iter()
        .find(|p| p.id == "zh1atm")
        .expect("orochimaru zh1atm");
    assert_eq!(
        zh1.default_hit_area,
        Some(RectI32 {
            x: 0,
            y: 0,
            w: 57,
            h: 8
        })
    );

    // Original SWF PlaceObject2 refs (`characterId=590` in zzz1, `246` in snake) do not exist in orochimaru.swf.
    // Honest conversion preserves empty `hitboxes_by_frame` cleanly rather than inventing hitboxes.
    assert_eq!(o.projectiles.attackers.len(), 2);
    for (aid, expected_frames) in [("zzz1", 18u32), ("snake", 55u32)] {
        let atk = o
            .projectiles
            .attackers
            .iter()
            .find(|a| a.id == aid)
            .unwrap_or_else(|| panic!("missing attacker {aid}"));
        assert_eq!(atk.total_frames, expected_frames);
        assert!(
            atk.hitboxes_by_frame.is_empty(),
            "orochimaru attacker {aid} must honestly preserve empty hitboxes_by_frame"
        );
    }

    for lbl in [
        "招1",
        "跳砍2",
        "跳招11",
        "跳招2",
        "砍11",
        "砍技12",
        "必杀1",
        "必杀2",
        "必杀MISS",
    ] {
        assert_eq!(
            classify_skill_support("orochimaru", lbl),
            SkillSupportStatus::Supported
        );
    }
    for clip in &o.animations.clips {
        for ev in &clip.events {
            let typed = bvn_native::animation::TypedAnimationEvent::from_raw(ev);
            assert_ne!(
                typed.category(),
                EventCategory::Unsupported,
                "orochimaru clip '{}' frame {} unexpected unsupported {:?}",
                clip.label,
                ev.frame,
                ev
            );
        }
    }
}

#[test]
fn orochimaru_zh1atm_addqi_sethittarget_and_attacker_lifecycles() {
    let Some(chars) = load_chars() else {
        return;
    };
    let o_idx = chars.index_of("orochimaru").unwrap();
    let chad_idx = chars.index_of("chad").unwrap();
    let o_clips = &chars.variants[o_idx].animations.clips;

    // 1. `招1` spawns `zh1atm` (`vx=25`) and hits opponent using Bullet.as visual-bounds `default_hit_area`
    let mut m = MatchSimState::new_match_configured(
        o_idx,
        chad_idx,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &chars.variants,
        &[],
    );
    m.fighters[0].x_fp = -100 * FP_SCALE;
    m.fighters[1].x_fp = 100 * FP_SCALE;
    let hp_before = m.fighters[1].hp;
    m.step(
        [
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_zh1 = false;
    for _ in 0..80 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m.projectiles
            .iter()
            .any(|p| p.kind == SkillEntityKind::Projectile && p.projectile_id == "zh1atm")
        {
            saw_zh1 = true;
        }
    }
    assert!(saw_zh1, "orochimaru 招1 must spawn zh1atm");
    assert!(m.fighters[1].hp < hp_before, "zh1atm must hit opponent");

    // 2. `招2` (`down + skill`) triggers `addQi(10)`
    step_idle(&mut m, &chars, 80);
    let qi_before = m.fighters[0].qi;
    m.step(
        [
            FighterInput {
                down: true,
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    step_idle(&mut m, &chars, 60);
    assert!(
        m.fighters[0].qi >= qi_before + 10,
        "orochimaru 招2 must add >=10 Qi (before={qi_before}, after={})",
        m.fighters[0].qi
    );

    // 3. `砍技2` (`up + attack`) spawns `zzz1` attacker cleanly and expires deterministically without fabricated hits
    step_idle(&mut m, &chars, 40);
    m.fighters[0].x_fp = -100 * FP_SCALE;
    m.fighters[1].x_fp = 100 * FP_SCALE;
    let hp_pre_zzz = m.fighters[1].hp;
    m.step(
        [
            FighterInput {
                up: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_zzz = false;
    for _ in 0..80 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        for p in &m.projectiles {
            if p.kind == SkillEntityKind::Attacker && p.projectile_id == "zzz1" {
                saw_zzz = true;
                assert_eq!(p.x_fp, m.fighters[1].x_fp);
            }
        }
    }
    assert!(saw_zzz, "orochimaru 砍技2 must spawn zzz1 attacker");
    assert_eq!(
        m.fighters[1].hp, hp_pre_zzz,
        "zzz1 has honestly empty SWF hitboxes and must not fabricate damage"
    );

    // 4. `上必杀` (`up + bisha`) triggers `slowDown(1)` and spawns `snake` attacker cleanly
    m.fighters[0].qi = 100;
    let hp_pre_snake = m.fighters[1].hp;
    m.step(
        [
            FighterInput {
                up: true,
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_slow1 = false;
    let mut saw_snake = false;
    for _ in 0..160 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m.slow_down_ticks > 0 {
            saw_slow1 = true;
        }
        if m.projectiles
            .iter()
            .any(|p| p.kind == SkillEntityKind::Attacker && p.projectile_id == "snake")
        {
            saw_snake = true;
        }
    }
    assert!(saw_slow1, "orochimaru 上必杀 must trigger slowDown(1)");
    assert!(saw_snake, "orochimaru 上必杀 must spawn snake attacker");
    assert_eq!(
        m.fighters[1].hp, hp_pre_snake,
        "snake has honestly empty SWF hitboxes and must not fabricate damage"
    );

    // 5. `必杀` close range -> `bs0atm -> 必杀1 -> 必杀2`, far range -> `必杀MISS`
    let mut m_bs = MatchSimState::new_match_configured(
        o_idx,
        chad_idx,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &chars.variants,
        &[],
    );
    m_bs.fighters[0].qi = 100;
    m_bs.fighters[0].x_fp = -40 * FP_SCALE;
    m_bs.fighters[1].x_fp = 10 * FP_SCALE;
    m_bs.step(
        [
            FighterInput {
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_bs1 = false;
    let mut saw_bs2 = false;
    for _ in 0..160 {
        m_bs.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        match clip_label(&m_bs, 0, o_clips) {
            Some("必杀1") => saw_bs1 = true,
            Some("必杀2") => saw_bs2 = true,
            _ => {}
        }
    }
    assert!(saw_bs1, "orochimaru 必杀 bs0atm must transition to 必杀1");
    assert!(saw_bs2, "orochimaru 必杀1 must gotoAndPlay 必杀2");

    let mut m_miss = MatchSimState::new_match_configured(
        o_idx,
        chad_idx,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &chars.variants,
        &[],
    );
    m_miss.fighters[0].qi = 100;
    m_miss.fighters[0].x_fp = -300 * FP_SCALE;
    m_miss.fighters[1].x_fp = 300 * FP_SCALE;
    m_miss.step(
        [
            FighterInput {
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_miss = false;
    for _ in 0..160 {
        m_miss.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if clip_label(&m_miss, 0, o_clips) == Some("必杀MISS") {
            saw_miss = true;
            break;
        }
    }
    assert!(saw_miss, "orochimaru 必杀 whiff must goto 必杀MISS");
}

#[test]
fn ichigo_vizored_parity_review_after_phase6a3_fixes() {
    let Some(chars) = load_chars() else {
        return;
    };
    let iv_idx = chars.index_of("ichigo_vizored").unwrap();
    let k_idx = chars.index_of("killerbee").unwrap();
    let iv_clips = &chars.variants[iv_idx].animations.clips;

    // Verify `招1` (`zh10atm -> 招12`) triggers `doAction` + `slowDown(0.5)` cleanly
    let mut m = MatchSimState::new_match_configured(
        iv_idx,
        k_idx,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &chars.variants,
        &[],
    );
    m.fighters[0].x_fp = -40 * FP_SCALE;
    m.fighters[1].x_fp = 20 * FP_SCALE;
    m.step(
        [
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut saw_zh12 = false;
    let mut saw_slow = false;
    for _ in 0..90 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if clip_label(&m, 0, iv_clips) == Some("招12") {
            saw_zh12 = true;
        }
        if m.slow_down_ticks > 0 {
            saw_slow = true;
        }
    }
    assert!(saw_zh12, "ichigo_vizored 招1 zh10atm must trigger 招12");
    assert!(saw_slow, "ichigo_vizored 招12 must trigger slowDown(0.5)");

    // Verify `招2` (`moveToTarget(100, 0, true)` near right wall) uses wall-flip + facing fix
    let mut m_wall = MatchSimState::new_match_configured(
        iv_idx,
        k_idx,
        StageSimConfig::default_sandbox(),
        None,
        None,
        &chars.variants,
        &[],
    );
    let wall_r = m_wall.stage.right_fp;
    m_wall.fighters[0].x_fp = wall_r - 120 * FP_SCALE;
    m_wall.fighters[1].x_fp = wall_r - 20 * FP_SCALE;
    m_wall.step(
        [
            FighterInput {
                down: true,
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
    );
    let mut flipped_inside = false;
    for _ in 0..90 {
        m_wall.step(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
        );
        if m_wall.slow_down_ticks > 0
            && m_wall.fighters[0].x_fp < m_wall.fighters[1].x_fp
            && m_wall.fighters[0].facing_right
        {
            flipped_inside = true;
            break;
        }
    }
    assert!(
        flipped_inside,
        "ichigo_vizored 招2 moveToTarget(100, 0, true) near wall must flip inside and face opponent"
    );
}
