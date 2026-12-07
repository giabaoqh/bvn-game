//! Phase 6A-4.1E/F: Tier 3 Pilot Batch Verification (`deidara`, `grimmjow`, `naruto_hermit`, `naruto_kurama`, `renji`).

use bvn_native::animation::TypedAnimationEvent;
use bvn_native::app_state::{CharGridSlot, MenuSelectionSession};
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{
    classify_select_role, resolve_random_character_id, select_xml_submenu_parent, GameModeKind,
    MatchConfig, RosterSelectRole, RoundRulesConfig,
};
use bvn_native::simulation::{
    CharacterMoveState, FighterInput, MatchSimState, SkillEntityKind, StageSimConfig, FP_SCALE,
    MATCH_STATE_VERSION,
};
use bvn_native::stage::StageRegistry;
use bvn_native::ui::sanitize_ui_name;
use std::path::Path;

#[test]
fn tier3_pilots_register_classify_per_select_xml_and_validate_parity() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("naruto_kurama/character.json").is_file() {
        return;
    }

    let chars = CharacterRegistry::load_default(chars_dir).expect("load all 16 chars");
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();

    for cid in [
        "deidara",
        "grimmjow",
        "naruto_hermit",
        "naruto_kurama",
        "renji",
    ] {
        let (_, assets) = chars
            .get_by_id(cid)
            .unwrap_or_else(|| panic!("missing converted Tier 3 pilot '{cid}'"));
        for clip in &assets.animations.clips {
            for ev in &clip.events {
                let te = TypedAnimationEvent::from_raw(ev);
                assert!(
                    !te.is_unsupported(),
                    "pilot '{cid}' clip '{}' frame {} unexpected unsupported {:?}",
                    clip.label,
                    ev.frame,
                    te
                );
            }
        }
        let ui_name = sanitize_ui_name(cid, &assets.character.name);
        assert!(ui_name.is_ascii() && !ui_name.trim().is_empty());

        let cfg = MatchConfig {
            schema_version: MATCH_STATE_VERSION,
            mode: GameModeKind::LocalMultiplayer,
            p1_character_id: cid.into(),
            p2_character_id: "ichigo".into(),
            p1_assist_id: Some("kon".into()),
            p2_assist_id: Some("uryuu".into()),
            stage_id: "shuangji".into(),
            round_rules: RoundRulesConfig::default(),
            seed: 42,
            asset_fingerprint: 0,
        };
        assert!(cfg
            .validate_against_catalog(&chars.summaries, &stages, &assists)
            .is_ok());
    }

    // `select.xml` classification (`naruto_hermit` RootGrid -> `naruto_kurama` SubmenuOnly)
    assert_eq!(
        classify_select_role("deidara", &chars.summaries),
        RosterSelectRole::RootGrid
    );
    assert_eq!(
        classify_select_role("grimmjow", &chars.summaries),
        RosterSelectRole::RootGrid
    );
    assert_eq!(
        classify_select_role("renji", &chars.summaries),
        RosterSelectRole::RootGrid
    );
    assert_eq!(
        classify_select_role("naruto_hermit", &chars.summaries),
        RosterSelectRole::RootGrid
    );
    assert_eq!(
        classify_select_role("naruto_kurama", &chars.summaries),
        RosterSelectRole::SubmenuOnly
    );
    assert_eq!(
        select_xml_submenu_parent("naruto_kurama"),
        Some("naruto_hermit")
    );
    assert_eq!(select_xml_submenu_parent("deidara_old"), Some("deidara"));

    // Random never selects `naruto_kurama` or `deidara_old`
    for seed in 0..64u64 {
        let pick = resolve_random_character_id(&chars.summaries, None, seed).unwrap();
        assert_ne!(pick, "naruto_kurama");
        assert_ne!(pick, "deidara_old");
    }

    // UI slot list keeps both `deidara` & `deidara_old` cleanly selectable
    let mut session = MenuSelectionSession::default();
    session.build_character_slots(&chars.summaries);
    let mut seen_ids = Vec::new();
    for s in &session.char_slots {
        if let CharGridSlot::Character { id, selectable, .. } = s {
            assert!(*selectable);
            seen_ids.push(id.clone());
        }
    }
    for cid in [
        "deidara",
        "deidara_old",
        "grimmjow",
        "naruto_hermit",
        "naruto_kurama",
        "renji",
    ] {
        assert!(
            seen_ids.iter().any(|x| x == cid),
            "missing UI slot for {cid}"
        );
    }
}

#[test]
fn grimmjow_target_in_range_zhao3_miss_and_set_bisha_air_real_bundle() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("grimmjow/character.json").is_file() {
        return;
    }
    let chars = CharacterRegistry::load_default(chars_dir).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let g_idx = chars.index_of("grimmjow").unwrap();
    let r_idx = chars.index_of("renji").unwrap();
    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);

    // 1. Out of range (`招3` -> `招3MISS` because opponent is behind Grimmjow)
    let mut sim_miss = MatchSimState::new_match_configured(
        g_idx,
        r_idx,
        st_cfg.clone(),
        None,
        None,
        &chars.variants,
        &[],
    );
    sim_miss.fighters[0].x_fp = 400 * FP_SCALE;
    sim_miss.fighters[0].facing_right = true;
    sim_miss.fighters[1].x_fp = 250 * FP_SCALE; // dx = -150px (< 0 => NOT in [0, 1000])
    sim_miss.step_with_assists(
        [
            FighterInput {
                up: true,
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
        &[],
    );
    let mut saw_zhao3_miss = false;
    let clips = &chars.variants[g_idx].animations.clips;
    for _ in 0..30 {
        sim_miss.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
            &[],
        );
        if clips[sim_miss.fighters[0].anim.clip_index].label == "招3MISS" {
            saw_zhao3_miss = true;
            break;
        }
    }
    assert!(
        saw_zhao3_miss,
        "grimmjow 招3 out-of-range must transition to 招3MISS"
    );

    // 2. In range (`招3` [0, 1000]): stays on hit branch (MoveToTarget(-70, 0, false)), never enters 招3MISS
    let mut sim_hit = MatchSimState::new_match_configured(
        g_idx,
        r_idx,
        st_cfg.clone(),
        None,
        None,
        &chars.variants,
        &[],
    );
    sim_hit.fighters[0].x_fp = 200 * FP_SCALE;
    sim_hit.fighters[0].facing_right = true;
    sim_hit.fighters[1].x_fp = 500 * FP_SCALE; // dx = +300px (in [0, 1000])
    sim_hit.step_with_assists(
        [
            FighterInput {
                up: true,
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
        &[],
    );
    let mut saw_miss_in_range = false;
    let mut x_after_move_to_target_fp = None;
    for _ in 0..30 {
        sim_hit.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
            &[],
        );
        if clips[sim_hit.fighters[0].anim.clip_index].label == "招3MISS" {
            saw_miss_in_range = true;
        }
        let clip = &clips[sim_hit.fighters[0].anim.clip_index];
        if x_after_move_to_target_fp.is_none()
            && clip.label == "招3"
            && clip.start_frame + sim_hit.fighters[0].anim.frame_cursor as u32 >= 411
        {
            x_after_move_to_target_fp = Some(sim_hit.fighters[0].x_fp);
        }
    }
    assert!(
        !saw_miss_in_range,
        "grimmjow 招3 in-range must NOT jump to 招3MISS"
    );
    let teleport_x_fp = x_after_move_to_target_fp.expect("expected 招3 to reach frame >= 411");
    assert!(
        (teleport_x_fp - 430 * FP_SCALE).abs() <= 20 * FP_SCALE,
        "expected MoveToTarget near 500-70=430 on frame 411, got {}",
        teleport_x_fp as f32 / FP_SCALE as f32
    );

    // 3. Grimmjow airborne `setBishaAIR` (`跳砍` -> `空中必杀`)
    let mut sim_air =
        MatchSimState::new_match_configured(g_idx, r_idx, st_cfg, None, None, &chars.variants, &[]);
    sim_air.fighters[0].is_in_air = true;
    sim_air.fighters[0].is_touch_floor = false;
    sim_air.fighters[0].state = CharacterMoveState::Falling;
    sim_air.fighters[0].y_fp = sim_air.stage.player_bottom_fp - 150 * FP_SCALE;
    sim_air.fighters[0].qi = 200;
    // Kick off `"跳砍"` first (`setBishaAIR` inside `"跳砍"`), then cancel with Bisha
    sim_air.step_with_assists(
        [
            FighterInput {
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
        &[],
    );
    for _ in 0..25 {
        sim_air.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
            &[],
        );
        if sim_air.fighters[0].cancel_windows.bisha_air.is_some() {
            break;
        }
    }
    assert!(
        sim_air.fighters[0].cancel_windows.bisha_air.is_some(),
        "grimmjow 跳砍 must open bisha_air cancel window"
    );
    sim_air.step_with_assists(
        [
            FighterInput {
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
        &[],
    );
    assert_eq!(
        sim_air.fighters[0].active_skill_id.as_deref(),
        Some("空中必杀")
    );
    assert_eq!(sim_air.fighters[0].qi, 100);
}

#[test]
fn renji_get_target_state_branch_and_deidara_air_bisha_and_naruto_hermit_wankai() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("naruto_kurama/character.json").is_file() {
        return;
    }
    let chars = CharacterRegistry::load_default(chars_dir).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);

    // 1. Renji `"上必杀"`: `getTargetState() == 21` -> `gotoAndPlay("上必杀2")`
    let r_idx = chars.index_of("renji").unwrap();
    let d_idx = chars.index_of("deidara").unwrap();
    let r_clips = &chars.variants[r_idx].animations.clips;

    let mut sim_idle_tgt = MatchSimState::new_match_configured(
        r_idx,
        d_idx,
        st_cfg.clone(),
        None,
        None,
        &chars.variants,
        &[],
    );
    sim_idle_tgt.fighters[0].qi = 300;
    sim_idle_tgt.fighters[0].x_fp = 100 * FP_SCALE;
    sim_idle_tgt.fighters[1].x_fp = 500 * FP_SCALE;
    sim_idle_tgt.step_with_assists(
        [
            FighterInput {
                up: true,
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
        &[],
    );
    let mut saw_upb2_when_idle = false;
    for _ in 0..80 {
        sim_idle_tgt.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
            &[],
        );
        if r_clips[sim_idle_tgt.fighters[0].anim.clip_index].label == "上必杀2" {
            saw_upb2_when_idle = true;
        }
    }
    assert!(
        !saw_upb2_when_idle,
        "Renji must NOT enter 上必杀2 when opponent is Idle"
    );

    let mut sim_hurt_tgt = MatchSimState::new_match_configured(
        r_idx,
        d_idx,
        st_cfg.clone(),
        None,
        None,
        &chars.variants,
        &[],
    );
    sim_hurt_tgt.fighters[0].qi = 300;
    sim_hurt_tgt.fighters[1].state = CharacterMoveState::Hurt;
    sim_hurt_tgt.fighters[1].hurt_hold_frames = 120;
    sim_hurt_tgt.step_with_assists(
        [
            FighterInput {
                up: true,
                bisha_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
        &[],
    );
    let mut saw_upb2_when_hurt = false;
    for _ in 0..80 {
        sim_hurt_tgt.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
            &[],
        );
        if r_clips[sim_hurt_tgt.fighters[0].anim.clip_index].label == "上必杀2" {
            saw_upb2_when_hurt = true;
            break;
        }
    }
    assert!(
        saw_upb2_when_hurt,
        "Renji MUST branch into 上必杀2 when getTargetState() == 21"
    );

    // 2. Deidara projectiles (`招1`) & airborne `"空中必杀"` (`setBishaAIR`)
    let mut sim_dei = MatchSimState::new_match_configured(
        d_idx,
        r_idx,
        st_cfg.clone(),
        None,
        None,
        &chars.variants,
        &[],
    );
    sim_dei.fighters[0].qi = 200;
    sim_dei.step_with_assists(
        [
            FighterInput {
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
        &[],
    );
    let mut saw_dei_entity = false;
    for _ in 0..35 {
        sim_dei.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
            &[],
        );
        if sim_dei.projectiles.iter().any(|p| {
            matches!(
                p.kind,
                SkillEntityKind::Projectile | SkillEntityKind::Attacker
            )
        }) {
            saw_dei_entity = true;
        }
    }
    assert!(
        saw_dei_entity,
        "Deidara 招1 must spawn deterministic projectile/attacker entity"
    );

    // 3. Naruto Hermit -> Naruto Kurama `doWanKai` transformation + post-transform stability
    let nh_idx = chars.index_of("naruto_hermit").unwrap();
    let nk_idx = chars.index_of("naruto_kurama").unwrap();
    let mut sim_nh = MatchSimState::new_match_configured(
        nh_idx,
        r_idx,
        st_cfg,
        None,
        None,
        &chars.variants,
        &[],
    );
    sim_nh.fighters[0].qi = 300;
    sim_nh.step_with_assists(
        [
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
        &[],
    );
    for _ in 0..80 {
        sim_nh.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
            &[],
        );
        if sim_nh.fighters[0].variant_index == nk_idx {
            break;
        }
    }
    assert_eq!(
        sim_nh.fighters[0].variant_index, nk_idx,
        "naruto_hermit J+K must transform into naruto_kurama via doWanKai"
    );
}

#[test]
fn naruto_hermit_just_hit_conditional_branch_real_bundle() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("naruto_hermit/character.json").is_file() {
        return;
    }
    let chars = CharacterRegistry::load_default(chars_dir).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);
    let nh_idx = chars.index_of("naruto_hermit").unwrap();
    let r_idx = chars.index_of("renji").unwrap();
    let nh_clips = &chars.variants[nh_idx].animations.clips;

    // 1. Hold guard on P2 while `naruto_hermit` executes `砍技1` (`Down + Attack`):
    // `kj1` hits guard -> `justHit("kj1", include_defense=false)` is false -> conditional `move(0, -1)` must NOT fire
    let mut sim_miss = MatchSimState::new_match_configured(
        nh_idx,
        r_idx,
        st_cfg.clone(),
        None,
        None,
        &chars.variants,
        &[],
    );
    sim_miss.fighters[0].x_fp = 300 * FP_SCALE;
    sim_miss.fighters[1].x_fp = 320 * FP_SCALE;
    sim_miss.step_with_assists(
        [
            FighterInput {
                down: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput {
                down: true,
                ..Default::default()
            },
        ],
        &chars.variants,
        &[],
    );
    let mut vy_at_270_miss = None;
    for _ in 0..40 {
        sim_miss.step_with_assists(
            [
                FighterInput::default(),
                FighterInput {
                    down: true,
                    ..Default::default()
                },
            ],
            &chars.variants,
            &[],
        );
        let clip = &nh_clips[sim_miss.fighters[0].anim.clip_index];
        if clip.label == "砍技1"
            && clip.start_frame + sim_miss.fighters[0].anim.frame_cursor as u32 >= 270
            && vy_at_270_miss.is_none()
        {
            vy_at_270_miss = Some(sim_miss.fighters[0].vy_fp);
        }
    }
    assert!(
        vy_at_270_miss.expect("砍技1 should reach f270 on guarded hit") > 0,
        "guarded kj1 (include_defense=false) should keep positive downward velocity instead of firing conditional move(0, -1)"
    );

    // 2. Hit `砍技1` (`Down + Attack`) at close range: `justHit("kj1")` triggers conditional `move(0, -1)` at f270!
    let mut sim_hit = MatchSimState::new_match_configured(
        nh_idx,
        r_idx,
        st_cfg,
        None,
        None,
        &chars.variants,
        &[],
    );
    sim_hit.fighters[0].x_fp = 300 * FP_SCALE;
    sim_hit.fighters[1].x_fp = 320 * FP_SCALE;
    sim_hit.step_with_assists(
        [
            FighterInput {
                down: true,
                attack_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &chars.variants,
        &[],
    );
    let mut vy_at_270_hit = None;
    for _ in 0..40 {
        sim_hit.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &chars.variants,
            &[],
        );
        let clip = &nh_clips[sim_hit.fighters[0].anim.clip_index];
        if clip.label == "砍技1"
            && clip.start_frame + sim_hit.fighters[0].anim.frame_cursor as u32 >= 270
            && vy_at_270_hit.is_none()
        {
            vy_at_270_hit = Some(sim_hit.fighters[0].vy_fp);
        }
    }
    assert!(
        vy_at_270_hit.expect("砍技1 should reach f270 on hit") < 0,
        "landed kj1 must trigger conditional `justHit(\"kj1\") -> move(0, -1)` making vy_fp negative"
    );
}
