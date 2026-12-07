"""Deterministic 35-form Tier 3 dependency graph & batching planner."""

from __future__ import annotations

import argparse
import json
import pathlib
import sys

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import audit_character_mechanics as mech_mod

REPO_ROOT = TOOLS_DIR.parent
DEFAULT_IMPORTED = REPO_ROOT / "imported" / "assets"
DEFAULT_EXPORTED = REPO_ROOT / "exported"
DEFAULT_GENERATED = REPO_ROOT / "generated"

CATEGORY_TO_SELECT_ROLE = {
    "root_grid_fighter": "RootGrid",
    "dual_listed_variant": "DualListed",
    "sub_menu_transformation": "SubmenuOnly",
    "legacy_old_variant": "LegacyOldVariant",
}


def build_tier3_dependency_plan(
    imported_root: pathlib.Path = DEFAULT_IMPORTED,
    exported_root: pathlib.Path = DEFAULT_EXPORTED,
    generated_root: pathlib.Path = DEFAULT_GENERATED,
) -> dict:
    catalog_dir = generated_root / "catalog"
    cat = json.loads((catalog_dir / "character_catalog.json").read_text(encoding="utf-8"))
    mech = json.loads((catalog_dir / "mechanics_matrix.json").read_text(encoding="utf-8"))
    anim = json.loads((catalog_dir / "animation_coverage.json").read_text(encoding="utf-8"))
    tgraph = json.loads((catalog_dir / "transformation_graph.json").read_text(encoding="utf-8"))

    # Confirm internal / unused forms stay excluded from playable fighters
    playable_ids = {p["id"] for p in cat["playable_fighters"]}
    assert "minato" not in playable_ids, "unused SWF minato must remain excluded from playable_fighters"
    assert (
        "sasuke_susanoo::form_susanoo" not in playable_ids
    ), "internal stance form_susanoo must remain excluded from playable_fighters"

    cat_by_id = {p["id"]: p for p in cat["playable_fighters"]}
    anim_by_id = {f["id"]: f for f in anim["forms"]}

    reverse_edges: dict[str, list[dict]] = {}
    forward_edges: dict[str, list[dict]] = {}
    for edge in tgraph.get("edges", []):
        src = edge["source_id"]
        dst = edge["target_id"]
        forward_edges.setdefault(src, []).append(edge)
        reverse_edges.setdefault(dst, []).append(edge)

    tier3_chars = [c for c in mech["characters"] if c.get("porting_tier") == 3]
    assert len(tier3_chars) == 35, f"expected 35 Tier 3 forms, got {len(tier3_chars)}"

    entries: list[dict] = []
    batch_counts: dict[str, int] = {}

    for c in sorted(tier3_chars, key=lambda x: x["id"]):
        fid = c["id"]
        cmeta = cat_by_id.get(fid, {})
        ameta = anim_by_id.get(fid, {})
        url = cmeta.get("url", "")
        exp_scripts = mech_mod._exported_dir_for_character(exported_root, fid, url) if url else None
        exported_available = exp_scripts is not None and exp_scripts.is_dir()

        select_role = CATEGORY_TO_SELECT_ROLE.get(
            c.get("category", ""), "ExcludedInternal"
        )
        required_apis = list(c.get("detected_mechanics", []))
        partial_mechanics = list(c.get("partial_mechanics", []))
        unsupported_mechanics = list(c.get("unsupported_mechanics", []))

        fwd = forward_edges.get(fid, [])
        rev = reverse_edges.get(fid, [])
        transformation_dependencies = {
            "transforms_to": [
                {
                    "target_id": e["target_id"],
                    "mechanism": e["mechanism"],
                    "target_native": cat_by_id.get(e["target_id"], {}).get("native_status") == "implemented",
                }
                for e in fwd
            ],
            "transformed_from": [
                {
                    "source_id": e["source_id"],
                    "mechanism": e["mechanism"],
                    "source_native": cat_by_id.get(e["source_id"], {}).get("native_status") == "implemented",
                }
                for e in rev
            ],
            "chain_note": (
                "Target form should be converted/co-batched so in-match doWanKai unlocks seamlessly"
                if fwd
                else ("Standalone or target form reached via doWanKai" if not rev else "Target form of doWanKai")
            ),
        }

        attacker_dependencies = {
            "uses_add_attacker": "addAttacker" in required_apis,
            "uses_fire_projectile": "fire" in required_apis,
            "uses_just_hit": ("justHit" in required_apis) or ("justHitToPlay" in required_apis),
            "uses_hit_target_action": "setHitTarget" in required_apis,
            "requires_attacker_manifest_audit": "addAttacker" in required_apis,
        }

        animation_blockers = {
            "ready_for_ffdec_extract_pipeline": bool(ameta.get("ready_for_ffdec_extract_pipeline", False)),
            "pipeline_gaps": list(ameta.get("pipeline_gaps", [])),
            "ckm_probe_markers": list(ameta.get("ckm_probe_markers", [])),
            "action_clip_depth_placements": int(ameta.get("action_clip_depth_placements", 0)),
            "rotated_skewed_collision_boxes": int(ameta.get("rotated_skewed_collision_boxes", 0)),
            "max_sprite_nesting_depth": int(ameta.get("max_sprite_nesting_depth", 0)),
            "total_frames": int(ameta.get("total_frames", 0)),
        }

        native_available = c.get("native_status") == "implemented"

        # Complexity heuristic based solely on deterministic static metrics
        complexity_score = 0
        if unsupported_mechanics:
            complexity_score += 2 * len(unsupported_mechanics)
        if fwd:
            complexity_score += 2
        if attacker_dependencies["uses_add_attacker"]:
            complexity_score += 1
        if animation_blockers["ckm_probe_markers"] or not animation_blockers["ready_for_ffdec_extract_pipeline"]:
            complexity_score += 2
        if animation_blockers["total_frames"] >= 1600:
            complexity_score += 1
        if complexity_score >= 4:
            estimated_complexity = "high"
        elif complexity_score >= 2:
            estimated_complexity = "medium"
        else:
            estimated_complexity = "low"

        # Clean disjoint batch recommendation (never double-counted)
        if native_available:
            recommended_batch = "native_already_implemented"
        elif unsupported_mechanics:
            recommended_batch = "blocked_by_unsupported_tier3_api"
        elif not animation_blockers["ready_for_ffdec_extract_pipeline"]:
            recommended_batch = "phase6a4_2_animation_review"
        elif fwd and any(
            not cat_by_id.get(e["target_id"], {}).get("native_status") == "implemented"
            for e in fwd
        ):
            # Transform root pair eligible together (e.g., rukia + rukia_shikai)
            recommended_batch = "phase6a4_2_transform_pair_candidate"
        else:
            recommended_batch = "phase6a4_1_unblocked_candidate"

        batch_counts[recommended_batch] = batch_counts.get(recommended_batch, 0) + 1
        entries.append(
            {
                "id": fid,
                "name": c.get("name", fid),
                "comic_type": c.get("comic_type"),
                "swf_url": url,
                "select_role": select_role,
                "required_apis": required_apis,
                "partial_mechanics": partial_mechanics,
                "unsupported_mechanics": unsupported_mechanics,
                "transformation_dependencies": transformation_dependencies,
                "attacker_dependencies": attacker_dependencies,
                "animation_blockers": animation_blockers,
                "exported_available": exported_available,
                "estimated_complexity": estimated_complexity,
                "native_available": native_available,
                "recommended_batch": recommended_batch,
            }
        )

    return {
        "schema_version": 1,
        "summary": {
            "tier3_total_forms": len(entries),
            "native_implemented_count": sum(1 for e in entries if e["native_available"]),
            "remaining_not_ported_count": sum(1 for e in entries if not e["native_available"]),
            "exported_available_count": sum(1 for e in entries if e["exported_available"]),
            "excluded_verified": ["minato", "sasuke_susanoo::form_susanoo"],
            "recommended_batch_counts": dict(sorted(batch_counts.items())),
        },
        "forms": entries,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate 35-form Tier 3 dependency plan JSON.")
    parser.add_argument("--imported", type=pathlib.Path, default=DEFAULT_IMPORTED)
    parser.add_argument("--exported", type=pathlib.Path, default=DEFAULT_EXPORTED)
    parser.add_argument("--generated", type=pathlib.Path, default=DEFAULT_GENERATED)
    args = parser.parse_args()

    plan = build_tier3_dependency_plan(args.imported, args.exported, args.generated)
    out_path = args.generated / "catalog" / "tier3_dependency_plan.json"
    out_path.write_text(
        json.dumps(plan, indent=2, ensure_ascii=False, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    s = plan["summary"]
    print(
        f"Tier 3 plan OK: {s['tier3_total_forms']} forms "
        f"(native={s['native_implemented_count']}, remaining={s['remaining_not_ported_count']}), "
        f"batches={s['recommended_batch_counts']}"
    )


if __name__ == "__main__":
    main()
