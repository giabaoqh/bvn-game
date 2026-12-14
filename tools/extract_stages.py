"""Extract native stage metadata, FloorVO platforms, layer atlases, and manifest from map.xml & stage SWFs."""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import re
import sys
import xml.etree.ElementTree as ET
from PIL import Image

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import build_atlas
import swf_timeline

GAME_WIDTH = 800
GAME_HEIGHT = 600

def parse_map_xml(map_xml_path: pathlib.Path) -> list[dict]:
    """Parse all `<map>` entries from `imported/assets/config/map.xml`."""
    text = map_xml_path.read_text(encoding="utf-8", errors="replace")
    cleaned = re.sub(r"<!--.*?-->", "", text, flags=re.DOTALL)
    root = ET.fromstring(cleaned)
    entries: list[dict] = []
    for node in root.findall("map"):
        mid = (node.get("id") or "").strip()
        if not mid:
            continue
        file_el = node.find("file")
        img_el = node.find("img")
        bgm_el = node.find("bgm")
        entries.append(
            {
                "id": mid,
                "name": (node.get("name") or mid).strip(),
                "source_swf": (file_el.get("url") if file_el is not None else None),
                "preview_img": (img_el.get("url") if img_el is not None else None),
                "bgm": (bgm_el.get("url") if bgm_el is not None else None),
                "has_swf_geometry": (pathlib.Path("generated/stages") / mid / "stage.json").is_file(),
            }
        )
    return entries


def discover_stage_sources(
    map_xml_path: pathlib.Path = pathlib.Path("imported/assets/config/map.xml"),
    imported_root: pathlib.Path = pathlib.Path("imported/assets"),
    exported_root: pathlib.Path = pathlib.Path("exported/map"),
) -> dict[str, dict]:
    """Discover all playable stage SWF/sprite sources from `map.xml`."""
    if not map_xml_path.is_file():
        return {
            "desert": {
                "swf_path": "imported/assets/map/desert.swf",
                "sprites_root": "exported/map/desert/sprites",
            },
            "shuangji": {
                "swf_path": "imported/assets/map/shuangji.swf",
                "sprites_root": "exported/map/shuangji/sprites",
            },
        }
    sources: dict[str, dict] = {}
    for entry in parse_map_xml(map_xml_path):
        swf_rel = entry.get("source_swf")
        if not swf_rel:
            continue
        sid = entry["id"]
        sources[sid] = {
            "swf_path": (imported_root / swf_rel).as_posix(),
            "sprites_root": (exported_root / sid / "sprites").as_posix(),
            "preview_img": entry.get("preview_img"),
        }
    return sources


SUPPORTED_STAGE_SOURCES: dict[str, dict] = discover_stage_sources()


def _layer_local_bounds(doc: swf_timeline.SwfDocument, sprite_id: int) -> dict | None:
    """Compute local shape bounds inside a 1-frame layer sprite (frame 0)."""
    sp = doc.sprites.get(sprite_id)
    if not sp or not sp.frames:
        return None
    vis: swf_timeline.Rect | None = None
    for ci in doc.collect_frame_instances(sprite_id, 0):
        r = ci["bounds"]
        vis = r if vis is None else vis.union(r)
    return vis.to_int_bounds() if vis else None


def extract_single_stage(
    stage_id: str,
    map_entry: dict,
    swf_path: pathlib.Path,
    sprites_root: pathlib.Path,
    out_dir: pathlib.Path,
    max_size: int = 2048,
    padding: int = 2,
) -> dict:
    """Normalize geometry identically to `MapMain.initlize()` and pack layer sprites."""
    doc = swf_timeline.SwfDocument.from_file(swf_path)
    root_frame = doc.root.frames[0]
    by_name: dict[str, swf_timeline.PlaceEntry] = {
        e.name: e for e in root_frame.values() if e.name
    }

    line_left = by_name.get("line_left")
    line_right = by_name.get("line_right")
    line_bottom = by_name.get("line_bottom")
    line_player_bottom = by_name.get("line_player_bottom")
    p1 = by_name.get("p1")
    p2 = by_name.get("p2")

    left = round(line_left.matrix.tx, 2) if line_left else 0.0
    right = round(line_right.matrix.tx, 2) if line_right else float(GAME_WIDTH)
    raw_bottom = line_bottom.matrix.ty if line_bottom else float(GAME_HEIGHT)
    raw_player_bottom = line_player_bottom.matrix.ty if line_player_bottom else (raw_bottom - 30.0)

    # `MapMain.initlize()`: shift_y = GAME_SIZE.y - bottom
    shift_y = float(GAME_HEIGHT) - raw_bottom
    bottom = round(raw_bottom + shift_y, 2)
    player_bottom = round(raw_player_bottom + shift_y, 2)

    p1_spawn = {
        "x": round(p1.matrix.tx, 2) if p1 else round((left + right) * 0.5 - 130.0, 2),
        "y": round(p1.matrix.ty + shift_y, 2) if p1 else player_bottom,
    }
    p2_spawn = {
        "x": round(p2.matrix.tx, 2) if p2 else round((left + right) * 0.5 + 130.0, 2),
        "y": round(p2.matrix.ty + shift_y, 2) if p2 else player_bottom,
    }

    # Extract `floor` sprite children identical to `MapMain.initFloor(shift_y)`
    floors: list[dict] = []
    floor_entry = by_name.get("floor")
    if floor_entry and floor_entry.character_id in doc.sprites:
        floor_sp = doc.sprites[floor_entry.character_id]
        fx = floor_entry.matrix.tx
        fy = floor_entry.matrix.ty
        if floor_sp.frames:
            for depth, ce in sorted(floor_sp.frames[0].items()):
                cb = _layer_local_bounds(doc, ce.character_id)
                if cb is None:
                    continue
                cw = cb["w"] * abs(ce.matrix.a)
                floors.append(
                    {
                        "id": ce.name or f"floor_{depth}",
                        "x_from": round(fx + ce.matrix.tx + cb["x"] * ce.matrix.a, 2),
                        "x_to": round(fx + ce.matrix.tx + cb["x"] * ce.matrix.a + cw, 2),
                        "y": round(fy + ce.matrix.ty + shift_y, 2),
                    }
                )
    floors.sort(key=lambda fl: (fl["y"], fl["x_from"], fl["id"]))

    # Extract visual `MapLayer` sprites (`MapMain.as:173-176`: `bg`, `map`, `front`, `front_fix`);
    # `floor` is hidden debug collision geometry and must NOT be painted visually.
    layer_specs = [
        ("bg", -10, 3.0, False),
        ("map", 0, 1.0, True),
        ("front", 10, 2.0, True),
        ("front_fix", 11, 1.0, True),
    ]
    unique_items: dict[str, dict] = {}
    layers_meta: list[dict] = []
    missing_layers: list[str] = []

    for lname, z_order, parallax, apply_shift in layer_specs:
        entry = by_name.get(lname)
        if not entry:
            continue
        sid = entry.character_id
        raw_png = sprites_root / f"DefineSprite_{sid}" / "1.png"
        if not raw_png.is_file():
            matches = sorted(sprites_root.glob(f"DefineSprite_{sid}_*/1.png"))
            raw_png = matches[0] if matches else raw_png
        if not raw_png.is_file():
            missing_layers.append(f"{lname} (DefineSprite_{sid})")
            continue

        local_b = _layer_local_bounds(doc, sid)
        with Image.open(raw_png) as raw_im:
            rgba = raw_im.convert("RGBA")
            w, h = rgba.size
            content_hash = hashlib.sha256(
                f"{w}x{h}:".encode("ascii") + rgba.tobytes()
            ).hexdigest()
            if content_hash not in unique_items:
                unique_items[content_hash] = {"hash": content_hash, "image": rgba}

        lx = local_b["x"] if local_b else 0
        ly = local_b["y"] if local_b else 0
        world_x = round(entry.matrix.tx + lx, 2)
        world_y = round(entry.matrix.ty + ly + (shift_y if apply_shift else 0.0), 2)
        layers_meta.append(
            {
                "name": lname,
                "sprite_id": sid,
                "z_order": z_order,
                "parallax": parallax,
                "pinned_to_camera": lname == "bg",
                "world_x": world_x,
                "world_y": world_y,
                "w": w,
                "h": h,
                "hash": content_hash,
            }
        )

    pages, placements = build_atlas.pack_sprites_shelf(
        list(unique_items.values()), max_size=max_size, padding=padding
    )

    # Stage atomically, validate, and promote without clobbering existing valid bundles
    import shutil
    import validate_native_assets

    staging_dir = out_dir.parent / ".staging" / stage_id
    if staging_dir.exists():
        shutil.rmtree(staging_dir)
    staging_dir.mkdir(parents=True, exist_ok=True)
    try:
        page_files: list[dict] = []
        for idx, page_im in enumerate(pages):
            fname = f"atlas_{idx}.png"
            out_png = staging_dir / fname
            page_im.save(out_png, format="PNG", optimize=False)
            page_files.append(
                {
                    "page": idx,
                    "file": fname,
                    "width": page_im.width,
                    "height": page_im.height,
                    "size_bytes": out_png.stat().st_size,
                }
            )

        thumb_rel = map_entry.get("preview_img")
        thumb_copied = False
        if thumb_rel:
            thumb_src = swf_path.parent.parent / thumb_rel
            if thumb_src.is_file():
                shutil.copyfile(thumb_src, staging_dir / "thumbnail.png")
                thumb_copied = True

        frames_out: dict[str, dict] = {}
        for lmeta in sorted(layers_meta, key=lambda x: (x["z_order"], x["name"])):
            pl = placements[lmeta["hash"]]
            frames_out[lmeta["name"]] = {
                "page": pl["page"],
                "x": pl["x"],
                "y": pl["y"],
                "w": pl["w"],
                "h": pl["h"],
                "hash": lmeta["hash"],
            }

        # Canonical gameplay fingerprint of stage bounds + FloorVOs
        gp_payload = json.dumps(
            {
                "id": stage_id,
                "left": left,
                "right": right,
                "bottom": bottom,
                "player_bottom": player_bottom,
                "p1_spawn": p1_spawn,
                "p2_spawn": p2_spawn,
                "floors": floors,
            },
            sort_keys=True,
            separators=(",", ":"),
        )
        fp = hashlib.sha256(gp_payload.encode("utf-8")).hexdigest()

        stage_doc = {
            "id": stage_id,
            "name": map_entry["name"],
            "source_swf": map_entry["source_swf"],
            "bgm": map_entry["bgm"],
            "thumbnail": "thumbnail.png" if thumb_copied else None,
            "game_size": {"w": GAME_WIDTH, "h": GAME_HEIGHT},
            "left": left,
            "right": right,
            "width": round(right - left, 2),
            "bottom": bottom,
            "player_bottom": player_bottom,
            "shift_y": round(shift_y, 2),
            "p1_spawn": p1_spawn,
            "p2_spawn": p2_spawn,
            "gameplay_fingerprint_sha256": fp,
        }
        floors_doc = {
            "stage_id": stage_id,
            "player_bottom": player_bottom,
            "floors": floors,
        }
        layers_doc = {
            "stage_id": stage_id,
            "layers": layers_meta,
        }
        atlas_doc = {
            "stage_id": stage_id,
            "max_page_size": max_size,
            "padding": padding,
            "pages": page_files,
            "frames": frames_out,
        }
        report = {
            "stage_id": stage_id,
            "layers_count": len(layers_meta),
            "floors_count": len(floors),
            "missing_layers": missing_layers,
            "atlas_pages": len(page_files),
            "total_atlas_bytes": sum(p["size_bytes"] for p in page_files),
            "thumbnail_bundled": thumb_copied,
        }
        if missing_layers:
            raise ValueError(f"stage '{stage_id}' missing exported layer sprites: {missing_layers}")

        (staging_dir / "stage.json").write_text(
            json.dumps(stage_doc, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )
        (staging_dir / "floors.json").write_text(
            json.dumps(floors_doc, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )
        (staging_dir / "layers.json").write_text(
            json.dumps(layers_doc, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )
        (staging_dir / "atlas.json").write_text(
            json.dumps(atlas_doc, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )
        (staging_dir / "conversion_report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )

        val_errs = validate_native_assets.validate_stage_dir(staging_dir)
        if val_errs:
            raise ValueError(f"staging validation failed for '{stage_id}': {val_errs}")

        out_dir.parent.mkdir(parents=True, exist_ok=True)
        backup_dir = out_dir.with_name(f".backup_{out_dir.name}")
        if backup_dir.exists():
            shutil.rmtree(backup_dir)
        if out_dir.exists():
            out_dir.rename(backup_dir)
        try:
            staging_dir.rename(out_dir)
        except Exception:
            if backup_dir.exists() and not out_dir.exists():
                backup_dir.rename(out_dir)
            raise
        if backup_dir.exists():
            shutil.rmtree(backup_dir)
    finally:
        if staging_dir.exists():
            shutil.rmtree(staging_dir, ignore_errors=True)
        staging_root = out_dir.parent / ".staging"
        if staging_root.is_dir() and not any(staging_root.iterdir()):
            staging_root.rmdir()
    return report


def extract_all_stages(
    map_xml: pathlib.Path,
    out_root: pathlib.Path,
    stages: list[str] | None = None,
    max_size: int = 2048,
    padding: int = 2,
    dry_run: bool = False,
) -> dict:
    """Build `generated/stages/manifest.json` and convert catalog playable stage SWF bundles."""
    sources = discover_stage_sources(map_xml, map_xml.parent.parent)
    entries = parse_map_xml(map_xml)
    by_id = {e["id"]: e for e in entries}

    target_ids = stages or list(sources.keys())
    unknown = [s for s in target_ids if s not in sources]
    if unknown:
        raise ValueError(
            f"Unsupported stage IDs {unknown}; catalog playable stages: {list(sources.keys())}"
        )

    out_root.mkdir(parents=True, exist_ok=True)
    reports = {}
    if dry_run:
        for sid in target_ids:
            src = sources[sid]
            sprites_dir = pathlib.Path(src["sprites_root"])
            reports[sid] = {
                "stage_id": sid,
                "dry_run": True,
                "swf_exists": pathlib.Path(src["swf_path"]).is_file(),
                "sprites_exported": sprites_dir.is_dir() and any(sprites_dir.glob("DefineSprite_*")),
            }
        return {"manifest_count": len(entries), "dry_run": True, "reports": reports}

    for sid in target_ids:
        src = sources[sid]
        reports[sid] = extract_single_stage(
            stage_id=sid,
            map_entry=by_id[sid],
            swf_path=pathlib.Path(src["swf_path"]),
            sprites_root=pathlib.Path(src["sprites_root"]),
            out_dir=out_root / sid,
            max_size=max_size,
            padding=padding,
        )
        print(f"[stage:{sid}] {json.dumps(reports[sid], sort_keys=True)}")

    for e in entries:
        e["has_swf_geometry"] = (out_root / e["id"] / "stage.json").is_file()
    manifest = {
        "version": 1,
        "stages": entries,
    }
    (out_root / "manifest.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    return {"manifest_count": len(entries), "reports": reports}


def main() -> None:
    parser = argparse.ArgumentParser(description="Extract BVN native stage bundles & manifest.")
    parser.add_argument(
        "--map-xml",
        type=pathlib.Path,
        default=pathlib.Path("imported/assets/config/map.xml"),
    )
    parser.add_argument(
        "--out",
        type=pathlib.Path,
        default=pathlib.Path("generated/stages"),
    )
    parser.add_argument("--stage", default="", help="Single stage ID to convert.")
    parser.add_argument(
        "--stages",
        default="",
        help="Comma-separated stage IDs to build (default: all playable stages).",
    )
    parser.add_argument("--all", action="store_true", help="Convert all playable stages from map.xml.")
    parser.add_argument("--dry-run", action="store_true", help="Inspect sources without writing outputs.")
    parser.add_argument("--max-size", type=int, default=2048)
    parser.add_argument("--padding", type=int, default=2)
    args = parser.parse_args()
    selected = [s.strip() for s in args.stages.split(",") if s.strip()]
    if args.stage.strip():
        selected.append(args.stage.strip())
    target_list = None if (args.all or not selected) else selected
    extract_all_stages(
        args.map_xml,
        args.out,
        stages=target_list,
        max_size=args.max_size,
        padding=args.padding,
        dry_run=args.dry_run,
    )


if __name__ == "__main__":
    main()
