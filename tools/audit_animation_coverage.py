"""Deterministic SWF animation, hitbox/hurtbox, mask, and nesting coverage auditor."""

from __future__ import annotations

import argparse
import json
import pathlib
import sys

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import audit_character_roster as roster_mod
import swf_timeline

REPO_ROOT = TOOLS_DIR.parent
DEFAULT_IMPORTED = REPO_ROOT / "imported" / "assets"
DEFAULT_GENERATED = REPO_ROOT / "generated"

REQUIRED_CORE_LABELS = [
    "站立",
    "走",
    "跳",
    "落",
    "瞬步",
    "防御",
    "被打",
    "砍1",
    "招1",
    "招2",
    "招3",
    "必杀",
]


def _max_sprite_depth(
    doc: swf_timeline.SwfDocument,
    cid: int,
    seen: set[int],
    memo: dict[int, int] | None = None,
) -> int:
    if memo is None:
        memo = {}
    if cid in memo:
        return memo[cid]
    sp = doc.sprites.get(cid)
    if sp is None or cid in seen:
        return 0
    seen = seen | {cid}
    child_ids = {
        e.character_id
        for fr in sp.frames
        for e in fr.values()
        if e.character_id in doc.sprites
    }
    best = 0
    for ch_id in child_ids:
        d = 1 + _max_sprite_depth(doc, ch_id, seen, memo)
        if d > best:
            best = d
    memo[cid] = best
    return best


def build_animation_coverage(
    imported_root: pathlib.Path = DEFAULT_IMPORTED,
    generated_root: pathlib.Path = DEFAULT_GENERATED,
) -> dict:
    catalog, _ = roster_mod.build_roster_audit(imported_root, generated_root)
    swf_docs: dict[str, swf_timeline.SwfDocument] = {}

    def get_doc(url: str) -> swf_timeline.SwfDocument:
        if url not in swf_docs:
            swf_docs[url] = swf_timeline.SwfDocument.from_file(imported_root / url)
        return swf_docs[url]

    entries: list[dict] = list(catalog["playable_fighters"])
    for u in catalog["unlinked_fighter_swfs"]:
        entries.append(
            {
                "id": u["id"],
                "name": f"{u['id']} (Unused SWF)",
                "url": u["url"],
                "category": "unused_unlinked_swf",
                "action_sprite_id": u["action_sprite_id"],
                "action_sprite_symbol": u["action_sprite_symbol"],
                "native_status": "not_ported",
            }
        )
    sdoc = get_doc("fighter/sasuke_susanoo.swf")
    _, fmap = roster_mod._map_main_mc_frames(sdoc, roster_mod._find_action_sprites(sdoc))
    if 3 in fmap:
        entries.append(
            {
                "id": "sasuke_susanoo::form_susanoo",
                "name": "Susanoo Stance (Internal Form)",
                "url": "fighter/sasuke_susanoo.swf",
                "category": "in_match_internal_form",
                "action_sprite_id": fmap[3],
                "action_sprite_symbol": sdoc.symbols.get(fmap[3], ""),
                "native_status": "not_ported",
            }
        )

    forms_out: list[dict] = []
    for item in sorted(entries, key=lambda x: x["id"]):
        fid = item["id"]
        url = item["url"]
        doc = get_doc(url)
        cid = item.get("action_sprite_id")
        sp = doc.sprites.get(cid) if cid is not None else None
        if sp is None:
            continue

        lbls = set(sp.labels.values())
        missing_core = [l for l in REQUIRED_CORE_LABELS if l not in lbls]
        has_hurtbox = False
        bdmn_frames = 0
        aimain_frames = 0
        hitbox_frames = 0
        hitbox_names: set[str] = set()
        ckm_probes: set[str] = set()
        special_mcs: set[str] = set()
        rotated_boxes = 0
        clip_depth_placements = 0
        nested_multiframe_ids: set[int] = set()
        nested_rot_skew = 0

        for fr in sp.frames:
            has_hb_frame = False
            has_hit_frame = False
            for e in fr.values():
                if e.clip_depth:
                    clip_depth_placements += 1
                nm = e.name or ""
                is_rot = abs(e.matrix.b) > 1e-4 or abs(e.matrix.c) > 1e-4
                if nm == "bdmn":
                    bdmn_frames += 1
                    has_hb_frame = True
                    if is_rot:
                        rotated_boxes += 1
                elif nm == "AImain":
                    aimain_frames += 1
                    if is_rot:
                        rotated_boxes += 1
                elif nm.endswith("atm"):
                    has_hit_frame = True
                    hitbox_names.add(nm)
                    if is_rot:
                        rotated_boxes += 1
                elif nm.endswith("ckm"):
                    ckm_probes.add(nm)
                elif nm.startswith("sand") or nm == "move_mc":
                    special_mcs.add(nm)
                elif e.character_id in doc.sprites:
                    csp = doc.sprites[e.character_id]
                    if csp.frame_count >= 2:
                        nested_multiframe_ids.add(e.character_id)
                        if is_rot:
                            nested_rot_skew += 1
            if has_hb_frame:
                has_hurtbox = True
            if has_hit_frame:
                hitbox_frames += 1

        # Count clip_depth inside nested child sprites as well
        nested_clip_depth = 0
        for nid in sorted(nested_multiframe_ids):
            for nfr in doc.sprites[nid].frames:
                for ne in nfr.values():
                    if ne.clip_depth:
                        nested_clip_depth += 1

        max_depth = _max_sprite_depth(doc, cid, set())
        gaps: list[str] = []
        if clip_depth_placements > 0 or nested_clip_depth > 0:
            gaps.append("clip_depth_masks (handled when rasterized via FFDec export)")
        if ckm_probes:
            gaps.append("custom_probe_rects (*ckm excluded/unparsed by extract_animations.py)")
        if "sandMc" in special_mcs or any(s.startswith("sand") for s in special_mcs):
            gaps.append("sandMc_dynamic_entity_layer")
        if missing_core:
            gaps.append(f"missing_core_labels:{','.join(missing_core)}")

        forms_out.append(
            {
                "id": fid,
                "url": url,
                "category": item["category"],
                "native_status": item["native_status"],
                "action_sprite_id": cid,
                "action_sprite_symbol": item.get("action_sprite_symbol"),
                "total_frames": sp.frame_count,
                "unique_label_count": len(lbls),
                "missing_core_labels": missing_core,
                "has_bdmn_hurtbox": has_hurtbox,
                "bdmn_frames": bdmn_frames,
                "aimain_frames": aimain_frames,
                "hitbox_frames": hitbox_frames,
                "unique_hitbox_marker_count": len(hitbox_names),
                "ckm_probe_markers": sorted(ckm_probes),
                "special_mc_instances": sorted(special_mcs),
                "rotated_skewed_collision_boxes": rotated_boxes,
                "action_clip_depth_placements": clip_depth_placements,
                "nested_clip_depth_placements": nested_clip_depth,
                "nested_multiframe_sprite_count": len(nested_multiframe_ids),
                "nested_rotated_skewed_placements": nested_rot_skew,
                "max_sprite_nesting_depth": max_depth,
                "pipeline_gaps": gaps,
                "ready_for_ffdec_extract_pipeline": (not ckm_probes and not any(s.startswith("sand") for s in special_mcs)),
            }
        )

    return {
        "schema_version": 1,
        "summary": {
            "audited_forms": len(forms_out),
            "forms_with_bdmn_hurtbox": sum(1 for x in forms_out if x["has_bdmn_hurtbox"]),
            "forms_with_missing_core_labels": sum(1 for x in forms_out if x["missing_core_labels"]),
            "forms_with_clip_depth_masks": sum(
                1 for x in forms_out if (x["action_clip_depth_placements"] + x["nested_clip_depth_placements"]) > 0
            ),
            "forms_with_ckm_probes": sum(1 for x in forms_out if x["ckm_probe_markers"]),
            "forms_with_rotated_collision_boxes": sum(1 for x in forms_out if x["rotated_skewed_collision_boxes"] > 0),
            "forms_ready_for_direct_ffdec_pipeline": sum(1 for x in forms_out if x["ready_for_ffdec_extract_pipeline"]),
        },
        "forms": forms_out,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Audit animation & collision extraction coverage across BVN 3.5 SWFs.")
    parser.add_argument("--imported", type=pathlib.Path, default=DEFAULT_IMPORTED)
    parser.add_argument("--generated", type=pathlib.Path, default=DEFAULT_GENERATED)
    parser.add_argument("--out-dir", type=pathlib.Path, default=DEFAULT_GENERATED / "catalog")
    args = parser.parse_args()

    cov = build_animation_coverage(args.imported, args.generated)
    args.out_dir.mkdir(parents=True, exist_ok=True)
    out_path = args.out_dir / "animation_coverage.json"
    out_path.write_text(json.dumps(cov, indent=2, ensure_ascii=False, sort_keys=True) + "\n", encoding="utf-8")

    s = cov["summary"]
    print(
        f"Animation coverage audit OK: {s['audited_forms']} forms, "
        f"{s['forms_with_clip_depth_masks']} with masks, "
        f"{s['forms_with_ckm_probes']} with *ckm probes, "
        f"{s['forms_ready_for_direct_ffdec_pipeline']}/{s['audited_forms']} pipeline-ready."
    )


if __name__ == "__main__":
    main()
