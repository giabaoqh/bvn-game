"""Deterministic 25-form Tier 4 dependency graph, shared mechanic family audit & Phase 6A-5.1..6A-5.4 batching planner."""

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
    "in_match_internal_form": "ExcludedInternal",
}

MECHANIC_FAMILY_MAP: dict[str, str] = {
    "getAttacker": "attacker_handle_lookup",
    "setHurtAction": "counter_hurt_action",
    "addHpPercent": "healing_and_self_damage",
    "loseHp": "healing_and_self_damage",
    "setAllAct": "healing_and_self_damage",
    "loseEnergy": "energy_and_speed_modifiers",
    "speedUp": "energy_and_speed_modifiers",
    "setTargetDamping": "target_physics_and_sand_override",
    "setTargetVelocity": "target_physics_and_sand_override",
    "setCrossMap": "target_physics_and_sand_override",
    "hurtFly": "target_physics_and_sand_override",
    "stopFollowTarget": "attacker_follow_and_tracking",
    "main_mc_gotoAndStop": "reversible_stance_swap",
}

PHASE6A5_1_BATCH1_IDS = {
    "aizen",
    "byakuya_bankai",
    "ichigo_vizored_half",
    "itachi_old",
    "kenpachi",
    "orihime",
    "lee",
}

PHASE6A5_2_BATCH2_IDS = {
    "kakashi",
    "kakashi_kamui",
    "karin",
    "uryuu_ginreigojiaku",
    "yoruichi",
}

PHASE6A5_3_BATCH3_IDS = {
    "gaara_old",
    "itachi",
    "jiraiya",
    "juggo",
    "mayuri",
    "sasuke_susanoo",
    "soifon",
    "starrk",
    "temari",
}


def _classify_recommended_phase(
    fid: str,
    unsupported: list[str],
    ckm_probes: list[str],
    special_mcs: list[str],
    native_available: bool,
) -> str:
    if fid in PHASE6A5_1_BATCH1_IDS and native_available and not unsupported:
        return "phase6a5_1_special_combat_batch1"
    if fid in PHASE6A5_2_BATCH2_IDS and native_available and not unsupported:
        return "phase6a5_2_advanced_attacker_and_movement"
    if fid in ("minato", "sasuke_susanoo::form_susanoo"):
        return "phase6a5_4_sand_stance_and_excluded"
    if any(s.startswith("sand") for s in special_mcs):
        return "phase6a5_4_sand_stance_and_excluded"
    if fid in PHASE6A5_3_BATCH3_IDS or not unsupported:
        return "phase6a5_3_remaining_tier4_batch3"
    return "phase6a5_4_sand_stance_and_excluded"


def build_tier4_dependency_plan(
    imported_root: pathlib.Path = DEFAULT_IMPORTED,
    exported_root: pathlib.Path = DEFAULT_EXPORTED,
    generated_root: pathlib.Path = DEFAULT_GENERATED,
) -> dict:
    """Audit all 25 Tier-4 forms against Phase 6A-5.1..6A-5.4 roadmap (Phase 6B is reserved for Maps & Assists)."""
    catalog_dir = generated_root / "catalog"
    cat = json.loads((catalog_dir / "character_catalog.json").read_text(encoding="utf-8"))
    mech = json.loads((catalog_dir / "mechanics_matrix.json").read_text(encoding="utf-8"))
    anim = json.loads((catalog_dir / "animation_coverage.json").read_text(encoding="utf-8"))
    tgraph = json.loads((catalog_dir / "transformation_graph.json").read_text(encoding="utf-8"))

    cat_by_id = {p["id"]: p for p in cat["playable_fighters"]}
    anim_by_id = {f["id"]: f for f in anim["forms"]}

    forward_edges: dict[str, list[dict]] = {}
    reverse_edges: dict[str, list[dict]] = {}
    for edge in tgraph.get("edges", []):
        src = edge["source_id"]
        dst = edge["target_id"]
        forward_edges.setdefault(src, []).append(edge)
        reverse_edges.setdefault(dst, []).append(edge)

    tier4_chars = [c for c in mech["characters"] if c.get("porting_tier") == 4]
    entries: list[dict] = []
    family_members: dict[str, list[str]] = {}
    phase_counts: dict[str, int] = {}

    for c in sorted(tier4_chars, key=lambda x: x["id"]):
        fid = c["id"]
        cmeta = cat_by_id.get(fid, {})
        ameta = anim_by_id.get(fid, {})
        url = cmeta.get("url") or c.get("url", "")
        exp_scripts = mech_mod._exported_dir_for_character(exported_root, fid, url) if url else None
        exported_available = exp_scripts is not None and exp_scripts.is_dir()

        select_role = CATEGORY_TO_SELECT_ROLE.get(c.get("category", ""), "ExcludedInternal")
        required_apis = list(c.get("detected_mechanics", []))
        partial_mechanics = list(c.get("partial_mechanics", []))
        unsupported_mechanics = list(c.get("unsupported_mechanics", []))
        ckm_probes = list(ameta.get("ckm_probe_markers", []))
        special_mcs = list(ameta.get("special_mc_instances", []))

        families = sorted(
            {
                MECHANIC_FAMILY_MAP.get(m, m)
                for m in unsupported_mechanics
            }
            | ({"sand_entity"} if any(s.startswith("sand") for s in special_mcs) else set())
            | ({"multi_probe"} if ckm_probes else set())
        )
        for fam in families:
            family_members.setdefault(fam, []).append(fid)

        native_available = (generated_root / "characters" / fid / "character.json").is_file()
        phase_rec = _classify_recommended_phase(fid, unsupported_mechanics, ckm_probes, special_mcs, native_available)
        phase_counts[phase_rec] = phase_counts.get(phase_rec, 0) + 1

        fwd = forward_edges.get(fid, [])
        rev = reverse_edges.get(fid, [])

        entries.append(
            {
                "id": fid,
                "name": c.get("name", fid),
                "swf_url": url,
                "select_role": select_role,
                "native_available": native_available,
                "exported_scripts_available": exported_available,
                "required_apis": required_apis,
                "partial_mechanics": partial_mechanics,
                "unsupported_mechanics": unsupported_mechanics,
                "mechanic_families": families,
                "ckm_probe_markers": ckm_probes,
                "special_mc_instances": special_mcs,
                "transformation_dependencies": {
                    "transforms_to": [
                        {
                            "target_id": e["target_id"],
                            "mechanism": e["mechanism"],
                            "target_native": (generated_root / "characters" / e["target_id"] / "character.json").is_file(),
                        }
                        for e in fwd
                    ],
                    "transformed_from": [
                        {
                            "source_id": e["source_id"],
                            "mechanism": e["mechanism"],
                            "source_native": (generated_root / "characters" / e["source_id"] / "character.json").is_file(),
                        }
                        for e in rev
                    ],
                },
                "recommended_phase": phase_rec,
            }
        )

    return {
        "schema_version": 1,
        "summary": {
            "tier4_total_forms": len(entries),
            "native_implemented_count": sum(1 for e in entries if e["native_available"]),
            "exported_scripts_count": sum(1 for e in entries if e["exported_scripts_available"]),
            "phase_counts": dict(sorted(phase_counts.items())),
            "family_counts": {k: len(v) for k, v in sorted(family_members.items())},
        },
        "mechanic_families": {k: sorted(v) for k, v in sorted(family_members.items())},
        "forms": entries,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate deterministic Tier 4 dependency plan JSON.")
    parser.add_argument(
        "--out",
        type=pathlib.Path,
        default=DEFAULT_GENERATED / "catalog" / "tier4_dependency_plan.json",
    )
    args = parser.parse_args()
    plan = build_tier4_dependency_plan()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(plan, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(json.dumps(plan["summary"], indent=2))


if __name__ == "__main__":
    main()
