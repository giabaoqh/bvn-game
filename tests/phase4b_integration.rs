//! Integration tests for Phase 4B two-fighter combat, collision, guard, Bankai transformation,
//! versioned snapshot/restore, and deterministic replay.

use bvn_native::character::CharacterRegistry;
use bvn_native::combat::{classify_skill_support, SkillSupportStatus};
use bvn_native::simulation::{
    CharacterMoveState, FighterInput, MatchPhase, MatchSimState, FP_SCALE, MATCH_STATE_VERSION,
};
use std::path::Path;

fn load_reg() -> Option<CharacterRegistry> {
    let gen_root = Path::new("generated/characters");
    if !gen_root.join("ichigo").is_dir() || !gen_root.join("ichigo_bankai").is_dir() {
        return None;
    }
    Some(CharacterRegistry::load_default(gen_root).expect("load character bundles"))
}

fn ichigo_pair(reg: &CharacterRegistry) -> (usize, usize) {
    (
        reg.index_of("ichigo").expect("ichigo index"),
        reg.index_of("ichigo_bankai").expect("ichigo_bankai index"),
    )
}

#[test]
fn melee_combo_hits_damage_guard_and_qi_gain() {
    let Some(reg) = load_reg() else { return };
    let (ichigo, bankai) = ichigo_pair(&reg);

    // Place P1 and P2 in melee range (`x = -12` and `x = +12`)
    let mut m = MatchSimState::new_match(ichigo, bankai);
    m.fighters[0].x_fp = -12 * FP_SCALE;
    m.fighters[1].x_fp = 12 * FP_SCALE;

    // P1 performs 3-hit combo (`砍1` -> `砍2` -> `砍3`)
    let mut saw_k2 = false;
    let mut saw_k3 = false;
    for t in 0..80 {
        let atk = t == 0 || t == 16 || t == 32;
        m.step(
            [
                FighterInput {
                    attack_just_pressed: atk,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &reg.variants,
        );
        if let Some(id) = m.fighters[0].active_skill_id.as_deref() {
            if id == "砍2" {
                saw_k2 = true;
            }
            if id == "砍3" {
                saw_k3 = true;
            }
        }
    }
    assert!(saw_k2 && saw_k3, "P1 should chain 砍1 -> 砍2 -> 砍3");
    assert!(m.fighters[1].hp < 1000, "P2 should take damage from combo");
    assert!(m.fighters[0].qi > 0, "P1 should gain Qi on hit");
    assert!(m.fighters[1].qi > 0, "P2 should gain Qi on hurt");

    // Guard test: P2 holding down blocks frontal hit with chip damage and energy drain
    let mut gm = MatchSimState::new_match(ichigo, bankai);
    gm.fighters[0].x_fp = -12 * FP_SCALE;
    gm.fighters[1].x_fp = 12 * FP_SCALE;
    for t in 0..25 {
        gm.step(
            [
                FighterInput {
                    attack_just_pressed: t == 2,
                    ..Default::default()
                },
                FighterInput {
                    down: true,
                    ..Default::default()
                },
            ],
            &reg.variants,
        );
    }
    // `k1` power=40 -> chip damage = 2 (hp = 998), energy drained by 40/5 = 8
    assert_eq!(gm.fighters[1].hp, 998);
    assert!(gm.fighters[1].energy_fp < 100 * FP_SCALE);
}

#[test]
fn skill_activation_zhao1_and_zhao3_add_qi_and_hit() {
    let Some(reg) = load_reg() else { return };
    let (ichigo, bankai) = ichigo_pair(&reg);
    let mut m = MatchSimState::new_match(ichigo, bankai);
    m.fighters[0].x_fp = -25 * FP_SCALE;
    m.fighters[1].x_fp = 25 * FP_SCALE;

    for t in 0..50 {
        m.step(
            [
                FighterInput {
                    skill_just_pressed: t == 0,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &reg.variants,
        );
    }
    assert!(m.fighters[0].qi >= 5, "招1 calls addQi(5)");
    assert!(m.fighters[1].hp < 1000, "招1 zh1atm hitbox should hit P2");
}

#[test]
fn bankai_transformation_preserves_continuity_and_upgrades_variant() {
    let Some(reg) = load_reg() else { return };
    let (ichigo, bankai) = ichigo_pair(&reg);
    let mut m = MatchSimState::new_match(ichigo, bankai);
    m.fighters[0].hp = 777;
    m.fighters[0].energy_fp = 65 * FP_SCALE;
    m.fighters[0].qi = 300;
    m.fighters[0].x_fp = -40 * FP_SCALE;

    m.step(
        [
            FighterInput {
                wankai_pressed: true,
                ..Default::default()
            },
            FighterInput::default(),
        ],
        &reg.variants,
    );
    assert_eq!(m.fighters[0].state, CharacterMoveState::WanKai);
    assert_eq!(m.fighters[0].qi, 0);

    // Run ~180 animation frames (~360 ticks) for 万解 (1000..1090) -> Bankai 开场 (902..960) -> Idle
    for _ in 0..380 {
        m.step(
            [FighterInput::default(), FighterInput::default()],
            &reg.variants,
        );
        if m.fighters[0].variant_index == bankai && m.fighters[0].state == CharacterMoveState::Idle
        {
            break;
        }
    }
    assert_eq!(m.fighters[0].variant_index, bankai);
    assert_eq!(m.fighters[0].state, CharacterMoveState::Idle);
    assert_eq!(m.fighters[0].hp, 777);
    assert_eq!(m.fighters[0].x_fp, -40 * FP_SCALE);
    assert!(m.fighters[0].is_allow_be_hit);
}

#[test]
fn ko_ends_round_and_reset_restores_initial_state() {
    let Some(reg) = load_reg() else { return };
    let (ichigo, bankai) = ichigo_pair(&reg);
    let mut m = MatchSimState::new_match(ichigo, bankai);
    m.fighters[0].x_fp = -12 * FP_SCALE;
    m.fighters[1].x_fp = 12 * FP_SCALE;
    m.fighters[1].hp = 20;

    for t in 0..30 {
        m.step(
            [
                FighterInput {
                    attack_just_pressed: t == 0,
                    ..Default::default()
                },
                FighterInput::default(),
            ],
            &reg.variants,
        );
    }
    assert_eq!(m.phase, MatchPhase::RoundOver { winner: Some(0) });
    assert_eq!(m.fighters[1].state, CharacterMoveState::Dead);

    let reset = MatchSimState::new_match(ichigo, bankai);
    assert_eq!(reset.phase, MatchPhase::Fighting);
    assert_eq!(reset.fighters[1].hp, 1000);
}

#[test]
fn two_fighter_replay_and_serde_snapshot_are_deterministic() {
    let Some(reg) = load_reg() else { return };
    let (ichigo, bankai) = ichigo_pair(&reg);
    let mut a = MatchSimState::new_match(ichigo, bankai);
    assert_eq!(a.version, MATCH_STATE_VERSION);

    let mut snap_json = String::new();
    for t in 0..120 {
        let inp = [
            FighterInput {
                right: t < 30,
                attack_just_pressed: t == 32 || t == 48,
                jump_just_pressed: t == 60,
                ..Default::default()
            },
            FighterInput {
                left: t < 30,
                down: (30..50).contains(&t),
                dash_just_pressed: t == 65,
                ..Default::default()
            },
        ];
        a.step(inp, &reg.variants);
        if t == 40 {
            snap_json = serde_json::to_string(&a.snapshot()).expect("serialize MatchSimState");
        }
    }

    let restored: MatchSimState =
        serde_json::from_str(&snap_json).expect("deserialize MatchSimState");
    let mut b = MatchSimState::default();
    b.restore(restored).expect("restore snapshot");
    for t in 41..120 {
        let inp = [
            FighterInput {
                right: t < 30,
                attack_just_pressed: t == 32 || t == 48,
                jump_just_pressed: t == 60,
                ..Default::default()
            },
            FighterInput {
                left: t < 30,
                down: (30..50).contains(&t),
                dash_just_pressed: t == 65,
                ..Default::default()
            },
        ];
        b.step(inp, &reg.variants);
    }
    assert_eq!(a, b);
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn skill_support_classification_marks_unsupported_skills() {
    assert_eq!(
        classify_skill_support("ichigo", "砍1"),
        SkillSupportStatus::Supported
    );
    assert_eq!(
        classify_skill_support("ichigo", "万解"),
        SkillSupportStatus::Supported
    );
    assert_eq!(
        classify_skill_support("ichigo", "必杀"),
        SkillSupportStatus::Supported
    );
    assert_eq!(
        classify_skill_support("ichigo_bankai", "万解"),
        SkillSupportStatus::Supported
    );
    assert_eq!(
        classify_skill_support("naruto_oneTail", "万解"),
        SkillSupportStatus::Supported
    );
    assert!(matches!(
        classify_skill_support("ichigo", "万解S"),
        SkillSupportStatus::MissingAssets(_)
    ));
}
