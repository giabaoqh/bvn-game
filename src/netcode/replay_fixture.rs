//! Cross-platform deterministic replay fixture export & verification.
//!
//! Produces a self-contained JSON fixture containing `MatchConfig`, `asset_fingerprint`,
//! `MATCH_STATE_VERSION`, `INPUT_PROTOCOL_VERSION`, 3600 frames of `NetInput` bitmasks,
//! milestone checkpoints, and final simulation checksums so Linux x86_64 and Windows x86_64
//! executables can verify bit-exact deterministic convergence offline.

use crate::asset_root::AssetRoot;
use crate::assist::AssistRegistry;
use crate::character::CharacterRegistry;
use crate::config::{GameModeKind, MatchConfig, RoundRulesConfig};
use crate::netcode::checksum::compute_rollback_checksum;
use crate::netcode::handshake::{BUILD_COMPAT_ID, INPUT_PROTOCOL_VERSION};
use crate::netcode::input::{
    NetInput, BTN_ASSIST, BTN_ATTACK, BTN_BISHA, BTN_DASH, BTN_DOWN, BTN_JUMP, BTN_LEFT, BTN_RIGHT,
    BTN_SKILL, BTN_UP, BTN_WANKAI,
};
use crate::netcode::presentation::inspect_entity_reconciliation;
use crate::netcode::rollback::{
    advance_deterministic_round_state, RollbackRoundState, RollbackSnapshot,
};
use crate::simulation::{MatchSimState, StageSimConfig, MATCH_STATE_VERSION};
use crate::stage::StageRegistry;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub const REPLAY_FIXTURE_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayCheckpoint {
    pub frame: u32,
    pub sim_hash: u64,
    pub rollback_checksum_hex: String,
    pub p1_hp: i32,
    pub p2_hp: i32,
    pub round_number: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossPlatformReplayFixture {
    pub schema_version: u32,
    pub sim_version: u32,
    pub input_protocol_version: u16,
    pub build_compat: String,
    pub match_config: MatchConfig,
    pub initial_seed: u64,
    pub total_frames: u32,
    pub inputs: Vec<[u16; 2]>,
    pub checkpoints: Vec<ReplayCheckpoint>,
    pub final_sim_hash: u64,
    pub final_checksum_hex: String,
    pub observed_features: Vec<String>,
}

/// Deterministic 3600-frame Ichigo vs Naruto combat script exercising transformations,
/// projectiles, Naruto clone attackers, assists, Bisha freeze, multi-floor movement,
/// and round transitions.
pub fn build_canonical_3600f_inputs() -> Vec<[u16; 2]> {
    let mut out = Vec::with_capacity(3600);
    for t in 0..3600usize {
        let mut b1 = 0u16;
        let mut b2 = 0u16;
        match t % 200 {
            0..=18 => b1 |= BTN_RIGHT,
            19..=30 => b1 |= BTN_ATTACK,
            35..=42 => b1 |= BTN_SKILL,
            50..=56 => b1 |= BTN_UP | BTN_SKILL,
            70..=75 => b1 |= BTN_JUMP,
            85..=90 => b1 |= BTN_DOWN | BTN_JUMP, // multi-floor drop-through
            100..=106 => b1 |= BTN_ASSIST,
            120..=126 => b1 |= BTN_BISHA,
            145..=152 => b1 |= BTN_WANKAI,
            165..=170 => b1 |= BTN_DASH | BTN_RIGHT,
            _ => {}
        }
        match (t + 55) % 180 {
            0..=16 => b2 |= BTN_LEFT,
            17..=26 => b2 |= BTN_ATTACK,
            40..=46 => b2 |= BTN_SKILL,
            65..=72 => b2 |= BTN_DOWN | BTN_SKILL,
            90..=96 => b2 |= BTN_JUMP | BTN_ATTACK,
            115..=120 => b2 |= BTN_ASSIST,
            140..=146 => b2 |= BTN_BISHA,
            _ => {}
        }
        out.push([b1, b2]);
    }
    out
}

pub fn generate_canonical_fixture(
    asset_root: &AssetRoot,
) -> Result<CrossPlatformReplayFixture, String> {
    let chars = CharacterRegistry::load_default(&asset_root.generated_characters())
        .map_err(|e| format!("characters: {e}"))?;
    let assists = AssistRegistry::load_default(&asset_root.generated_assists())
        .map_err(|e| format!("assists: {e}"))?;
    let stages = StageRegistry::load_default(&asset_root.generated_stages())
        .map_err(|e| format!("stages: {e}"))?;

    let mut match_config = MatchConfig {
        schema_version: MATCH_STATE_VERSION,
        mode: GameModeKind::LocalMultiplayer,
        p1_character_id: "ichigo".to_string(),
        p2_character_id: "naruto".to_string(),
        p1_assist_id: Some("kon".to_string()),
        p2_assist_id: Some("uryuu".to_string()),
        stage_id: "shuangji".to_string(),
        round_rules: RoundRulesConfig {
            wins_to_win: 2,
            round_time_secs: 25,
            hp_scale_pct: 100,
        },
        seed: 0x4256_4E33_3500_0001,
        asset_fingerprint: 0,
    };
    let validated = match_config
        .validate_against_catalog(&chars.summaries, &stages, &assists)
        .map_err(|e| format!("MatchConfig validation: {e}"))?;
    match_config.asset_fingerprint = validated.expected_fingerprint;

    let inputs = build_canonical_3600f_inputs();
    let (checkpoints, final_sim_hash, final_checksum, observed) =
        execute_replay(&match_config, &inputs, &chars, &assists, &stages)?;

    Ok(CrossPlatformReplayFixture {
        schema_version: REPLAY_FIXTURE_VERSION,
        sim_version: MATCH_STATE_VERSION,
        input_protocol_version: INPUT_PROTOCOL_VERSION,
        build_compat: BUILD_COMPAT_ID.to_string(),
        initial_seed: match_config.seed,
        match_config,
        total_frames: inputs.len() as u32,
        inputs,
        checkpoints,
        final_sim_hash,
        final_checksum_hex: format!("{final_checksum:#034x}"),
        observed_features: observed.into_iter().collect(),
    })
}

fn execute_replay(
    cfg: &MatchConfig,
    inputs: &[[u16; 2]],
    chars: &CharacterRegistry,
    assists: &AssistRegistry,
    stages: &StageRegistry,
) -> Result<(Vec<ReplayCheckpoint>, u64, u128, BTreeSet<String>), String> {
    let (p1_i, p2_i, st_i, a1_i, a2_i) = cfg
        .validate_loaded(chars, stages, assists)
        .map_err(|e| format!("validate_loaded: {e}"))?;
    let st_asset = stages
        .get(st_i)
        .ok_or_else(|| "missing stage".to_string())?;
    let stage_cfg = StageSimConfig::from_stage(&st_asset.stage, &st_asset.floors);

    let mut sim = MatchSimState::new_match_configured(
        p1_i,
        p2_i,
        stage_cfg,
        a1_i,
        a2_i,
        &chars.variants,
        &assists.assists,
    );
    sim.round_timer_secs = cfg.round_rules.round_time_secs;
    sim.asset_fingerprint = cfg.asset_fingerprint;

    let round_state = RollbackRoundState {
        round_number: 1,
        p1_wins: 0,
        p2_wins: 0,
        wins_to_win: cfg.round_rules.wins_to_win,
        match_winner: None,
        round_recorded: false,
        round_over_hold_ticks: 0,
        round_time_secs: cfg.round_rules.round_time_secs,
        hp_scale_pct: cfg.round_rules.hp_scale_pct,
    };

    let mut snapshot = RollbackSnapshot::new(sim, round_state);
    let mut checkpoints = Vec::new();
    let mut features = BTreeSet::new();
    let mut prev_round = 1u8;

    for (idx, pair) in inputs.iter().enumerate() {
        let p0 = NetInput::from_bits(pair[0]);
        let p1 = NetInput::from_bits(pair[1]);
        let prev0 = NetInput::from_bits(snapshot.prev_buttons[0]);
        let prev1 = NetInput::from_bits(snapshot.prev_buttons[1]);
        let f_inputs = [p0.to_fighter_input(prev0), p1.to_fighter_input(prev1)];
        snapshot.prev_buttons = [p0.buttons, p1.buttons];

        let _ = snapshot
            .sim
            .step_with_assists(f_inputs, &chars.variants, &assists.assists);
        advance_deterministic_round_state(&mut snapshot);

        if snapshot.round_state.round_number != prev_round {
            prev_round = snapshot.round_state.round_number;
            features.insert(format!("round_transition_{prev_round}"));
        }
        if snapshot.sim.fighters[0].variant_index != p1_i {
            features.insert("ichigo_transformation".to_string());
        }
        if !snapshot.sim.projectiles.is_empty() {
            features.insert("projectile_active".to_string());
        }
        if !snapshot.sim.assists.is_empty() {
            features.insert("assist_summon".to_string());
        }
        if snapshot.sim.freeze_owner.is_some() {
            features.insert("bisha_freeze".to_string());
        }
        if snapshot
            .sim
            .fighters
            .iter()
            .any(|f| f.is_in_air || f.current_floor_idx.is_some())
        {
            features.insert("multi_floor_airborne".to_string());
        }

        let frame = idx as u32;
        if (frame + 1).is_multiple_of(300) || idx + 1 == inputs.len() {
            let cs = compute_rollback_checksum(&snapshot);
            checkpoints.push(ReplayCheckpoint {
                frame,
                sim_hash: snapshot.sim.state_hash(),
                rollback_checksum_hex: format!("{cs:#034x}"),
                p1_hp: snapshot.sim.fighters[0].hp,
                p2_hp: snapshot.sim.fighters[1].hp,
                round_number: snapshot.round_state.round_number,
            });
        }
    }

    if inspect_entity_reconciliation(&snapshot.sim).duplicate_ids_found {
        return Err("duplicate entity ID found in canonical replay".to_string());
    }

    let final_cs = compute_rollback_checksum(&snapshot);
    Ok((checkpoints, snapshot.sim.state_hash(), final_cs, features))
}

pub fn export_replay_fixture_to_path(
    asset_root: &AssetRoot,
    out_path: &Path,
) -> Result<CrossPlatformReplayFixture, String> {
    let fixture = generate_canonical_fixture(asset_root)?;
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
    }
    let json =
        serde_json::to_string_pretty(&fixture).map_err(|e| format!("fixture serialize: {e}"))?;
    fs::write(out_path, json).map_err(|e| format!("write {}: {e}", out_path.display()))?;
    Ok(fixture)
}

pub fn verify_replay_fixture_from_path(
    asset_root: &AssetRoot,
    path: &Path,
) -> Result<String, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let fixture: CrossPlatformReplayFixture =
        serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))?;

    if fixture.schema_version != REPLAY_FIXTURE_VERSION {
        return Err(format!(
            "fixture schema {} != local {}",
            fixture.schema_version, REPLAY_FIXTURE_VERSION
        ));
    }
    if fixture.sim_version != MATCH_STATE_VERSION {
        return Err(format!(
            "fixture sim_version {} != local {}",
            fixture.sim_version, MATCH_STATE_VERSION
        ));
    }
    if fixture.input_protocol_version != INPUT_PROTOCOL_VERSION {
        return Err(format!(
            "fixture input_protocol_version {} != local {}",
            fixture.input_protocol_version, INPUT_PROTOCOL_VERSION
        ));
    }
    if fixture.inputs.len() as u32 != fixture.total_frames {
        return Err(format!(
            "inputs len {} != total_frames {}",
            fixture.inputs.len(),
            fixture.total_frames
        ));
    }

    let chars = CharacterRegistry::load_default(&asset_root.generated_characters())
        .map_err(|e| format!("characters: {e}"))?;
    let assists = AssistRegistry::load_default(&asset_root.generated_assists())
        .map_err(|e| format!("assists: {e}"))?;
    let stages = StageRegistry::load_default(&asset_root.generated_stages())
        .map_err(|e| format!("stages: {e}"))?;

    let validated = fixture
        .match_config
        .validate_against_catalog(&chars.summaries, &stages, &assists)
        .map_err(|e| format!("MatchConfig validation: {e}"))?;
    if validated.expected_fingerprint != fixture.match_config.asset_fingerprint {
        return Err(format!(
            "asset fingerprint mismatch: local {:#018x} != fixture {:#018x}",
            validated.expected_fingerprint, fixture.match_config.asset_fingerprint
        ));
    }

    let (actual_cps, actual_hash, actual_cs, _) = execute_replay(
        &fixture.match_config,
        &fixture.inputs,
        &chars,
        &assists,
        &stages,
    )?;

    if actual_cps != fixture.checkpoints {
        for (exp, act) in fixture.checkpoints.iter().zip(actual_cps.iter()) {
            if exp != act {
                return Err(format!(
                    "checkpoint mismatch at frame {}: expected {:?}, actual {:?}",
                    exp.frame, exp, act
                ));
            }
        }
        return Err(format!(
            "checkpoint count mismatch: expected {}, actual {}",
            fixture.checkpoints.len(),
            actual_cps.len()
        ));
    }

    if actual_hash != fixture.final_sim_hash {
        return Err(format!(
            "final_sim_hash mismatch: local {actual_hash:#018x} != fixture {:#018x}",
            fixture.final_sim_hash
        ));
    }
    let actual_cs_hex = format!("{actual_cs:#034x}");
    if actual_cs_hex != fixture.final_checksum_hex {
        return Err(format!(
            "final_checksum mismatch: local {actual_cs_hex} != fixture {}",
            fixture.final_checksum_hex
        ));
    }

    Ok(format!(
        "PASS: {} frames verified ({} checkpoints), final_sim_hash={:#018x} final_checksum={} features={:?}",
        fixture.total_frames,
        fixture.checkpoints.len(),
        actual_hash,
        actual_cs_hex,
        fixture.observed_features
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_3600f_replay_fixture_exports_and_verifies_identically() {
        let root = AssetRoot::resolve(Some(Path::new("."))).expect("workspace asset root");
        let tmp =
            std::env::temp_dir().join(format!("bvn_fixture_test_{}.json", std::process::id()));
        let _ = fs::remove_file(&tmp);

        let fixture = export_replay_fixture_to_path(&root, &tmp).expect("export fixture");
        assert_eq!(fixture.total_frames, 3600);
        assert_eq!(fixture.checkpoints.len(), 12);
        assert!(fixture
            .observed_features
            .contains(&"projectile_active".to_string()));
        assert!(fixture
            .observed_features
            .contains(&"assist_summon".to_string()));

        let msg = verify_replay_fixture_from_path(&root, &tmp).expect("verify fixture");
        assert!(msg.starts_with("PASS: 3600 frames"));
        let _ = fs::remove_file(&tmp);
    }
}
