//! Phase 6A-4.3B: Tier-3 Advanced Mechanics, Conditionals, Roster Hierarchy & Snapshot State Hashing.

use bvn_native::assets::{
    AnimationClipData, CmpOp, ConditionExpr, LoadedCharacterAssets, RawAnimationEvent, RectI32,
};
use bvn_native::character::{CharacterMetadataSummary, CharacterRegistry};
use bvn_native::config::{classify_select_role, select_xml_submenu_parent, RosterSelectRole};
use bvn_native::simulation::{
    eval_fighter_condition, CharacterMoveState, FighterInput, MatchSimState, SkillEntityKind,
    SkillEntityState, FP_SCALE, MATCH_STATE_VERSION,
};
use std::path::Path;

fn make_clip(
    label: &str,
    start: u32,
    frames: Vec<u32>,
    loop_behavior: &str,
    events: Vec<RawAnimationEvent>,
) -> AnimationClipData {
    AnimationClipData {
        label: label.into(),
        start_frame: start,
        end_frame: *frames.last().unwrap_or(&start),
        frame_count: frames.len() as u32,
        fps: 30,
        duration_ticks_60hz: (frames.len() as u32) * 2,
        loop_behavior: loop_behavior.into(),
        loop_target: None,
        frames,
        events,
        follow_anchors: Default::default(),
    }
}

fn load_two_variants() -> Option<Vec<LoadedCharacterAssets>> {
    if !Path::new("generated/characters/ichigo/character.json").is_file() {
        return None;
    }
    let reg = CharacterRegistry::discover_metadata_only(Path::new("generated/characters"))
        .expect("discover");
    let mut reg_sub = CharacterRegistry::from_summaries(reg.summaries);
    reg_sub.ensure_loaded("ichigo").unwrap();
    reg_sub.ensure_loaded("naruto").unwrap();
    Some(reg_sub.variants)
}

#[test]
fn select_xml_hierarchy_fixes_sasuke_susanoo_old_and_obito_true_colors() {
    let summaries: Vec<CharacterMetadataSummary> = Vec::new();
    // `select.xml:32`: `<item moreFighter="sasuke_susanoo_old">sasuke_susanoo</item>`
    assert_eq!(
        select_xml_submenu_parent("sasuke_susanoo_old"),
        Some("sasuke_susanoo")
    );
    assert_eq!(
        classify_select_role("sasuke_susanoo_old", &summaries),
        RosterSelectRole::LegacyOldVariant
    );

    // `select.xml:69 & 136`: `obito_trueColors` appears BOTH in root grid and under `obito` submenu
    assert_eq!(select_xml_submenu_parent("obito_trueColors"), Some("obito"));
    assert_eq!(
        classify_select_role("obito_trueColors", &summaries),
        RosterSelectRole::DualListed
    );
    assert!(RosterSelectRole::DualListed.is_root_playable());
}

#[test]
fn move_target_end_act_restores_target_gravity_and_state_hash_tracks_entity_probes() {
    let Some(mut vars) = load_two_variants() else {
        return;
    };
    assert_eq!(MATCH_STATE_VERSION, 15);

    vars[0].animations.clips = vec![
        make_clip("站立", 1, vec![1, 2], "stop_at_end", vec![]),
        make_clip(
            "招2",
            10,
            vec![10, 11, 12],
            "end_to_idle",
            vec![
                RawAnimationEvent {
                    frame: 10,
                    controller: "mc_ctrler".into(),
                    method: "moveTarget".into(),
                    args: vec!["{\"x\":400,\"y\":250}".into()],
                    condition: None,
                },
                RawAnimationEvent {
                    frame: 11,
                    controller: "mc_ctrler".into(),
                    method: "endAct".into(),
                    args: vec![],
                    condition: None,
                },
            ],
        ),
    ];

    let mut sim = MatchSimState::new_match(0, 1);
    sim.fighters[1].y_fp = 260 * FP_SCALE;
    sim.step(
        [
            FighterInput {
                down: true,
                skill_just_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &vars,
    );
    assert!(
        !sim.fighters[1].is_apply_g,
        "moveTarget must suspend opponent gravity while active"
    );
    for _ in 0..3 {
        sim.step([FighterInput::default(), FighterInput::default()], &vars);
    }
    assert!(
        sim.fighters[0].move_target.is_none(),
        "endAct must clear caster move_target"
    );
    assert!(
        sim.fighters[1].is_apply_g,
        "endAct clearing move_target must restore opponent is_apply_g = true"
    );

    // State hash sensitivity check for SkillEntityState hit-probe fields
    let mut sim_a = MatchSimState::new_match(0, 1);
    sim_a.projectiles.push(SkillEntityState {
        entity_id: 1,
        owner_fighter_id: 0,
        owner_variant_index: 0,
        kind: SkillEntityKind::Attacker,
        projectile_id: "zh2".into(),
        sprite_id: 10,
        facing_right: true,
        x_fp: 0,
        y_fp: 0,
        vx_fp: 0,
        vy_fp: 0,
        ax_fp: 0,
        ay_fp: 0,
        max_vx_fp: i32::MAX,
        min_vx_fp: i32::MIN,
        max_vy_fp: i32::MAX,
        min_vy_fp: i32::MIN,
        damping_x_fp: 0,
        damping_y_fp: 0,
        g_fp: 0,
        is_apply_g: false,
        is_in_air: false,
        scale_x_fp: FP_SCALE,
        scale_y_fp: FP_SCALE,
        hold_ticks_left: 0,
        hits_left: 1,
        hp: 100,
        hp_max: 100,
        hit_able: true,
        is_hit: false,
        timed_out: false,
        anim_frame: 1,
        anim_tick: 0,
        total_frames: 10,
        loop_start_frame: 1,
        loop_trigger_frame: None,
        timeout_label_frame: None,
        hit_label_frame: 10,
        local_hit_area: RectI32 {
            x: 0,
            y: 0,
            w: 10,
            h: 10,
        },
        skill: bvn_native::simulation::ProjectileHitSpec::from(&bvn_native::assets::SkillDef {
            id: "zh2".into(),
            power: 50,
            hit_type: 1,
            hit_x_fp: 0,
            hit_y_fp: 0,
            hurt_time: 100,
            hurt_type: 0,
            is_break_def: false,
            slow_down_ms: 0,
        }),
        hit_cooldown: 0,
        remove_requested: false,
        follow_target_x: false,
        follow_target_y: false,
        spawn_offset_x_fp: 0,
        spawn_offset_y_fp: 0,
        hit_target_checker: None,
        hit_target_action: None,
        playing: true,
        allow_cross_x: false,
        allow_cross_bottom: false,
        owner_stance_frame: 0,
        is_touch_floor: false,
        touch_floor_action: None,
        owner_assist_index: None,
    });
    let mut sim_b = sim_a.clone();
    sim_b.projectiles[0].hit_target_checker = Some("zh20atm".into());
    sim_b.projectiles[0].hit_target_action = Some("hit".into());
    assert_ne!(
        sim_a.state_hash(),
        sim_b.state_hash(),
        "SkillEntityState hit_target_checker/action must affect state_hash"
    );

    // Condition AST verification: TargetStateCmp (`getTargetSP().actionState == 21` -> Hurt = 21)
    let mut sim_c = MatchSimState::new_match(0, 1);
    sim_c.fighters[1].state = CharacterMoveState::Hurt;
    let cond = ConditionExpr::TargetStateCmp {
        op: CmpOp::Eq,
        value: 21,
    };
    assert!(eval_fighter_condition(&sim_c.fighters, 0, &cond, 0));
}
