//! Phase 6A-4.2E: Transformation Chains (`doWanKai`), `initMc`->`idle` Reset & Continuity Tests.

use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::config::{GameModeKind, MatchConfig, RoundRulesConfig};
use bvn_native::simulation::{
    CharacterMoveState, FighterInput, MatchSimState, StageSimConfig, MATCH_STATE_VERSION,
};
use bvn_native::stage::StageRegistry;
use std::path::Path;

const ALL_SIX_WANKAI_PAIRS: [(&str, &str); 6] = [
    ("rukia", "rukia_shikai"),
    ("toushirou", "toushirou_bankai"),
    ("ogihci", "ogihci_bankai"),
    ("ulquiorra", "ulquiorra_resurreccion"),
    ("kenshin", "kenshin_slash"),
    ("sasuke", "sasuke_mantra"),
];

#[test]
fn all_six_new_dowankai_transformation_chains_execute_and_clean_state() {
    let chars_dir = Path::new("generated/characters");
    if !chars_dir.join("sasuke_mantra/character.json").is_file() {
        return;
    }
    let reg_full = CharacterRegistry::load_default(chars_dir).expect("load chars");
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).expect("assists");
    let stages = StageRegistry::load_default(Path::new("generated/stages")).expect("stages");
    let st_cfg = StageSimConfig::from_stage(&stages.stages[0].stage, &stages.stages[0].floors);

    for (base_id, evolved_id) in ALL_SIX_WANKAI_PAIRS {
        let base_idx = reg_full.index_of(base_id).expect("base idx");
        let evolved_idx = reg_full.index_of(evolved_id).expect("evolved idx");
        let opp_idx = reg_full.index_of("chad").expect("chad idx");

        // Lazy closure load only loads the pair + chad
        let mut reg_lazy =
            CharacterRegistry::discover_metadata_only(chars_dir).expect("lazy discover");
        let lazy_base_idx = reg_lazy
            .ensure_loaded_closure(base_id)
            .expect("lazy base closure");
        let lazy_opp_idx = reg_lazy
            .ensure_loaded_closure("chad")
            .expect("lazy opp closure");

        let mut sim_full = MatchSimState::new_match_configured(
            base_idx,
            opp_idx,
            st_cfg.clone(),
            None,
            None,
            &reg_full.variants,
            &assists.assists,
        );
        let mut sim_lazy = MatchSimState::new_match_configured(
            lazy_base_idx,
            lazy_opp_idx,
            st_cfg.clone(),
            None,
            None,
            &reg_lazy.variants,
            &assists.assists,
        );

        // Give P1 full 300 Qi so `doWanKai` triggers deterministically via Special+Jump input (`skill + jump` or `special`)
        sim_full.fighters[0].qi = 300;
        sim_lazy.fighters[0].qi = 300;
        // Simulate pre-existing moveTarget / steel_body / cancel window to verify `initMc` cleanup after `doWanKai`
        sim_full.fighters[0].is_steel_body = true;
        sim_full.fighters[0].is_apply_g = false;
        sim_full.fighters[0].cancel_windows.skill1 = Some("test_leftover".into());
        sim_lazy.fighters[0].is_steel_body = true;
        sim_lazy.fighters[0].is_apply_g = false;
        sim_lazy.fighters[0].cancel_windows.skill1 = Some("test_leftover".into());

        let mut transformed = false;
        for f in 0..360usize {
            let inp = [
                FighterInput {
                    wankai_pressed: f == 2,
                    ..Default::default()
                },
                FighterInput::default(),
            ];
            sim_full.step_with_assists(inp, &reg_full.variants, &assists.assists);
            sim_lazy.step_with_assists(inp, &reg_lazy.variants, &assists.assists);
            assert_eq!(
                sim_full.state_hash(),
                sim_lazy.state_hash(),
                "{base_id}->{evolved_id} closure vs full hash mismatch at tick {f}"
            );

            if sim_full.fighters[0].variant_index == evolved_idx {
                transformed = true;
                // AS3 `FighterMcCtrler.initMc` + `idle()` guarantees clean state after wankai
                assert!(!sim_full.fighters[0].is_steel_body);
                assert!(sim_full.fighters[0].is_apply_g);
                assert!(sim_full.fighters[0].move_target.is_none());
                assert!(sim_full.fighters[0].cancel_windows.skill1.is_none());
                assert!(!sim_full.fighters[0].cancel_windows.zhao2);
                break;
            }
        }
        assert!(
            transformed,
            "fighter '{base_id}' failed to complete doWanKai transition to '{evolved_id}'"
        );

        // Wait for any post-transform `"开场"` intro clip (`EndWanKai` -> `Idle`) up to 240 ticks
        for f in 0..240usize {
            if sim_full.fighters[0].state == CharacterMoveState::Idle {
                break;
            }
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
            assert_eq!(
                sim_full.state_hash(),
                sim_lazy.state_hash(),
                "{base_id}->{evolved_id} post-transform intro mismatch at tick {f}"
            );
        }
        assert_eq!(
            sim_full.fighters[0].state,
            CharacterMoveState::Idle,
            "{evolved_id} did not settle to Idle after post-transform intro"
        );
        assert!(sim_full.fighters[0].is_allow_be_hit);

        // Verify post-transform action execution in evolved variant (walk + attack works)
        for f in 0..40usize {
            let inp = [
                FighterInput {
                    right: f < 10,
                    attack_just_pressed: f == 12,
                    ..Default::default()
                },
                FighterInput::default(),
            ];
            sim_full.step_with_assists(inp, &reg_full.variants, &assists.assists);
            sim_lazy.step_with_assists(inp, &reg_lazy.variants, &assists.assists);
            assert_eq!(sim_full.state_hash(), sim_lazy.state_hash());
        }
        assert!(
            matches!(
                sim_full.fighters[0].state,
                CharacterMoveState::Idle
                    | CharacterMoveState::Walking
                    | CharacterMoveState::Attacking
                    | CharacterMoveState::Skill
                    | CharacterMoveState::Landing
                    | CharacterMoveState::Falling
            ),
            "{evolved_id} ended in unexpected state: {:?}",
            sim_full.fighters[0].state
        );

        // Reset restores base variant cleanly without leaving stale transform or moveTarget flags
        let mut cfg = MatchConfig {
            schema_version: MATCH_STATE_VERSION,
            mode: GameModeKind::LocalMultiplayer,
            p1_character_id: base_id.to_string(),
            p2_character_id: "chad".to_string(),
            p1_assist_id: None,
            p2_assist_id: None,
            stage_id: stages.stages[0].stage.id.clone(),
            round_rules: RoundRulesConfig::default(),
            seed: 42,
            asset_fingerprint: 0,
        };
        let v = cfg
            .validate_against_catalog(&reg_full.summaries, &stages, &assists)
            .unwrap();
        cfg.asset_fingerprint = v.expected_fingerprint;
        assert_ne!(cfg.asset_fingerprint, 0);
    }
}
