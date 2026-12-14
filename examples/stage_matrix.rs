//! Full 65x19 playable fighter x stage ordered deterministic smoke matrix.
//! Run with: cargo run --release --example stage_matrix -- --frames 300 --jobs 4

use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::input::*;
use bvn_native::netcode::presentation::inspect_entity_reconciliation;
use bvn_native::netcode::rollback::{advance_deterministic_round_state, RollbackSnapshot};
use bvn_native::simulation::{
    stable_character_id_hash, MatchSimState, StageSimConfig, FP_SCALE, MATCH_STATE_VERSION,
};
use bvn_native::stage::StageRegistry;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{error::Error, fs, path::PathBuf, thread};

#[derive(Deserialize)]
struct Catalog {
    playable_fighters: Vec<CatalogFighter>,
}
#[derive(Deserialize)]
struct CatalogFighter {
    id: String,
}

struct World {
    chars: CharacterRegistry,
    assists: AssistRegistry,
    stages: Vec<StageSimConfig>,
}

fn script_input(t: usize, player: usize, seed: u64) -> NetInput {
    let salt = (seed.rotate_left((player * 17) as u32) % 29) as usize;
    let forward = [BTN_RIGHT, BTN_LEFT][player];
    let bits = match (t + salt + player * 9) % 120 {
        0..=15 | 55..=65 => forward,
        16 | 24 => BTN_ATTACK,
        36 => BTN_JUMP,
        46 => BTN_DOWN | BTN_JUMP,
        70 => BTN_SKILL,
        85 => BTN_DOWN | BTN_SKILL,
        98 => BTN_ASSIST,
        110 => BTN_BISHA,
        _ => 0,
    };
    NetInput::from_bits(bits)
}

fn step_snap(snap: &mut RollbackSnapshot, t: usize, seed: u64, world: &World) {
    let inputs = std::array::from_fn(|p| {
        let inp = script_input(t, p, seed);
        let prev = NetInput::from_bits(snap.prev_buttons[p]);
        snap.prev_buttons[p] = inp.buttons;
        inp.to_fighter_input(prev)
    });
    snap.sim
        .step_with_assists(inputs, &world.chars.variants, &world.assists.assists);
    advance_deterministic_round_state(snap);
}

fn run_cell(
    world: &World,
    fighter_id: &str,
    stage: &StageSimConfig,
    seed: u64,
    frames: usize,
) -> Value {
    let Some(fi) = world.chars.index_of(fighter_id) else {
        return json!({"status":"FAIL","reason":"missing character"});
    };
    let opp = (fi + 1) % world.chars.variants.len();
    let cell_seed = seed
        ^ stable_character_id_hash(fighter_id)
        ^ stable_character_id_hash(&stage.stage_id).rotate_left(13);

    let init = || {
        RollbackSnapshot::new(
            MatchSimState::new_match_configured(
                fi,
                opp,
                stage.clone(),
                Some(0),
                Some(1.min(world.assists.assists.len().saturating_sub(1))),
                &world.chars.variants,
                &world.assists.assists,
            ),
            Default::default(),
        )
    };
    let mut a = init();
    let middle = frames / 2;
    let mut saved_bytes = Vec::new();
    let mut mid_cs = 0u128;
    let mut expected_cs = Vec::with_capacity(frames);

    for t in 0..frames {
        if t == middle {
            saved_bytes = serde_json::to_vec(&a).unwrap();
            mid_cs = compute_rollback_checksum(&a);
        }
        step_snap(&mut a, t, cell_seed, world);
        if inspect_entity_reconciliation(&a.sim).duplicate_ids_found {
            return json!({"status":"FAIL","reason":"duplicate entity ID","frame":t+1});
        }
        for f in &a.sim.fighters {
            if f.x_fp < stage.left_fp - 60 * FP_SCALE
                || f.x_fp > stage.right_fp + 60 * FP_SCALE
                || f.y_fp > stage.player_bottom_fp + 120 * FP_SCALE
            {
                return json!({"status":"FAIL","reason":"fighter escaped stage bounds","frame":t+1});
            }
        }
        expected_cs.push(compute_rollback_checksum(&a));
    }

    let restored: RollbackSnapshot = serde_json::from_slice(&saved_bytes).unwrap();
    if compute_rollback_checksum(&restored) != mid_cs {
        return json!({"status":"FAIL","reason":"snapshot checksum mismatch"});
    }
    let mut b = restored;
    for (t, exp) in expected_cs.iter().enumerate().skip(middle) {
        step_snap(&mut b, t, cell_seed, world);
        if compute_rollback_checksum(&b) != *exp {
            return json!({"status":"FAIL","reason":"rollback replay divergence","frame":t+1});
        }
    }
    json!({
        "status": "PASS",
        "checksum": format!("{:032x}", expected_cs[frames - 1]),
    })
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let (mut frames, mut jobs, mut seed) = (300usize, 4usize, 0x6B10_u64);
    let mut asset_root = PathBuf::from("generated");
    let mut output = None;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--frames" => frames = args.next().ok_or("missing --frames")?.parse()?,
            "--jobs" => {
                jobs = args
                    .next()
                    .ok_or("missing --jobs")?
                    .parse::<usize>()?
                    .max(1)
            }
            "--seed" => seed = args.next().ok_or("missing --seed")?.parse()?,
            "--asset-root" => {
                asset_root = PathBuf::from(args.next().ok_or("missing --asset-root")?)
            }
            "--output" => output = Some(PathBuf::from(args.next().ok_or("missing --output")?)),
            other => return Err(format!("unknown flag {other}").into()),
        }
    }

    let cat: Catalog = serde_json::from_slice(&fs::read(
        asset_root.join("catalog/character_catalog.json"),
    )?)?;
    let chars = CharacterRegistry::load_default(&asset_root.join("characters"))?;
    let assists = AssistRegistry::load_default(&asset_root.join("assists"))?;
    let stage_reg = StageRegistry::load_default(&asset_root.join("stages"))?;
    let stages: Vec<StageSimConfig> = stage_reg
        .stages
        .iter()
        .map(|s| StageSimConfig::from_stage(&s.stage, &s.floors))
        .collect();
    let world = World {
        chars,
        assists,
        stages,
    };
    let mut cells = Vec::new();
    for f in &cat.playable_fighters {
        for (si, st) in world.stages.iter().enumerate() {
            cells.push((f.id.clone(), si, st.stage_id.clone()));
        }
    }
    let workers = jobs
        .min(thread::available_parallelism()?.get())
        .min(cells.len());
    let rows = thread::scope(|scope| {
        let mut handles = vec![];
        for chunk in cells.chunks(cells.len().div_ceil(workers)) {
            let world = &world;
            handles.push(scope.spawn(move || {
                chunk
                    .iter()
                    .map(|(fid, si, sid)| {
                        let mut r = run_cell(world, fid, &world.stages[*si], seed, frames);
                        r["fighter"] = json!(fid);
                        r["stage"] = json!(sid);
                        r
                    })
                    .collect::<Vec<_>>()
            }));
        }
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    let pass = rows.iter().filter(|r| r["status"] == "PASS").count();
    let fail = rows.iter().filter(|r| r["status"] == "FAIL").count();
    let summary = json!({"total": rows.len(), "PASS": pass, "FAIL": fail, "frames": frames, "sim_version": MATCH_STATE_VERSION});
    let out_path = output.unwrap_or_else(|| asset_root.join("reports/stage_roster_matrix.json"));
    if let Some(p) = out_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(p)?;
    }
    fs::write(
        out_path,
        serde_json::to_vec(&json!({"summary": summary, "rows": rows}))?,
    )?;
    println!("{summary}");
    if fail > 0 {
        return Err("stage_matrix recorded failures".into());
    }
    Ok(())
}
