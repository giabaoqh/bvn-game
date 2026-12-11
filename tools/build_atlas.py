"""Deterministic Pillow-based sprite atlas builder with trimming and deduplication."""

from __future__ import annotations

import argparse
import concurrent.futures
import hashlib
import json
import os
import pathlib
import statistics
import sys
from PIL import Image

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))


def _decode_trim_frame(
    png_path: pathlib.Path,
) -> tuple[bool, tuple[int, int, int, int] | None, Image.Image | None, str | None]:
    """Decode, trim transparent borders, and hash a single exported sprite frame."""
    if not png_path.is_file():
        return False, None, None, None
    with Image.open(png_path) as raw_im:
        rgba = raw_im if raw_im.mode == "RGBA" else raw_im.convert("RGBA")
        bbox = rgba.getbbox()
        if bbox is None:
            return True, None, None, None
        trimmed = rgba.crop(bbox)
        tw, th = trimmed.size
        h = hashlib.sha256(f"{tw}x{th}:".encode("ascii") + trimmed.tobytes()).hexdigest()
        return True, bbox, trimmed, h


def _decode_frames_parallel(
    frame_paths: list[pathlib.Path],
) -> list[tuple[bool, tuple[int, int, int, int] | None, Image.Image | None, str | None]]:
    if len(frame_paths) < 16:
        return [_decode_trim_frame(p) for p in frame_paths]
    workers = max(2, min(8, os.cpu_count() or 4))
    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
        return list(pool.map(_decode_trim_frame, frame_paths))


def estimate_canvas_origin(
    raw_dir: pathlib.Path,
    frame_visual_bounds: dict[str, dict],
    frame_ids: list[int],
) -> tuple[int, int]:
    """Estimate the Flash (0, 0) origin in FFDec's fixed-size sprite canvas."""
    ox_samples: list[int] = []
    oy_samples: list[int] = []

    for f1 in frame_ids:
        vb = frame_visual_bounds.get(str(f1))
        png_path = raw_dir / f"{f1}.png"
        if not vb or not png_path.is_file():
            continue
        with Image.open(png_path) as im:
            bbox = im.getbbox()
        if not bbox:
            continue
        bw = bbox[2] - bbox[0]
        bh = bbox[3] - bbox[1]
        if abs(bw - vb["w"]) <= 6 and abs(bh - vb["h"]) <= 6:
            ox_samples.append(bbox[0] - vb["x"])
            oy_samples.append(bbox[1] - vb["y"])
        if len(ox_samples) >= 30:
            break

    if ox_samples:
        return int(statistics.median(ox_samples)), int(statistics.median(oy_samples))

    # Fallback: use first non-empty frame
    for f1 in frame_ids:
        vb = frame_visual_bounds.get(str(f1))
        png_path = raw_dir / f"{f1}.png"
        if vb and png_path.is_file():
            with Image.open(png_path) as im:
                bbox = im.getbbox()
            if bbox:
                return bbox[0] - vb["x"], bbox[1] - vb["y"]
    return 0, 0


def estimate_sprite_canvas_origin(
    raw_dir: pathlib.Path,
    union_visual: dict | None,
    frame_visual_bounds: dict[str, dict],
    frame_ids: list[int],
) -> tuple[int, int]:
    """Estimate (origin_x, origin_y) for exported sub-sprite PNG canvases."""
    # First check FFDec union canvas alignment (FFDec pads sprite exports to ceil(union) bounds)
    if union_visual:
        for f1 in frame_ids:
            p = raw_dir / f"{f1}.png"
            if p.is_file():
                with Image.open(p) as im:
                    cw, ch = im.size
                if abs(cw - union_visual["w"]) <= 4 and abs(ch - union_visual["h"]) <= 4:
                    return -int(union_visual["x"]), -int(union_visual["y"])
                break
    return estimate_canvas_origin(raw_dir, frame_visual_bounds, frame_ids)


def _pack_sprite_collection_doc(
    sprites_spec: list[dict],
    sprites_root: pathlib.Path,
    out_dir: pathlib.Path,
    page_prefix: str,
    character_id: str,
    max_size: int = 2048,
    padding: int = 2,
) -> tuple[dict, dict]:
    """Pack multiple sub-sprites into shared atlas page(s) and return `(doc, report)`."""
    unique_by_hash: dict[str, dict] = {}
    packed_sprites: dict[str, dict] = {}
    missing_frames: list[str] = []

    for sp in sprites_spec:
        key = str(sp["key"])
        sid = int(sp["sprite_id"])
        total = int(sp["total_frames"])
        raw_dir = sprites_root / f"DefineSprite_{sid}"
        if not raw_dir.is_dir():
            # Fallback if FFDec appended symbol suffix
            candidates = sorted(sprites_root.glob(f"DefineSprite_{sid}_*"))
            if candidates:
                raw_dir = candidates[0]

        frame_ids = list(range(1, total + 1))
        ox, oy = estimate_sprite_canvas_origin(
            raw_dir,
            sp.get("union_visual_bounds"),
            sp.get("frame_visual_bounds", {}),
            frame_ids,
        )
        frames_out: dict[str, dict] = {}
        frame_paths = [raw_dir / f"{f1}.png" for f1 in frame_ids]
        decoded_frames = _decode_frames_parallel(frame_paths)
        for f1, (exists, bbox, trimmed, h) in zip(frame_ids, decoded_frames):
            if not exists:
                missing_frames.append(f"DefineSprite_{sid}/{f1}.png")
                continue
            if bbox is None or trimmed is None or h is None:
                frames_out[str(f1)] = {
                    "empty": True,
                    "page": None,
                    "x": 0,
                    "y": 0,
                    "w": 0,
                    "h": 0,
                    "pivot_x": 0,
                    "pivot_y": 0,
                    "offset_x": 0,
                    "offset_y": 0,
                    "hash": None,
                }
                continue
            tw, th = trimmed.size
            if h not in unique_by_hash:
                unique_by_hash[h] = {"hash": h, "image": trimmed}
            frames_out[str(f1)] = {
                "empty": False,
                "hash": h,
                "w": tw,
                "h": th,
                "pivot_x": ox - bbox[0],
                "pivot_y": oy - bbox[1],
                "offset_x": bbox[0] - ox,
                "offset_y": bbox[1] - oy,
            }
        packed_sprites[key] = {
            "sprite_id": sid,
            "total_frames": total,
            "canvas_origin": {"x": ox, "y": oy},
            "frames": frames_out,
        }

    pages, placements = pack_sprites_shelf(
        list(unique_by_hash.values()), max_size=max_size, padding=padding
    )
    page_files: list[dict] = []
    for idx, page_im in enumerate(pages):
        fname = f"{page_prefix}_{idx}.png"
        out_png = out_dir / fname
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

    for sp_rec in packed_sprites.values():
        for entry in sp_rec["frames"].values():
            if entry.get("empty"):
                continue
            pl = placements[entry["hash"]]
            entry["page"] = pl["page"]
            entry["x"] = pl["x"]
            entry["y"] = pl["y"]

    doc = {
        "character_id": character_id,
        "max_page_size": max_size,
        "padding": padding,
        "pages": page_files,
        "sprites": packed_sprites,
        "missing_frames": missing_frames,
    }
    report = {
        "unique_sprites": len(unique_by_hash),
        "pages": len(page_files),
        "missing_frames": missing_frames,
    }
    return doc, report


def _pack_sprite_collection(
    sprites_spec: list[dict],
    sprites_root: pathlib.Path,
    out_dir: pathlib.Path,
    out_json_name: str,
    page_prefix: str,
    character_id: str,
    max_size: int = 2048,
    padding: int = 2,
) -> dict:
    doc, report = _pack_sprite_collection_doc(
        sprites_spec,
        sprites_root,
        out_dir,
        page_prefix,
        character_id,
        max_size=max_size,
        padding=padding,
    )
    (out_dir / out_json_name).write_text(
        json.dumps(doc, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    return report


def pack_sprites_shelf(
    unique_items: list[dict],
    max_size: int = 2048,
    padding: int = 2,
) -> tuple[list[Image.Image], dict[str, dict]]:
    """Deterministically pack unique RGBA sprites into one or more atlas pages."""
    sorted_items = sorted(
        unique_items,
        key=lambda it: (-it["image"].height, -it["image"].width, it["hash"]),
    )

    pages: list[dict] = []
    tall_pages: list[dict] = []
    placements: dict[str, dict] = {}

    def new_page(min_w: int = max_size, min_h: int = max_size) -> dict:
        pw = max(max_size, min_w)
        ph = max(max_size, min_h)
        page = {
            "index": len(pages),
            "canvas": Image.new("RGBA", (pw, ph), (0, 0, 0, 0)),
            "max_w": pw,
            "max_h": ph,
            "x": padding,
            "y": padding,
            "shelf_h": 0,
            "used_w": 0,
            "used_h": 0,
        }
        pages.append(page)
        return page

    hard_gpu_cap = max(max_size, 8192)
    cur: dict | None = None
    for item in sorted_items:
        im: Image.Image = item["image"]
        w, h = im.size
        req_w = w + 2 * padding
        req_h = h + 2 * padding
        if req_w > hard_gpu_cap or req_h > hard_gpu_cap:
            raise ValueError(
                f"Sprite {item['hash']} ({w}x{h}) exceeds max GPU atlas limit {hard_gpu_cap}"
            )
        if req_w <= max_size and req_h > max_size:
            # Share narrow tall pages (`h > max_size`) side-by-side up to `max_size` width
            chosen: dict | None = None
            for tp in tall_pages:
                if req_h <= tp["max_h"] and tp["x"] + w + padding <= tp["max_w"]:
                    chosen = tp
                    break
            if chosen is None:
                chosen = new_page(min_w=max_size, min_h=req_h)
                tall_pages.append(chosen)
            chosen["canvas"].paste(im, (chosen["x"], padding))
            placements[item["hash"]] = {
                "page": chosen["index"],
                "x": chosen["x"],
                "y": padding,
                "w": w,
                "h": h,
            }
            chosen["used_w"] = max(chosen["used_w"], chosen["x"] + w + padding)
            chosen["used_h"] = max(chosen["used_h"], req_h)
            chosen["x"] += w + padding
            continue
        if req_w > max_size:
            dedicated = {
                "index": len(pages),
                "canvas": Image.new("RGBA", (req_w, req_h), (0, 0, 0, 0)),
                "max_w": req_w,
                "max_h": req_h,
                "x": padding,
                "y": padding,
                "shelf_h": h,
                "used_w": req_w,
                "used_h": req_h,
            }
            pages.append(dedicated)
            dedicated["canvas"].paste(im, (padding, padding))
            placements[item["hash"]] = {
                "page": dedicated["index"],
                "x": padding,
                "y": padding,
                "w": w,
                "h": h,
            }
            continue
        else:
            if cur is None:
                cur = new_page()
            if cur["x"] + w + padding > cur["max_w"]:
                cur["x"] = padding
                cur["y"] += cur["shelf_h"] + padding
                cur["shelf_h"] = 0

            if cur["y"] + h + padding > cur["max_h"]:
                cur = new_page()

        cur["canvas"].paste(im, (cur["x"], cur["y"]))
        placements[item["hash"]] = {
            "page": cur["index"],
            "x": cur["x"],
            "y": cur["y"],
            "w": w,
            "h": h,
        }
        cur["used_w"] = max(cur["used_w"], cur["x"] + w + padding)
        cur["used_h"] = max(cur["used_h"], cur["y"] + h + padding)
        cur["x"] += w + padding
        cur["shelf_h"] = max(cur["shelf_h"], h)

    final_pages: list[Image.Image] = []
    for p in pages:
        cw = max(1, p["used_w"])
        ch = max(1, p["used_h"])
        final_pages.append(p["canvas"].crop((0, 0, cw, ch)))
    return final_pages, placements


def _pack_timeline_atlas_doc(
    character_id: str,
    raw_dir: pathlib.Path,
    total_frames: int,
    frame_visual_bounds: dict[str, dict],
    char_dir: pathlib.Path,
    page_prefix: str = "atlas",
    max_size: int = 2048,
    padding: int = 2,
) -> tuple[dict, dict]:
    """Trim, deduplicate, and pack a character/stance timeline into PNG page(s)."""
    frame_ids = list(range(1, total_frames + 1))
    origin_x, origin_y = estimate_canvas_origin(
        raw_dir, frame_visual_bounds, frame_ids
    )

    unique_by_hash: dict[str, dict] = {}
    frame_entries: dict[str, dict] = {}
    missing_frames: list[int] = []
    empty_frames: list[int] = []

    frame_paths = [raw_dir / f"{f1}.png" for f1 in frame_ids]
    decoded_frames = _decode_frames_parallel(frame_paths)
    for f1, (exists, bbox, trimmed, content_hash) in zip(frame_ids, decoded_frames):
        if not exists:
            missing_frames.append(f1)
            continue
        if bbox is None or trimmed is None or content_hash is None:
            empty_frames.append(f1)
            frame_entries[str(f1)] = {
                "empty": True,
                "page": None,
                "x": 0,
                "y": 0,
                "w": 0,
                "h": 0,
                "pivot_x": 0,
                "pivot_y": 0,
                "offset_x": 0,
                "offset_y": 0,
                "hash": None,
            }
            continue

        tw, th = trimmed.size
        if content_hash not in unique_by_hash:
            unique_by_hash[content_hash] = {
                "hash": content_hash,
                "image": trimmed,
            }

        pivot_x = origin_x - bbox[0]
        pivot_y = origin_y - bbox[1]
        frame_entries[str(f1)] = {
            "empty": False,
            "hash": content_hash,
            "w": tw,
            "h": th,
            "pivot_x": pivot_x,
            "pivot_y": pivot_y,
            "offset_x": bbox[0] - origin_x,
            "offset_y": bbox[1] - origin_y,
        }

    pages, placements = pack_sprites_shelf(
        list(unique_by_hash.values()), max_size=max_size, padding=padding
    )

    page_files: list[dict] = []
    for idx, page_im in enumerate(pages):
        fname = f"{page_prefix}_{idx}.png"
        out_png = char_dir / fname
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

    for f_key, entry in frame_entries.items():
        if entry.get("empty"):
            continue
        pl = placements[entry["hash"]]
        entry["page"] = pl["page"]
        entry["x"] = pl["x"]
        entry["y"] = pl["y"]

    atlas_doc = {
        "character_id": character_id,
        "max_page_size": max_size,
        "padding": padding,
        "canvas_origin": {"x": origin_x, "y": origin_y},
        "pages": page_files,
        "frames": frame_entries,
    }
    report = {
        "character_id": character_id,
        "expected_frames": total_frames,
        "exported_frames": total_frames - len(missing_frames),
        "missing_frames": missing_frames,
        "empty_frames": empty_frames,
        "unique_sprites": len(unique_by_hash),
        "deduplicated_frames": (total_frames - len(missing_frames) - len(empty_frames))
        - len(unique_by_hash),
        "atlas_pages": len(page_files),
        "total_atlas_bytes": sum(p["size_bytes"] for p in page_files),
    }
    return atlas_doc, report


def build_character_atlas(
    char_dir: pathlib.Path,
    raw_dir: pathlib.Path,
    max_size: int = 2048,
    padding: int = 2,
) -> dict:
    """Trim, deduplicate, and pack all frames for a character."""
    anim_path = char_dir / "animations.json"
    char_path = char_dir / "character.json"
    anim_data = json.loads(anim_path.read_text(encoding="utf-8"))
    char_data = json.loads(char_path.read_text(encoding="utf-8"))

    atlas_doc, report = _pack_timeline_atlas_doc(
        char_data["id"],
        raw_dir,
        int(char_data["timeline_frames"]),
        anim_data.get("frame_visual_bounds", {}),
        char_dir,
        page_prefix="atlas",
        max_size=max_size,
        padding=padding,
    )
    (char_dir / "atlas.json").write_text(
        json.dumps(atlas_doc, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    (char_dir / "conversion_report.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2, sort_keys=True), encoding="utf-8"
    )
    return report


def _resolve_character_sprite_dirs(
    char_dir: pathlib.Path, char_data: dict
) -> tuple[pathlib.Path | None, pathlib.Path]:
    """Locate the FFDec raw sprite frame directory and shared sprites_root deterministically."""
    cid = char_data["id"]
    sid = int(char_data["sprite_id"])
    source_swf = char_data.get("source_swf", "fighter/ichigo.swf")
    import extract_animations

    io_paths = extract_animations.resolve_character_io_paths(
        cid, source_swf, sid, char_data.get("action_sprite_symbol")
    )
    raw = pathlib.Path(io_paths["raw_sprite_dir"])
    sprites_root = pathlib.Path(io_paths["sprites_root"])
    return (raw if raw.is_dir() else None), sprites_root


def build_single_character_bundle(
    char_dir: pathlib.Path,
    max_size: int = 2048,
    padding: int = 2,
) -> tuple[str, dict | None]:
    """Build main, projectile/attacker, and nested atlases for one generated character dir."""
    char_path = char_dir / "character.json"
    if not char_path.is_file():
        return char_dir.name, None
    char_data = json.loads(char_path.read_text(encoding="utf-8"))
    cid = char_data["id"]
    raw_dir, sprites_root = _resolve_character_sprite_dirs(char_dir, char_data)
    if raw_dir is None or not raw_dir.is_dir():
        return cid, None

    report = build_character_atlas(char_dir, raw_dir, max_size=max_size, padding=padding)

    proj_path = char_dir / "projectiles.json"
    if proj_path.is_file():
        proj_data = json.loads(proj_path.read_text(encoding="utf-8"))
        proj_specs = [
            {
                "key": p.get("atlas_key", p["id"]),
                "sprite_id": p["sprite_id"],
                "total_frames": p["total_frames"],
                "union_visual_bounds": p.get("union_visual_bounds"),
                "frame_visual_bounds": p.get("frame_visual_bounds", {}),
            }
            for p in proj_data.get("projectiles", []) + proj_data.get("attackers", [])
        ]
        proj_rep = _pack_sprite_collection(
            proj_specs,
            sprites_root,
            char_dir,
            "projectile_atlas.json",
            "projectile_atlas",
            cid,
            max_size=max_size,
            padding=padding,
        )
        report["projectile_atlas"] = proj_rep

    nested_path = char_dir / "nested_animations.json"
    if nested_path.is_file():
        nested_data = json.loads(nested_path.read_text(encoding="utf-8"))
        nested_specs = [
            {
                "key": str(c["sprite_id"]),
                "sprite_id": c["sprite_id"],
                "total_frames": c["total_frames"],
                "union_visual_bounds": c.get("union_visual_bounds"),
                "frame_visual_bounds": c.get("frame_visual_bounds", {}),
            }
            for c in nested_data.get("children", [])
        ]
        nested_rep = _pack_sprite_collection(
            nested_specs,
            sprites_root,
            char_dir,
            "nested_atlas.json",
            "nested_atlas",
            cid,
            max_size=max_size,
            padding=padding,
        )
        report["nested_atlas"] = nested_rep

    stances_path = char_dir / "internal_stances.json"
    if stances_path.is_file():
        st_doc = json.loads(stances_path.read_text(encoding="utf-8"))
        stance_reps: list[dict] = []
        for st in st_doc.get("stances", []):
            rf = int(st["root_frame"])
            st_sid = int(st["sprite_id"])
            st_raw = sprites_root / f"DefineSprite_{st_sid}"
            if not st_raw.is_dir():
                cands = sorted(sprites_root.glob(f"DefineSprite_{st_sid}_*"))
                if cands:
                    st_raw = cands[0]
            st_atlas, st_rep = _pack_timeline_atlas_doc(
                cid,
                st_raw,
                int(st["timeline_frames"]),
                st.get("frame_visual_bounds", {}),
                char_dir,
                page_prefix=f"stance_{rf}_atlas",
                max_size=max_size,
                padding=padding,
            )
            st["atlas"] = st_atlas
            st_proj = st.get("projectiles", {})
            st_pspecs = [
                {
                    "key": p.get("atlas_key", p["id"]),
                    "sprite_id": p["sprite_id"],
                    "total_frames": p["total_frames"],
                    "union_visual_bounds": p.get("union_visual_bounds"),
                    "frame_visual_bounds": p.get("frame_visual_bounds", {}),
                }
                for p in st_proj.get("projectiles", []) + st_proj.get("attackers", [])
            ]
            st_pdoc, st_prep = _pack_sprite_collection_doc(
                st_pspecs,
                sprites_root,
                char_dir,
                f"stance_{rf}_proj",
                cid,
                max_size=max_size,
                padding=padding,
            )
            st["projectile_atlas"] = st_pdoc
            st_rep["projectile_atlas"] = st_prep
            stance_reps.append({"root_frame": rf, "sprite_id": st_sid, **st_rep})
        stances_path.write_text(
            json.dumps(st_doc, ensure_ascii=False, indent=2, sort_keys=True), encoding="utf-8"
        )
        report["internal_stances"] = stance_reps

    (char_dir / "conversion_report.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2, sort_keys=True), encoding="utf-8"
    )
    return cid, report


def main() -> None:
    parser = argparse.ArgumentParser(description="Build deterministic sprite atlases.")
    parser.add_argument(
        "--generated",
        type=pathlib.Path,
        default=pathlib.Path("generated/characters"),
    )
    parser.add_argument("--max-size", type=int, default=2048)
    parser.add_argument("--padding", type=int, default=2)
    parser.add_argument(
        "--characters",
        default="",
        help="Comma-separated character IDs to pack (default: all directories under --generated).",
    )
    parser.add_argument(
        "--workers",
        type=int,
        default=2,
        help="Max concurrent atlas packing workers (default: 2).",
    )
    args = parser.parse_args()

    filter_ids = {c.strip() for c in args.characters.split(",") if c.strip()}
    char_dirs = [
        d
        for d in sorted(args.generated.iterdir())
        if d.is_dir() and (not filter_ids or d.name in filter_ids)
    ]

    worker_count = max(1, min(args.workers, len(char_dirs) or 1))
    if worker_count == 1:
        results = [
            build_single_character_bundle(d, max_size=args.max_size, padding=args.padding)
            for d in char_dirs
        ]
    else:
        with concurrent.futures.ThreadPoolExecutor(max_workers=worker_count) as pool:
            results = list(
                pool.map(
                    lambda d: build_single_character_bundle(
                        d, max_size=args.max_size, padding=args.padding
                    ),
                    char_dirs,
                )
            )

    for cid, report in results:
        if report is None:
            print(f"[{cid}] skipped (missing character metadata or raw sprites)")
        else:
            print(f"[{cid}] {json.dumps(report)}")


if __name__ == "__main__":
    main()
