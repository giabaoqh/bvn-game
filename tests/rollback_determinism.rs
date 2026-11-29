//! Multi-thousand-frame determinism and rollback edge-case verification.

use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::config::RollbackTuningConfig;
use bvn_native::netcode::input::{
    NetInput, BTN_ASSIST, BTN_ATTACK, BTN_BISHA, BTN_DASH, BTN_DOWN, BTN_JUMP, BTN_LEFT, BTN_RIGHT,
    BTN_SKILL, BTN_WANKAI,
};
use bvn_native::netcode::rollback::RollbackRoundState;
use bvn_native::netcode::session::run_synctest_scenario;
use bvn_native::simulation::{MatchSimState, StageSimConfig};
use bvn_native::stage::StageRegistry;
use std::path::Path;

#[test]
fn multi_thousand_frame_synctest_across_characters_and_stages() {
    let chars = CharacterRegistry::load_default(Path::new("generated/characters"))
        .expect("load characters");
    let assists =
        AssistRegistry::load_default(Path::new("generated/assists")).expect("load assists");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("load stages");

    let p1 = chars
        .variants
        .iter()
        .position(|v| v.character.id == "ichigo")
        .expect("ichigo");
    let p2 = chars
        .variants
        .iter()
        .position(|v| v.character.id == "naruto")
        .expect("naruto");
    let p1_a = assists.assists.iter().position(|a| a.assist.id == "kon");
    let p2_a = assists.assists.iter().position(|a| a.assist.id == "uryuu");
    let last_stage = stages.stages.last().expect("stage");
    let stage = StageSimConfig::from_stage(&last_stage.stage, &last_stage.floors);

    // 2400 frames = 40 seconds of deterministic fighting + transformations + round transitions
    let mut inputs = Vec::with_capacity(2400);
    for t in 0..2400usize {
        let mut b1 = 0u16;
        let mut b2 = 0u16;
        match t % 120 {
            0..=15 => b1 |= BTN_RIGHT,
            16..=22 => b1 |= BTN_ATTACK,
            30..=34 => b1 |= BTN_SKILL,
            45..=50 => b1 |= BTN_JUMP | BTN_DOWN,
            60..=64 => b1 |= BTN_DASH | BTN_RIGHT,
            75..=78 => b1 |= BTN_ASSIST,
            90..=94 => b1 |= BTN_BISHA,
            105..=108 => b1 |= BTN_WANKAI,
            _ => {}
        }
        match (t + 30) % 130 {
            0..=15 => b2 |= BTN_LEFT,
            16..=22 => b2 |= BTN_ATTACK,
            35..=40 => b2 |= BTN_SKILL,
            55..=60 => b2 |= BTN_ASSIST,
            80..=85 => b2 |= BTN_BISHA,
            _ => {}
        }
        inputs.push([NetInput::from_bits(b1), NetInput::from_bits(b2)]);
    }

    let sim_a = MatchSimState::new_match_configured(
        p1,
        p2,
        stage.clone(),
        p1_a,
        p2_a,
        &chars.variants,
        &assists.assists,
    );
    let sim_b = sim_a.clone();

    let rep_d2 = run_synctest_scenario(
        sim_a,
        RollbackRoundState::default(),
        &RollbackTuningConfig::synctest(2),
        &inputs,
        &chars.variants,
        &assists.assists,
    )
    .expect("2400-frame synctest d=2");

    let rep_d6 = run_synctest_scenario(
        sim_b,
        RollbackRoundState::default(),
        &RollbackTuningConfig::synctest(6),
        &inputs,
        &chars.variants,
        &assists.assists,
    )
    .expect("2400-frame synctest d=6");

    assert_eq!(rep_d2.frames_run, 2400);
    assert_eq!(rep_d2.final_sim_hash, rep_d6.final_sim_hash);
    assert_eq!(rep_d2.final_checksum, rep_d6.final_checksum);
    assert!(!rep_d2.entity_report.duplicate_ids_found);
    assert!(!rep_d6.entity_report.duplicate_ids_found);
}
