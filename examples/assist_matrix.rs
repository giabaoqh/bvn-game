//! Phase 6B-2.1 fighter x assist and assist x stage verification matrices.
//!
//! Fighter x assist: every playable fighter owns every native assist in BOTH player slots
//! (65 x N x 2 cells). Assist x stage: every native assist on every playable stage (N x 19).
//! Each cell scripts a real summon, records activation / fzqi cost / animation progress /
//! removal / hits, checks entity-ID uniqueness, and proves determinism with a second
//! independent run plus a mid-run snapshot restore. A cell whose summon never happens is
//! reported `NOT_COVERED`, never `PASS`.
//!
//! Run with: cargo run --release --example assist_matrix -- --frames 360 --jobs 6

use bvn_native::assist::AssistRegistry;
use bvn_native::character::CharacterRegistry;
use bvn_native::netcode::checksum::compute_rollback_checksum;
use bvn_native::netcode::input::{NetInput, BTN_ASSIST};
use bvn_native::netcode::presentation::inspect_entity_reconciliation;
use bvn_native::netcode::rollback::{advance_deterministic_round_state, RollbackSnapshot};
use bvn_native::simulation::{MatchSimState, StageSimConfig, FP_SCALE, MATCH_STATE_VERSION};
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

const SUMMON_AT: usize = 6;

/// Owner holds the assist key for 3 frames; everyone else idles.
fn input(t: usize, player: usize, owner: usize) -> NetInput {
    if player == owner && (SUMMON_AT..SUMMON_AT + 3).contains(&t) {
        NetInput::from_bits(BTN_ASSIST)
    } else {
        NetInput::from_bits(0)
    }
}

fn step(snap: &mut RollbackSnapshot, t: usize, owner: usize, w: &World) {
    let fi = std::array::from_fn(|p| {
        let cur = input(t, p, owner);
        let prev = NetInput::from_bits(snap.prev_buttons[p]);
        snap.prev_buttons[p] = cur.buttons;
        cur.to_fighter_input(prev)
    });
    snap.sim
        .step_with_assists(fi, &w.chars.variants, &w.assists.assists);
    advance_deterministic_round_state(snap);
}

#[allow(clippy::too_many_arguments)]
fn run_cell(
    w: &World,
    p1: usize,
    p2: usize,
    owner: usize,
    assist: usize,
    stage: &StageSimConfig,
    frames: usize,
) -> Value {
    let mut assists = [None, None];
    assists[owner] = Some(assist);
    let init = || {
        let mut sim = MatchSimState::new_match_configured(
            p1,
            p2,
            stage.clone(),
            assists[0],
            assists[1],
            &w.chars.variants,
            &w.assists.assists,
        );
        // Place the target 160 px in front of the owner on the owner's floor height.
        let o = &sim.fighters[owner];
        let dir = if o.facing_right { 1 } else { -1 };
        let (ox, oy) = (o.x_fp, o.y_fp);
        let tgt = &mut sim.fighters[1 - owner];
        tgt.x_fp = ox + dir * 160 * FP_SCALE;
        tgt.y_fp = oy;
        RollbackSnapshot::new(sim, Default::default())
    };
    let mut a = init();
    let hp0 = a.sim.fighters[1 - owner].hp;
    let (mut spawned_at, mut removed_at, mut max_anim, mut active_ticks) = (None, None, 0u32, 0u32);
    let mut fzqi_after_spawn = None;
    let mut max_y_below_floor = i32::MIN;
    let mid = frames / 2;
    let (mut saved, mut mid_cs) = (Vec::new(), 0u128);
    let mut cs = Vec::with_capacity(frames);
    for t in 0..frames {
        if t == mid {
            saved = serde_json::to_vec(&a).unwrap();
            mid_cs = compute_rollback_checksum(&a);
        }
        let had = !a.sim.assists.is_empty();
        step(&mut a, t, owner, w);
        if inspect_entity_reconciliation(&a.sim).duplicate_ids_found {
            return json!({"status": "FAIL", "reason": "duplicate entity id", "frame": t});
        }
        if a.sim.assists.len() > 1 {
            return json!({"status": "FAIL", "reason": "duplicate assist spawn", "frame": t});
        }
        if let Some(x) = a.sim.assists.first() {
            if x.owner_fighter_id as usize != owner {
                return json!({"status": "FAIL", "reason": "wrong assist owner"});
            }
            if spawned_at.is_none() {
                spawned_at = Some(t);
                fzqi_after_spawn = Some(a.sim.fighters[owner].fzqi_fp);
            }
            active_ticks += 1;
            max_anim = max_anim.max(x.anim_frame);
            max_y_below_floor = max_y_below_floor.max(x.y_fp - stage.player_bottom_fp);
        } else if had && removed_at.is_none() {
            removed_at = Some(t);
        }
        cs.push(compute_rollback_checksum(&a));
    }
    // Independent second run + mid-run snapshot restore must reproduce every checksum.
    let mut b = init();
    for (t, exp) in cs.iter().enumerate() {
        step(&mut b, t, owner, w);
        if compute_rollback_checksum(&b) != *exp {
            return json!({"status": "FAIL", "reason": "dual-run divergence", "frame": t});
        }
    }
    let mut r: RollbackSnapshot = serde_json::from_slice(&saved).unwrap();
    if compute_rollback_checksum(&r) != mid_cs {
        return json!({"status": "FAIL", "reason": "snapshot checksum mismatch"});
    }
    for (t, exp) in cs.iter().enumerate().skip(mid) {
        step(&mut r, t, owner, w);
        if compute_rollback_checksum(&r) != *exp {
            return json!({"status": "FAIL", "reason": "restore divergence", "frame": t});
        }
    }
    let Some(sp) = spawned_at else {
        return json!({"status": "NOT_COVERED", "reason": "summon never happened",
                      "owner_state": format!("{:?}", a.sim.fighters[owner].state)});
    };
    if fzqi_after_spawn != Some(0) {
        return json!({"status": "FAIL", "reason": "fzqi not consumed on spawn"});
    }
    if max_y_below_floor > 0 {
        return json!({"status": "FAIL", "reason": "assist below playerBottom"});
    }
    let total = w.assists.assists[assist].assist.total_frames;
    let removed_ok = removed_at.is_some() && max_anim + 1 == total;
    if !removed_ok && removed_at.is_some() {
        // Early removal is only legal via an explicit `finish`/`removeSelf` timeline event.
        let has_early = w.assists.assists[assist]
            .assist
            .timeline_events
            .iter()
            .any(|e| (e.method == "finish" || e.method == "removeSelf") && e.frame < total - 1);
        if !has_early {
            return json!({"status": "FAIL", "reason": "unexpected removal frame", "max_anim": max_anim});
        }
    }
    let round_reset = removed_at.is_none() && a.sim.assists.is_empty();
    json!({
        "status": if removed_at.is_some() || round_reset { "PASS" } else { "INCOMPLETE" },
        "spawn_frame": sp,
        "removed_frame": removed_at,
        "active_ticks": active_ticks,
        "max_anim_frame": max_anim,
        "target_damaged": a.sim.fighters[1 - owner].hp < hp0 || a.round_state.round_number > 1,
        "checksum": format!("{:032x}", cs[frames - 1]),
    })
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let (mut frames, mut jobs) = (360usize, 4usize);
    let root = PathBuf::from("generated");
    let mut out = root.join("reports");
    while let Some(f) = args.next() {
        match f.as_str() {
            "--frames" => frames = args.next().ok_or("--frames")?.parse()?,
            "--jobs" => jobs = args.next().ok_or("--jobs")?.parse::<usize>()?.max(1),
            "--out-dir" => out = PathBuf::from(args.next().ok_or("--out-dir")?),
            other => return Err(format!("unknown flag {other}").into()),
        }
    }
    let cat: Catalog =
        serde_json::from_slice(&fs::read(root.join("catalog/character_catalog.json"))?)?;
    let chars = CharacterRegistry::load_default(&root.join("characters"))?;
    let assists = AssistRegistry::load_default(&root.join("assists"))?;
    let sreg = StageRegistry::load_default(&root.join("stages"))?;
    let stages: Vec<StageSimConfig> = sreg
        .stages
        .iter()
        .map(|s| StageSimConfig::from_stage(&s.stage, &s.floors))
        .collect();
    let w = World {
        chars,
        assists,
        stages,
    };
    let shuangji = w
        .stages
        .iter()
        .position(|s| s.stage_id == "shuangji")
        .ok_or("shuangji")?;
    let naruto = w.chars.index_of("naruto").ok_or("naruto")?;
    let ichigo = w.chars.index_of("ichigo").ok_or("ichigo")?;

    // (kind, fighter_id, p1, p2, owner, assist_idx, stage_idx)
    let mut cells: Vec<(&str, String, usize, usize, usize, usize, usize)> = Vec::new();
    for f in &cat.playable_fighters {
        let fi = w.chars.index_of(&f.id).ok_or("fighter")?;
        let opp = if fi == naruto { ichigo } else { naruto };
        for ai in 0..w.assists.assists.len() {
            cells.push(("fighter_assist", f.id.clone(), fi, opp, 0, ai, shuangji));
            cells.push(("fighter_assist", f.id.clone(), opp, fi, 1, ai, shuangji));
        }
    }
    for ai in 0..w.assists.assists.len() {
        for si in 0..w.stages.len() {
            cells.push(("assist_stage", "ichigo".into(), ichigo, naruto, 0, ai, si));
        }
    }
    let workers = jobs
        .min(thread::available_parallelism()?.get())
        .min(cells.len());
    let rows: Vec<Value> = thread::scope(|s| {
        let hs: Vec<_> = cells
            .chunks(cells.len().div_ceil(workers))
            .map(|chunk| {
                let w = &w;
                s.spawn(move || {
                    chunk
                        .iter()
                        .map(|(kind, fid, p1, p2, owner, ai, si)| {
                            let mut r = run_cell(w, *p1, *p2, *owner, *ai, &w.stages[*si], frames);
                            r["kind"] = json!(kind);
                            r["fighter"] = json!(fid);
                            r["slot"] = json!(if *owner == 0 { "P1" } else { "P2" });
                            r["assist"] = json!(w.assists.assists[*ai].assist.id);
                            r["stage"] = json!(w.stages[*si].stage_id);
                            r
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    fs::create_dir_all(&out)?;
    let mut any_fail = false;
    for kind in ["fighter_assist", "assist_stage"] {
        let rs: Vec<&Value> = rows.iter().filter(|r| r["kind"] == kind).collect();
        let count = |s: &str| rs.iter().filter(|r| r["status"] == s).count();
        let summary = json!({
            "kind": kind, "total": rs.len(), "PASS": count("PASS"), "FAIL": count("FAIL"),
            "NOT_COVERED": count("NOT_COVERED"), "INCOMPLETE": count("INCOMPLETE"),
            "target_damaged": rs.iter().filter(|r| r["target_damaged"] == true).count(),
            "frames": frames, "sim_version": MATCH_STATE_VERSION,
            "native_assists": w.assists.all_ids(),
        });
        any_fail |= count("FAIL") > 0;
        println!("{summary}");
        let name = if kind == "fighter_assist" {
            "assist_fighter_matrix.json"
        } else {
            "assist_stage_matrix.json"
        };
        fs::write(
            out.join(name),
            serde_json::to_vec_pretty(&json!({"summary": summary, "rows": rs}))?,
        )?;
    }
    if any_fail {
        return Err("assist_matrix recorded failures".into());
    }
    Ok(())
}
