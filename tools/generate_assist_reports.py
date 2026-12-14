"""Generate per-assist parity reports, native port docs and the full catalog doc (Phase 6B-2.1).

Reads only generated artifacts (catalog, promoted bundles, matrix reports); writes
`generated/reports/assist_<id>_parity_report.json`, `docs/ASSIST_<ID>_NATIVE_PORT.md`
and `docs/FULL_ASSIST_CATALOG.md`. Deterministic output (sorted keys, no timestamps).
"""

from __future__ import annotations

import argparse
import json
import pathlib

BATCH_1 = [
    "gin", "grimmjow", "halibel", "hinata", "hiruko", "ichigo_padipata",
    "ino", "jiraiya", "kenpachi", "obito_trueColors", "starrk", "suigetsu",
]
PRE_EXISTING = ["kon", "uryuu"]

# Native deviations shared by every assist (documented in KNOWN_ISSUES.md).
SHARED_PARTIALS = [
    "hit_cooldown=6 / is_attacking gate: native re-hit throttle, original Assister.getCurrentHits has no gate",
    "assist ground contact uses playerBottom only; original GameLogic.isInAir also applies FloorVO platforms",
    "nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are main_mc frame scripts)",
]


def _load(p: pathlib.Path) -> dict | None:
    return json.loads(p.read_text(encoding="utf-8")) if p.is_file() else None


def _matrix_summary(matrix: dict | None, aid: str, kind: str) -> dict:
    if not matrix:
        return {"status": "NOT_RUN"}
    cells = [c for c in matrix.get("rows", []) if c.get("assist") == aid]
    out: dict[str, int] = {}
    for c in cells:
        out[c["status"]] = out.get(c["status"], 0) + 1
    return {"kind": kind, "cells": len(cells), "by_status": dict(sorted(out.items()))}


def build_report(aid: str, bundle: dict, conv: dict, row: dict, fmat: dict | None, smat: dict | None) -> dict:
    events = bundle["timeline_events"]
    finish = [e["frame"] for e in events if e["method"] in ("finish", "removeSelf")]
    return {
        "assist_id": aid,
        "phase": "6B-2.1",
        "source_swf": bundle["source_swf"],
        "root_sprite_id": bundle["sprite_id"],
        "total_frames": bundle["total_frames"],
        "gameplay_fingerprint_sha256": bundle["gameplay_fingerprint_sha256"],
        "skills": bundle["skills"],
        "hitbox_frames": sorted(int(f) for f in bundle["hitboxes_by_frame"]),
        "gameplay_methods": row["gameplay_methods"],
        "presentation_methods": row["presentation_methods"],
        "explicit_finish_frames": finish,
        "implicit_end_frame": bundle["total_frames"] - 1,
        "unsupported": row["unsupported"],
        "conversion": conv,
        "fighter_matrix": _matrix_summary(fmat, aid, "fighter_x_assist_x_slot"),
        "stage_matrix": _matrix_summary(smat, aid, "assist_x_stage"),
        "verification": {
            "activation_cost_spawn_lifecycle_hit": "tests/phase6b2_1_assists.rs",
            "ggrs_synctest": "tests/phase6b2_1_assists.rs::ggrs_synctest_covers_assist_spawn_cost_and_removal_frames",
            "flash_runtime_comparison": "Pending (no Flash runtime allowed)",
        },
        "partial": SHARED_PARTIALS,
    }


def port_doc(r: dict, name: str) -> str:
    sk = "\n".join(
        f"| `{s['id']}` | {s['power']} | {s['hitType']} | {s['hitx']},{s['hity']} | {s['hurtTime']} | {s['hurtType']} | {s['isBreakDef']} |"
        for s in r["skills"]
    )
    fm, sm = r["fighter_matrix"], r["stage_matrix"]
    return f"""# Assist `{r['assist_id']}` — Native Port ({name})

Phase 6B-2.1. Source `{r['source_swf']}`, `main_mc` sprite {r['root_sprite_id']}, {r['total_frames']} frames.
Gameplay fingerprint `{r['gameplay_fingerprint_sha256']}`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
{sk}

Hitbox frames (direct `main_mc` children named after a HitVO id): {r['hitbox_frames']}.

### Timeline
- Gameplay methods: {', '.join(r['gameplay_methods']) or '-'}
- Presentation-only methods: {', '.join(r['presentation_methods']) or '-'}
- Explicit finish/removeSelf frames: {r['explicit_finish_frames'] or '-'}; implicit end (`Assister.renderAnimate`): frame {r['implicit_end_frame']}
- Unsupported constructs: {len(r['unsupported'])}

## Conversion
Atlas pages {r['conversion']['atlas_pages']}, unique sprites {r['conversion']['unique_sprites']}, missing frames {r['conversion']['missing_frames']}, empty frames {r['conversion']['empty_frames']}.

## Verification
- Fighter×assist×slot matrix: {fm.get('cells', 0)} cells, {fm.get('by_status', fm.get('status'))}
- Assist×stage matrix: {sm.get('cells', 0)} cells, {sm.get('by_status', sm.get('status'))}
- Rust tests: `tests/phase6b2_1_assists.rs` (cost, spawn, lifecycle, hit, snapshot, GGRS SyncTest d=2/4/6/8)
- Flash runtime comparison: Pending

## Partial (shared)
""" + "\n".join(f"- {p}" for p in r["partial"]) + "\n"


def catalog_doc(cat: dict) -> str:
    rows = "\n".join(
        f"| {r['selection_order']} | `{r['id']}` | {r['native_status']} | {r['total_frames']} | "
        f"{', '.join(r['hit_vo_ids']) or '-'} | {', '.join(r['blockers']) or '-'} |"
        for r in cat["playable"]
    )
    sel = ", ".join(f"`{s['id']}`" for s in cat["random_selectors"])
    unl = ", ".join(f"`{u}`" for u in cat["unlinked_swfs"])
    return f"""# Full Assist Catalog

Generated from `generated/catalog/assist_catalog.json` (pipeline {cat['pipeline_version']}).
Source: `{cat['source']}`.

- Playable entries: {cat['playable_count']} (native {cat['native_count']}, convertible {cat['convertible_count']}, blocked {cat['blocked_count']})
- Random selectors (not assists, kept out of the roster): {sel}
- Unlinked fz SWFs (not in assist.xml, never selectable): {unl}

| order | id | status | frames | HitVO | blockers |
|---|---|---|---|---|---|
{rows}

Blocker meaning: `api:<m>` = AssisiterCtrler/effect/owner API the native runtime does not implement;
`conditional_runtime_branch` = frame script branches on runtime state (not flattened);
`timeline:<m>` = unknown timeline call. See `docs/PHASE6B_2_2_PLAN.md`.
"""


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--assists", nargs="*", default=PRE_EXISTING + BATCH_1)
    args = ap.parse_args()
    cat = json.loads(pathlib.Path("generated/catalog/assist_catalog.json").read_text(encoding="utf-8"))
    rows = {r["id"]: r for r in cat["playable"]}
    fmat = _load(pathlib.Path("generated/reports/assist_fighter_matrix.json"))
    smat = _load(pathlib.Path("generated/reports/assist_stage_matrix.json"))
    for aid in args.assists:
        d = pathlib.Path("generated/assists") / aid
        bundle = json.loads((d / "assist.json").read_text(encoding="utf-8"))
        conv = json.loads((d / "conversion_report.json").read_text(encoding="utf-8"))
        rep = build_report(aid, bundle, conv, rows[aid], fmat, smat)
        out = pathlib.Path("generated/reports") / f"assist_{aid}_parity_report.json"
        out.write_text(json.dumps(rep, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")
        if aid in BATCH_1:
            doc = pathlib.Path("docs") / f"ASSIST_{aid.upper()}_NATIVE_PORT.md"
            doc.write_text(port_doc(rep, bundle["name"]), encoding="utf-8")
    pathlib.Path("docs/FULL_ASSIST_CATALOG.md").write_text(catalog_doc(cat), encoding="utf-8")
    print(f"reports={len(args.assists)} docs={len([a for a in args.assists if a in BATCH_1])}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
