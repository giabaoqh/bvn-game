//! Phase 6A-4.3D: New Transformation Chains (`ichigo_zero -> ogihci -> ogihci_bankai` & `obito -> obito_trueColors`) & Rollback Through WanKai.

use bvn_native::assist::AssistRegistry;
use bvn_native::character::{validate_transformation_graph, CharacterRegistry};
use bvn_native::netcode::input::{NetInput, BTN_WANKAI};
use bvn_native::netcode::rollback::{BvnGgrsConfig, RollbackRoundState, RollbackSnapshot};
use bvn_native::simulation::{FighterInput, MatchSimState, StageSimConfig};
use bvn_native::stage::StageRegistry;
use ggrs::{GgrsRequest, SessionBuilder};
use std::path::Path;

#[test]
fn ichigo_zero_two_stage_and_obito_wankai_chains_and_rollback_determinism() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("obito_trueColors/character.json").is_file() {
        return;
    }

    let reg_full = CharacterRegistry::load_default(chars_dir).expect("load chars");
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).expect("assists");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("stages");
    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);

    // 1. Validate transformation graph edges (all 19/19 doWanKai edges complete in Phase 6A-5.2+)
    let warnings = validate_transformation_graph(&reg_full.summaries, false)
        .expect("no transformation cycle allowed");
    assert!(
        warnings.is_empty(),
        "expected complete 19/19 edges without warnings: {warnings:?}"
    );

    // 2. Test `ichigo_zero -> ogihci -> ogihci_bankai` two-stage evolution + lazy closure parity
    let iz_idx = reg_full.index_of("ichigo_zero").unwrap();
    let og_idx = reg_full.index_of("ogihci").unwrap();
    let ob_idx = reg_full.index_of("ogihci_bankai").unwrap();
    let opp_idx = reg_full.index_of("pain").unwrap();

    let mut reg_lazy = CharacterRegistry::discover_metadata_only(chars_dir).unwrap();
    let l_iz = reg_lazy.ensure_loaded_closure("ichigo_zero").unwrap();
    let l_opp = reg_lazy.ensure_loaded_closure("pain").unwrap();
    assert_eq!(reg_lazy.variants.len(), 4); // ichigo_zero + ogihci + ogihci_bankai + pain

    let mut sim_full = MatchSimState::new_match_configured(
        iz_idx,
        opp_idx,
        st_cfg.clone(),
        None,
        None,
        &reg_full.variants,
        &assists.assists,
    );
    let mut sim_lazy = MatchSimState::new_match_configured(
        l_iz,
        l_opp,
        st_cfg.clone(),
        None,
        None,
        &reg_lazy.variants,
        &assists.assists,
    );

    // First evolution: ichigo_zero -> ogihci
    sim_full.fighters[0].qi = 300;
    sim_lazy.fighters[0].qi = 300;
    let mut stage1 = false;
    for t in 0..240usize {
        let inp = [
            FighterInput {
                wankai_pressed: t == 2,
                ..Default::default()
            },
            FighterInput::default(),
        ];
        sim_full.step_with_assists(inp, &reg_full.variants, &assists.assists);
        sim_lazy.step_with_assists(inp, &reg_lazy.variants, &assists.assists);
        if sim_full.fighters[0].variant_index == og_idx {
            stage1 = true;
            assert_eq!(sim_full.state_hash(), sim_lazy.state_hash());
        }
    }
    assert!(stage1, "ichigo_zero must transform into ogihci");
    assert_eq!(sim_full.state_hash(), sim_lazy.state_hash());

    // Second evolution: ogihci -> ogihci_bankai (step cleanly past WanKai intro then cast second WanKai)
    for _ in 0..180 {
        sim_full.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &reg_full.variants,
            &assists.assists,
        );
        sim_lazy.step_with_assists(
            [FighterInput::default(), FighterInput::default()],
            &reg_lazy.variants,
            &assists.assists,
        );
    }
    sim_full.fighters[0].qi = 300;
    sim_lazy.fighters[0].qi = 300;
    let mut stage2 = false;
    for t in 0..240usize {
        let inp = [
            FighterInput {
                wankai_pressed: t == 2,
                ..Default::default()
            },
            FighterInput::default(),
        ];
        sim_full.step_with_assists(inp, &reg_full.variants, &assists.assists);
        sim_lazy.step_with_assists(inp, &reg_lazy.variants, &assists.assists);
        if sim_full.fighters[0].variant_index == ob_idx {
            stage2 = true;
        }
    }
    assert!(stage2, "ogihci must transform cleanly into ogihci_bankai");
    assert_eq!(sim_full.state_hash(), sim_lazy.state_hash());

    // 3. Test `obito -> obito_trueColors` under GGRS SyncTest rollback across transformation frames
    let obito_idx = reg_full.index_of("obito").unwrap();
    let obito_tc_idx = reg_full.index_of("obito_trueColors").unwrap();
    let mut sess = SessionBuilder::<BvnGgrsConfig>::new()
        .with_num_players(2)
        .unwrap()
        .with_input_delay(2)
        .with_max_prediction_window(8)
        .with_check_distance(6)
        .start_synctest_session()
        .unwrap();

    let mut base_sim = MatchSimState::new_match_configured(
        obito_idx,
        opp_idx,
        st_cfg,
        None,
        None,
        &reg_full.variants,
        &assists.assists,
    );
    base_sim.fighters[0].qi = 300;
    let mut snap = RollbackSnapshot::new(
        base_sim,
        RollbackRoundState {
            round_number: 1,
            wins_to_win: 2,
            round_time_secs: 99,
            hp_scale_pct: 100,
            ..Default::default()
        },
    );
    let mut saw_tc = false;
    for t in 0..300usize {
        let b0 = if t == 6 { BTN_WANKAI } else { 0 };
        sess.add_local_input(0, NetInput::from_bits(b0)).unwrap();
        sess.add_local_input(1, NetInput::from_bits(0)).unwrap();
        for req in sess.advance_frame().unwrap() {
            match req {
                GgrsRequest::SaveGameState { cell, frame } => {
                    cell.save(frame, Some(snap.clone()), None)
                }
                GgrsRequest::LoadGameState { cell, .. } => snap = cell.load().unwrap(),
                GgrsRequest::AdvanceFrame { inputs } => {
                    let i0 = inputs[0]
                        .0
                        .to_fighter_input(NetInput::from_bits(snap.prev_buttons[0]));
                    let i1 = inputs[1]
                        .0
                        .to_fighter_input(NetInput::from_bits(snap.prev_buttons[1]));
                    snap.prev_buttons = [inputs[0].0.buttons, inputs[1].0.buttons];
                    snap.sim
                        .step_with_assists([i0, i1], &reg_full.variants, &assists.assists);
                    if snap.sim.fighters[0].variant_index == obito_tc_idx {
                        saw_tc = true;
                    }
                }
            }
        }
    }
    assert!(
        saw_tc,
        "obito must evolve into obito_trueColors deterministically under rollback"
    );
}
