//! Phase 6B-2.1 audit: locate the first frame where the v13 assist semantics diverge from v12
//! on the canonical replay inputs. `state_hash` mixes `MATCH_STATE_VERSION`, so raw hashes differ
//! from frame 0; this tool compares semantic events instead.
//!
//! Run A: v13 (level-triggered `special`, DEFENCE_ING allowed, finish at totalFrames-1).
//! Run B: same build but assist input forced to rising-edge only (`assist_held = false`), which
//! isolates the activation-trigger change. Assist lifetimes in A are compared against the v12
//! rule (removal after frame `totalFrames`, i.e. 2 animate ticks later at 60 Hz).
//!
//! Run with: cargo run --example assist_v13_divergence -- tests/fixtures/bvn_3600f_replay_fixture_v13.json

use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::input::NetInput;
use bvn_native::netcode::rollback::{
    advance_deterministic_round_state, RollbackRoundState, RollbackSnapshot,
};
use bvn_native::simulation::{CharacterMoveState, MatchSimState, StageSimConfig};
use bvn_native::stage::StageRegistry;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
struct Ev {
    frame: usize,
    owner: u8,
    kind: &'static str,
    detail: String,
}

fn run(
    inputs: &[[u16; 2]],
    level: bool,
    chars: &CharacterRegistry,
    assists: &AssistRegistry,
    stage: &StageSimConfig,
    ids: (usize, usize, usize, usize),
    rules: (i32, u8),
) -> Vec<Ev> {
    let mut sim = MatchSimState::new_match_configured(
        ids.0,
        ids.1,
        stage.clone(),
        Some(ids.2),
        Some(ids.3),
        &chars.variants,
        &assists.assists,
    );
    sim.round_timer_secs = rules.0;
    let rs = RollbackRoundState {
        wins_to_win: rules.1,
        round_time_secs: rules.0,
        ..RollbackRoundState::default()
    };
    let mut snap = RollbackSnapshot::new(sim, rs);
    let mut evs = Vec::new();
    for (f, pair) in inputs.iter().enumerate() {
        let p = [NetInput::from_bits(pair[0]), NetInput::from_bits(pair[1])];
        let prev = [
            NetInput::from_bits(snap.prev_buttons[0]),
            NetInput::from_bits(snap.prev_buttons[1]),
        ];
        let mut fi = [
            p[0].to_fighter_input(prev[0]),
            p[1].to_fighter_input(prev[1]),
        ];
        if !level {
            fi[0].assist_held = false;
            fi[1].assist_held = false;
        }
        snap.prev_buttons = [p[0].buttons, p[1].buttons];
        let before: Vec<(u32, u8, u32)> = snap
            .sim
            .assists
            .iter()
            .map(|a| (a.entity_id, a.owner_fighter_id, a.anim_frame))
            .collect();
        let states = [snap.sim.fighters[0].state, snap.sim.fighters[1].state];
        snap.sim
            .step_with_assists(fi, &chars.variants, &assists.assists);
        for a in &snap.sim.assists {
            if !before.iter().any(|b| b.0 == a.entity_id) {
                let st = states[a.owner_fighter_id as usize];
                let edge = fi[a.owner_fighter_id as usize].assist_just_pressed;
                evs.push(Ev {
                    frame: f,
                    owner: a.owner_fighter_id,
                    kind: "spawn",
                    detail: format!(
                        "owner_state={st:?} rising_edge={edge} defending={}",
                        st == CharacterMoveState::Defending
                    ),
                });
            }
        }
        for b in &before {
            if !snap.sim.assists.iter().any(|a| a.entity_id == b.0) {
                evs.push(Ev {
                    frame: f,
                    owner: b.1,
                    kind: "remove",
                    detail: format!("last_anim_frame={}", b.2),
                });
            }
        }
        advance_deterministic_round_state(&mut snap);
    }
    evs
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "tests/fixtures/bvn_3600f_replay_fixture_v13.json".into());
    let fx: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let inputs: Vec<[u16; 2]> = serde_json::from_value(fx["inputs"].clone()).unwrap();
    let cfg = &fx["match_config"];
    let chars = CharacterRegistry::load_default(Path::new("generated/characters")).unwrap();
    let assists = AssistRegistry::load_default(Path::new("generated/assists")).unwrap();
    let stages = StageRegistry::load_default(Path::new("generated/stages")).unwrap();
    let (_, st) = stages.get_by_id(cfg["stage_id"].as_str().unwrap()).unwrap();
    let stage = StageSimConfig::from_stage(&st.stage, &st.floors);
    let ids = (
        chars
            .index_of(cfg["p1_character_id"].as_str().unwrap())
            .unwrap(),
        chars
            .index_of(cfg["p2_character_id"].as_str().unwrap())
            .unwrap(),
        assists
            .index_of(cfg["p1_assist_id"].as_str().unwrap())
            .unwrap(),
        assists
            .index_of(cfg["p2_assist_id"].as_str().unwrap())
            .unwrap(),
    );
    let rules = (
        cfg["round_rules"]["round_time_secs"].as_i64().unwrap() as i32,
        cfg["round_rules"]["wins_to_win"].as_u64().unwrap() as u8,
    );
    let a = run(&inputs, true, &chars, &assists, &stage, ids, rules);
    let b = run(&inputs, false, &chars, &assists, &stage, ids, rules);
    let first_trigger_div = a.iter().zip(b.iter()).position(|(x, y)| x != y);
    let first_removal = a.iter().find(|e| e.kind == "remove");
    let report = serde_json::json!({
        "fixture": path,
        "level_triggered_events": a.iter().map(|e| format!("f{} p{} {} {}", e.frame, e.owner + 1, e.kind, e.detail)).collect::<Vec<_>>(),
        "edge_only_events": b.iter().map(|e| format!("f{} p{} {} {}", e.frame, e.owner + 1, e.kind, e.detail)).collect::<Vec<_>>(),
        "first_trigger_divergence_index": first_trigger_div,
        "first_trigger_divergence": first_trigger_div.map(|i| (format!("{:?}", a.get(i)), format!("{:?}", b.get(i)))),
        "first_assist_removal_v13": first_removal.map(|e| format!("f{} {}", e.frame, e.detail)),
        "v12_rule_note": "v12 removed after processing frame totalFrames (2 animate ticks later at 60 Hz)",
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
