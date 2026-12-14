"""Deterministic catalog auditor for BVN 3.5 maps/stages -> generated/catalog/stage_catalog.json."""

from __future__ import annotations

import argparse
import json
import pathlib
import sys

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import extract_stages
import swf_timeline

REPO_ROOT = TOOLS_DIR.parent
DEFAULT_MAP_XML = REPO_ROOT / "imported" / "assets" / "config" / "map.xml"
DEFAULT_GENERATED_STAGES = REPO_ROOT / "generated" / "stages"
DEFAULT_AUDIO_MANIFEST = REPO_ROOT / "generated" / "audio" / "manifest.json"
DEFAULT_CATALOG_OUT = REPO_ROOT / "generated" / "catalog" / "stage_catalog.json"


def _compute_floors_from_swf(doc: swf_timeline.SwfDocument, shift_y: float) -> list[dict]:
    places = list((doc.root.frames[0] if doc.root.frames else {}).values())
    by_name = {pl.name: pl for pl in places if pl.name}
    floor_pl = by_name.get("floor")
    if not floor_pl or floor_pl.character_id not in doc.sprites:
        return []
    floor_sprite = doc.sprites[floor_pl.character_id]
    frame0 = floor_sprite.frames[0] if floor_sprite.frames else {}
    floors: list[dict] = []
    for idx, child in enumerate(sorted(frame0.values(), key=lambda c: c.depth)):
        bounds = doc.shape_bounds.get(child.character_id)
        if bounds is None and child.character_id in doc.sprites:
            sp_c = doc.sprites[child.character_id]
            for sub in (sp_c.frames[0] if sp_c.frames else {}).values():
                if sub.character_id in doc.shape_bounds:
                    bounds = doc.shape_bounds[sub.character_id]
                    break
        if bounds is None:
            continue
        x0 = floor_pl.matrix.tx + child.matrix.tx + child.matrix.a * bounds.xmin
        x1 = floor_pl.matrix.tx + child.matrix.tx + child.matrix.a * bounds.xmax
        y_val = floor_pl.matrix.ty + child.matrix.ty + child.matrix.d * bounds.ymin + shift_y
        x_from = round(min(x0, x1), 2)
        x_to = round(max(x0, x1), 2)
        if x_to <= x_from:
            continue
        floors.append(
            {
                "id": child.name or f"floor_{idx}",
                "x_from": x_from,
                "x_to": x_to,
                "y": round(y_val, 2),
            }
        )
    floors.sort(key=lambda fl: (fl["y"], fl["x_from"], fl["id"]))
    return floors


def build_stage_catalog(
    map_xml_path: pathlib.Path = DEFAULT_MAP_XML,
    generated_stages_dir: pathlib.Path = DEFAULT_GENERATED_STAGES,
    audio_manifest_path: pathlib.Path = DEFAULT_AUDIO_MANIFEST,
) -> dict:
    imported_root = map_xml_path.parent.parent
    raw_entries = extract_stages.parse_map_xml(map_xml_path)
    audio_bgms: set[str] = set()
    if audio_manifest_path.is_file():
        adata = json.loads(audio_manifest_path.read_text(encoding="utf-8"))
        for b in adata.get("bgm", []):
            if b.get("exists") and b.get("url"):
                audio_bgms.add(b["url"])

    catalog_entries: list[dict] = []
    unlinked_swf_files: list[str] = []
    referenced_swfs: set[str] = set()

    for order_idx, item in enumerate(raw_entries):
        sid = item["id"]
        src_swf_rel = item["source_swf"]
        thumb_rel = item["preview_img"]
        bgm_rel = item["bgm"]
        thumb_exists = bool(thumb_rel and (imported_root / thumb_rel).is_file())
        bgm_exists = bool(bgm_rel and (bgm_rel in audio_bgms or (imported_root / bgm_rel).is_file()))

        if src_swf_rel is None:
            catalog_entries.append(
                {
                    "id": sid,
                    "original_name": item["name"],
                    "order": order_idx,
                    "kind": "random_selector",
                    "selection_eligibility": "random_selector",
                    "source_config": "imported/assets/config/map.xml",
                    "source_swf": None,
                    "thumbnail": thumb_rel,
                    "thumbnail_exists": thumb_exists,
                    "bgm": bgm_rel,
                    "bgm_exists": False,
                    "native_status": "selector_only",
                    "conversion_blockers": [],
                }
            )
            continue

        referenced_swfs.add(src_swf_rel)
        swf_path = imported_root / src_swf_rel
        doc = swf_timeline.SwfDocument.from_file(swf_path)
        places = list((doc.root.frames[0] if doc.root.frames else {}).values())
        by_name = {pl.name: pl for pl in places if pl.name}

        bottom_line = by_name["line_bottom"]
        player_bottom_line = by_name["line_player_bottom"]
        left_line = by_name["line_left"]
        right_line = by_name["line_right"]
        shift_y = round(600.0 - bottom_line.matrix.ty, 2)
        left = round(left_line.matrix.tx, 2)
        right = round(right_line.matrix.tx, 2)
        width = round(right - left, 2)
        bottom = round(bottom_line.matrix.ty + shift_y, 2)
        player_bottom = round(player_bottom_line.matrix.ty + shift_y, 2)
        p1_pl = by_name["p1"]
        p2_pl = by_name["p2"]
        p1_spawn = {"x": round(p1_pl.matrix.tx, 2), "y": round(p1_pl.matrix.ty + shift_y, 2)}
        p2_spawn = {"x": round(p2_pl.matrix.tx, 2), "y": round(p2_pl.matrix.ty + shift_y, 2)}
        floors = _compute_floors_from_swf(doc, shift_y)

        layer_specs = []
        bg_layers = []
        fg_layers = []
        max_layer_dim = 0
        for lname, z_order, parallax, pinned in (
            ("bg", -10, 3.0, True),
            ("map", 0, 1.0, False),
            ("floor", 1, 1.0, False),
            ("front", 10, 2.0, False),
            ("front_fix", 10, 1.0, False),
        ):
            pl = by_name.get(lname)
            if not pl:
                continue
            lb = extract_stages._layer_local_bounds(doc, pl.character_id)
            w = lb["w"] if lb else 0
            h = lb["h"] if lb else 0
            max_layer_dim = max(max_layer_dim, w, h)
            lrec = {
                "name": lname,
                "sprite_id": pl.character_id,
                "z_order": z_order,
                "parallax": parallax,
                "pinned_to_camera": pinned,
                "world_x": round(pl.matrix.tx + (lb["x"] if lb else 0), 2),
                "world_y": round(0.0 if pinned else (pl.matrix.ty + (lb["y"] if lb else 0) + shift_y), 2),
                "w": w,
                "h": h,
            }
            layer_specs.append(lrec)
            if z_order < 0:
                bg_layers.append(lname)
            elif z_order >= 10:
                fg_layers.append(lname)

        multi_frame_sprites = [
            cid for cid, sp in doc.sprites.items() if len(sp.frames) > 1
        ]
        map_pl = by_name.get("map")
        map_named_children = []
        if map_pl and map_pl.character_id in doc.sprites:
            msp = doc.sprites[map_pl.character_id]
            for ch in (msp.frames[0] if msp.frames else {}).values():
                if ch.name:
                    map_named_children.append(ch.name)

        has_front = bool(fg_layers)
        if len(floors) == 0 and not has_front and max_layer_dim <= 2044:
            batch = "A_static_no_floors"
        elif len(floors) >= 10 or max_layer_dim > 2044 or "fgmc" in map_named_children:
            batch = "C_dense_floors_or_wide_atlas"
        else:
            batch = "B_multi_floor_and_front"

        native_json = generated_stages_dir / sid / "stage.json"
        native_status = "native" if native_json.is_file() else "pending"

        catalog_entries.append(
            {
                "id": sid,
                "original_name": item["name"],
                "order": order_idx,
                "kind": "playable_stage",
                "selection_eligibility": "playable",
                "source_config": "imported/assets/config/map.xml",
                "source_swf": src_swf_rel,
                "source_swf_bytes": swf_path.stat().st_size,
                "thumbnail": thumb_rel,
                "thumbnail_exists": thumb_exists,
                "bgm": bgm_rel,
                "bgm_exists": bgm_exists,
                "root_sprite_id": map_pl.character_id if map_pl else None,
                "sprite_count": len(doc.sprites),
                "animated_layers": multi_frame_sprites,
                "background_layers": bg_layers,
                "foreground_layers": fg_layers,
                "layers": layer_specs,
                "map_named_children": sorted(set(map_named_children)),
                "bounds": {
                    "game_w": 800,
                    "game_h": 600,
                    "left": left,
                    "right": right,
                    "width": width,
                    "bottom": bottom,
                    "player_bottom": player_bottom,
                    "shift_y": shift_y,
                },
                "camera": {
                    "min_x": round(left + 400.0, 2) if width > 800.0 else round((left + right) * 0.5, 2),
                    "max_x": round(right - 400.0, 2) if width > 800.0 else round((left + right) * 0.5, 2),
                    "ground_player_bottom": player_bottom,
                },
                "floor_count": len(floors),
                "floors": floors,
                "p1_spawn": p1_spawn,
                "p2_spawn": p2_spawn,
                "max_layer_dim": max_layer_dim,
                "requires_4096_atlas_page": max_layer_dim > 2044,
                "complexity_batch": batch,
                "native_status": native_status,
                "conversion_blockers": [],
            }
        )

    map_dir = imported_root / "map"
    if map_dir.is_dir():
        for swf in sorted(map_dir.glob("*.swf")):
            rel = f"map/{swf.name}"
            if rel not in referenced_swfs:
                unlinked_swf_files.append(rel)

    playable = [e for e in catalog_entries if e["kind"] == "playable_stage"]
    selectors = [e for e in catalog_entries if e["kind"] == "random_selector"]
    return {
        "schema_version": 1,
        "source_config": "imported/assets/config/map.xml",
        "reconciliation_summary": {
            "map_xml_total_entries": len(raw_entries),
            "playable_stages": len(playable),
            "random_selectors": len(selectors),
            "mosou_stage_entries": 0,
            "unlinked_map_swfs": unlinked_swf_files,
            "native_playable_stages": sum(1 for e in playable if e["native_status"] == "native"),
            "pending_playable_stages": sum(1 for e in playable if e["native_status"] != "native"),
            "explanation": (
                "map.xml defines 20 total <map> elements: 19 playable arenas with SWF geometry + BGM, "
                "and 1 'random' UI selector entry (thumbnail only, no SWF)."
            ),
        },
        "stages": catalog_entries,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Audit map.xml + SWFs into stage_catalog.json.")
    parser.add_argument("--map-xml", type=pathlib.Path, default=DEFAULT_MAP_XML)
    parser.add_argument("--generated-stages", type=pathlib.Path, default=DEFAULT_GENERATED_STAGES)
    parser.add_argument("--audio-manifest", type=pathlib.Path, default=DEFAULT_AUDIO_MANIFEST)
    parser.add_argument("--out", type=pathlib.Path, default=DEFAULT_CATALOG_OUT)
    args = parser.parse_args()

    doc = build_stage_catalog(args.map_xml, args.generated_stages, args.audio_manifest)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(doc, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    rec = doc["reconciliation_summary"]
    print(
        f"Audited {rec['map_xml_total_entries']} map.xml entries -> "
        f"{rec['playable_stages']} playable stages ({rec['native_playable_stages']} native, "
        f"{rec['pending_playable_stages']} pending) + {rec['random_selectors']} selector(s). "
        f"Unlinked SWFs: {len(rec['unlinked_map_swfs'])}."
    )


if __name__ == "__main__":
    main()
