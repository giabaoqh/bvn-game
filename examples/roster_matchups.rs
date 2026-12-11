//! Ordered headless smoke matrix. Run with --frames, --seed, --jobs, --p1,
//! --p2, --asset-root or --output. Missing catalog entries stay visible in the report.
use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::input::*;
use bvn_native::netcode::presentation::inspect_entity_reconciliation;
use bvn_native::netcode::rollback::{advance_deterministic_round_state, RollbackSnapshot};
use bvn_native::simulation::{
    stable_character_id_hash, MatchSimState, StageSimConfig, MATCH_STATE_VERSION,
};
use bvn_native::stage::StageRegistry;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeSet, error::Error, fs, path::PathBuf, thread};

#[derive(Deserialize)]
struct Catalog {
    playable_fighters: Vec<Fighter>,
}
#[derive(Deserialize)]
struct Fighter {
    id: String,
}

struct World {
    chars: CharacterRegistry,
    assists: AssistRegistry,
    stages: Vec<StageSimConfig>,
}

fn buttons(t: usize, player: usize, seed: u64) -> NetInput {
    let salt = (seed.rotate_left((player * 19) as u32) % 31) as usize;
    let forward = [BTN_RIGHT, BTN_LEFT][player];
    let bits = match (t + salt + player * 12) % 160 {
        0..=19 | 66..=75 => forward,
        20 | 30 | 40 => BTN_ATTACK,
        51 => BTN_DOWN | BTN_SKILL,
        76 => BTN_JUMP,
        89 => BTN_SKILL,
        101 => BTN_ASSIST,
        112 => BTN_DASH,
        126 => BTN_UP | BTN_ATTACK,
        139 => BTN_BISHA,
        _ => 0,
    };
    NetInput::from_bits(bits)
}

fn step(snap: &mut RollbackSnapshot, t: usize, seed: u64, world: &World) {
    let inputs = std::array::from_fn(|p| {
        let input = buttons(t, p, seed);
        let previous = NetInput::from_bits(snap.prev_buttons[p]);
        snap.prev_buttons[p] = input.buttons;
        input.to_fighter_input(previous)
    });
    snap.sim
        .step_with_assists(inputs, &world.chars.variants, &world.assists.assists);
    advance_deterministic_round_state(snap);
}

fn run(world: &World, p1: &str, p2: &str, seed: u64, frames: usize) -> Value {
    let (Some(i), Some(j)) = (world.chars.index_of(p1), world.chars.index_of(p2)) else {
        return json!({"status":"SKIPPED","reason":"native bundle unavailable"});
    };
    let pair_seed =
        seed ^ stable_character_id_hash(p1).rotate_left(17) ^ stable_character_id_hash(p2);
    let stage = &world.stages[(pair_seed % world.stages.len() as u64) as usize];
    let assist_count = world.assists.assists.len() as u64;
    let assist_indices = std::array::from_fn::<_, 2, _>(|p| {
        (pair_seed.rotate_left(13).wrapping_add(p as u64) % assist_count) as usize
    });
    let init = || {
        RollbackSnapshot::new(
            MatchSimState::new_match_configured(
                i,
                j,
                stage.clone(),
                Some(assist_indices[0]),
                Some(assist_indices[1]),
                &world.chars.variants,
                &world.assists.assists,
            ),
            Default::default(),
        )
    };
    let mut a = init();
    let mut checksums = Vec::with_capacity(frames);
    let mut saved = Vec::new();
    let mut saved_checksum = 0;
    let middle = frames / 2;
    let mut clips: [BTreeSet<String>; 2] = Default::default();
    let mut entities = BTreeSet::new();
    for t in 0..frames {
        if t == middle {
            saved = match serde_json::to_vec(&a) {
                Ok(saved) => saved,
                Err(err) => {
                    return json!({"status":"FAIL","reason":err.to_string(),"snapshot_at":middle})
                }
            };
            saved_checksum = compute_rollback_checksum(&a);
        }
        step(&mut a, t, pair_seed, world);
        if inspect_entity_reconciliation(&a.sim).duplicate_ids_found {
            return json!({"status":"FAIL","reason":"duplicate entity","frame":t+1});
        }
        checksums.push(compute_rollback_checksum(&a));
        for (p, f) in a.sim.fighters.iter().enumerate() {
            let asset = &world.chars.variants[f.variant_index];
            if let Some(clip) = asset
                .active_clips(f.active_stance_frame)
                .get(f.anim.clip_index)
            {
                clips[p].insert(clip.label.clone());
            }
        }
        for entity in &a.sim.projectiles {
            entities.insert((entity.owner_fighter_id, entity.projectile_id.clone()));
        }
    }
    let checkpoint: RollbackSnapshot = match serde_json::from_slice(&saved) {
        Ok(checkpoint) => checkpoint,
        Err(err) => return json!({"status":"FAIL","reason":err.to_string(),"snapshot_at":middle}),
    };
    if compute_rollback_checksum(&checkpoint) != saved_checksum {
        return json!({"status":"FAIL","reason":"snapshot checksum mismatch","frame":middle});
    }
    for (start, mut second) in [(0, init()), (middle, checkpoint)] {
        for (t, expected) in checksums.iter().enumerate().skip(start) {
            step(&mut second, t, pair_seed, world);
            let observed = compute_rollback_checksum(&second);
            if observed != *expected {
                return json!({"status":"FAIL","reason":"replay divergence","frame":t+1,"replay_start":start,
                              "expected":format!("{expected:032x}"), "observed":format!("{observed:032x}")});
            }
        }
    }
    json!({"status":"PASS","checksum":format!("{:032x}",checksums[frames-1]),
           "stage":stage.stage_id, "p1_assist":world.assists.assists[assist_indices[0]].assist.id,
           "p2_assist":world.assists.assists[assist_indices[1]].assist.id,"clips_observed":clips,"entities_observed":entities,
           "rounds_completed":a.round_state.p1_wins+a.round_state.p2_wins,
           "snapshot_at":middle})
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let (mut frames, mut jobs, mut seed) = (300usize, 2usize, 0x6a54_u64);
    let (mut p1, mut p2) = (None, None);
    let mut asset_root = PathBuf::from("generated");
    let mut output = None;
    while let Some(flag) = args.next() {
        if flag == "--help" {
            println!("roster_matchups [--asset-root generated] [--frames 300] [--jobs 2] [--seed N] [--p1 ID] [--p2 ID] [--output PATH]");
            return Ok(());
        }
        let val = args
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--frames" => frames = val.parse()?,
            "--jobs" => jobs = val.parse()?,
            "--seed" => seed = val.parse()?,
            "--p1" => p1 = Some(val),
            "--p2" => p2 = Some(val),
            "--asset-root" => asset_root = PathBuf::from(val),
            "--output" => output = Some(PathBuf::from(val)),
            _ => return Err(format!("unknown option {flag}").into()),
        }
    }
    if frames == 0 || jobs == 0 {
        return Err("frames and jobs must be positive".into());
    }
    let catalog: Catalog = serde_json::from_slice(&fs::read(
        asset_root.join("catalog/character_catalog.json"),
    )?)?;
    let catalog_count = catalog.playable_fighters.len();
    let ids: BTreeSet<_> = catalog
        .playable_fighters
        .into_iter()
        .map(|f| f.id)
        .collect();
    if ids.is_empty() || ids.len() != catalog_count || ids.contains("") {
        return Err("catalog must contain unique nonempty fighter IDs".into());
    }
    for id in [&p1, &p2].into_iter().flatten() {
        if !ids.contains(id) {
            return Err(format!("unknown fighter {id}").into());
        }
    }
    let chars = CharacterRegistry::load_default(&asset_root.join("characters"))?;
    let mut assists = AssistRegistry::load_default(&asset_root.join("assists"))?;
    assists
        .assists
        .sort_by(|a, b| a.assist.id.cmp(&b.assist.id));
    let mut stages: Vec<_> = StageRegistry::load_default(&asset_root.join("stages"))?
        .stages
        .iter()
        .map(|s| StageSimConfig::from_stage(&s.stage, &s.floors))
        .collect();
    stages.sort_by(|a, b| a.stage_id.cmp(&b.stage_id));
    let world = World {
        chars,
        assists,
        stages,
    };
    let mut pairs = vec![];
    for a in &ids {
        for b in &ids {
            if p1.as_ref().is_none_or(|v| v == a) && p2.as_ref().is_none_or(|v| v == b) {
                pairs.push((a, b));
            }
        }
    }
    let workers = jobs
        .min(thread::available_parallelism()?.get())
        .min(pairs.len());
    let rows = thread::scope(|scope| {
        let mut handles = vec![];
        for chunk in pairs.chunks(pairs.len().div_ceil(workers)) {
            let world = &world;
            handles.push(scope.spawn(move || {
                chunk
                    .iter()
                    .map(|(a, b)| {
                        let mut result =
                            std::panic::catch_unwind(|| run(world, a, b, seed, frames))
                                .unwrap_or_else(|panic| {
                                    let reason = panic
                                        .downcast_ref::<String>()
                                        .map(String::as_str)
                                        .or_else(|| panic.downcast_ref::<&str>().copied())
                                        .unwrap_or("unknown panic payload");
                                    json!({"status":"FAIL","reason":reason})
                                });
                        result["p1"] = json!(a);
                        result["p2"] = json!(b);
                        result
                    })
                    .collect::<Vec<_>>()
            }));
        }
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    let count = |status| rows.iter().filter(|r| r["status"] == status).count();
    let fail = count("FAIL");
    let summary = json!({"PASS":count("PASS"),"FAIL":fail,"SKIPPED":count("SKIPPED"),"NOT_RUN":ids.len()*ids.len()-rows.len()});
    let output = output.unwrap_or_else(|| asset_root.join("reports/full_roster_matchups.json"));
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(
        output,
        serde_json::to_vec(
            &json!({"sim_version":MATCH_STATE_VERSION,"seed":seed,"frames":frames,"scope":"ordered deterministic smoke","summary":summary,"rows":rows}),
        )?,
    )?;
    println!("{summary}");
    if fail > 0 {
        return Err("matchup failures recorded".into());
    }
    Ok(())
}
