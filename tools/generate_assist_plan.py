"""Phase 6B-2 dependency auditor for all 37 original playable assists -> assist_dependency_plan.json."""

from __future__ import annotations

import argparse
import json
import pathlib
import sys

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import extract_assists
import swf_abc
import swf_timeline

REPO_ROOT = TOOLS_DIR.parent
DEFAULT_CATALOG = REPO_ROOT / "generated" / "catalog" / "character_catalog.json"
DEFAULT_IMPORTED = REPO_ROOT / "imported" / "assets"
DEFAULT_ASSIST_GEN = REPO_ROOT / "generated" / "assists"
DEFAULT_OUT = REPO_ROOT / "generated" / "catalog" / "assist_dependency_plan.json"


def build_assist_plan(
    catalog_path: pathlib.Path = DEFAULT_CATALOG,
    imported_root: pathlib.Path = DEFAULT_IMPORTED,
    generated_assists_dir: pathlib.Path = DEFAULT_ASSIST_GEN,
) -> dict:
    cat = json.loads(catalog_path.read_text(encoding="utf-8"))
    assists = cat.get("assists", [])

    native_supported = set()
    # Read already-supported combat APIs from mechanics_matrix.json if available
    mm_path = catalog_path.parent / "mechanics_matrix.json"
    if mm_path.is_file():
        mm = json.loads(mm_path.read_text(encoding="utf-8"))
        for row in mm.get("combat_apis", []):
            if row.get("status") == "supported":
                native_supported.add(row["api"])

    method_counts: dict[str, int] = {}
    entries = []
    for order_idx, item in enumerate(assists):
        aid = item["id"]
        swf_rel = item["url"]
        swf_path = imported_root / swf_rel
        doc = swf_timeline.SwfDocument.from_file(swf_path)
        abc = swf_abc.parse_swf_abc(swf_path)
        methods = set()
        for cls in abc.values():
            methods |= cls.called_methods
        for m in methods:
            method_counts[m] = method_counts.get(m, 0) + 1

        is_native = (generated_assists_dir / aid / "assist.json").is_file()
        # Inspect exported/assists/ or main_mc sprite count
        entries.append(
            {
                "id": aid,
                "order": order_idx,
                "original_name": item["name"],
                "comic_type": item["comic_type"],
                "source_swf": swf_rel,
                "source_swf_bytes": swf_path.stat().st_size if swf_path.is_file() else 0,
                "native_status": "native" if is_native else "pending_6b2",
                "sprite_count": len(doc.sprites),
                "symbols": sorted(doc.symbols.values()),
                "called_methods": sorted(methods),
            }
        )

    # Phase 6B-2.1: bytecode-verified classification from the catalog-driven extractor.
    cat_rows = {r["id"]: r for r in extract_assists.build_catalog(
        imported_root.parent.parent / "imported" / "assets" / "config" / "assist.xml"
        if not (imported_root / "config" / "assist.xml").is_file()
        else imported_root / "config" / "assist.xml",
        imported_assets=imported_root,
        generated_root=generated_assists_dir,
    )["playable"]}
    for e in entries:
        row = cat_rows.get(e["id"], {})
        e["blockers"] = row.get("blockers", ["missing_catalog_row"])
        e["gameplay_methods"] = row.get("gameplay_methods", [])
        e["presentation_methods"] = row.get("presentation_methods", [])
        e["hit_vo_ids"] = row.get("hit_vo_ids", [])
        e["total_frames"] = row.get("total_frames")
        e["dependency_group"], e["recommended_batch"] = recommend_batch(e)
        if e["native_status"] != "native":
            e["native_status"] = "blocked"

    return {
        "schema_version": 2,
        "phase_target": "6B-2.2",
        "total_assists": len(entries),
        "native_assists": sum(1 for e in entries if e["native_status"] == "native"),
        "pending_assists": sum(1 for e in entries if e["native_status"] != "native"),
        "shared_method_frequency": dict(
            sorted(method_counts.items(), key=lambda kv: (-kv[1], kv[0]))
        ),
        "assists": entries,
    }


_CHILD_APIS = {"api:addAttacker", "api:fire"}
_TIMELINE_APIS = {"api:gotoAndPlay", "api:setDirectToTarget", "api:setHitTarget", "api:justHit"}
_OWNER_APIS = {"api:defenseUp", "api:addHp", "api:speedUp"}


def recommend_batch(entry: dict) -> tuple[str, str]:
    """Dependency group + 6B-2.2 sub-batch derived only from verified blockers."""
    if entry["native_status"] == "native":
        return "native", "done"
    b = set(entry["blockers"])
    if not b:
        return "none", "6B-2.2a"
    if any(x.startswith("conditional") or x.startswith("decode") or x.startswith("source") for x in b):
        return "runtime_conditionals", "6B-2.2c"
    if b & _CHILD_APIS:
        return "child_attackers_projectiles", "6B-2.2b"
    if b <= (_TIMELINE_APIS | _OWNER_APIS):
        return ("owner_resources" if b <= _OWNER_APIS else "timeline_hit_reactions"), "6B-2.2a"
    return "other_apis", "6B-2.2c"


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate Phase 6B-2 assist_dependency_plan.json.")
    parser.add_argument("--catalog", type=pathlib.Path, default=DEFAULT_CATALOG)
    parser.add_argument("--imported", type=pathlib.Path, default=DEFAULT_IMPORTED)
    parser.add_argument("--generated-assists", type=pathlib.Path, default=DEFAULT_ASSIST_GEN)
    parser.add_argument("--out", type=pathlib.Path, default=DEFAULT_OUT)
    args = parser.parse_args()

    doc = build_assist_plan(args.catalog, args.imported, args.generated_assists)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(doc, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(
        f"Audited {doc['total_assists']} assists ({doc['native_assists']} native, {doc['pending_assists']} pending 6B-2)."
    )


if __name__ == "__main__":
    main()
