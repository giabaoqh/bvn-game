"""Catalog-driven native assist conversion (Phase 6B-2.1).

Sources are discovered from `imported/assets/config/assist.xml` (never a hardcoded ID list):
each `<fighter>` entry's SWF is decoded, its `main_mc` root sprite located through the SWF
SymbolClass table, and gameplay data (`defineAction` HitVOs, per-frame `$assisterCtrler` calls)
read from AVM2 bytecode with the bounded symbolic reader in `assist_abc.py`.

Every frame call is classified as:
- gameplay   : implemented by the native simulation (`step_assists`),
- presentation: visual/audio only in the original (`FighterEffectCtrl.shine/shadow/dash/walk`),
- ignored    : provably no-op for an `Assister` (main_mc `MovieClip.stop()`, pure getters),
- unsupported: anything else (child attackers, conditionals, buffs not ported, ...).

Only assists with zero unsupported calls are convertible. Bundles are written to a staging
directory, validated, and atomically promoted; an existing valid bundle is never clobbered
by a failed build.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import re
import shutil
import subprocess
import sys
import xml.etree.ElementTree as ET

from PIL import Image

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import assist_abc
import build_atlas
import export_swf
import extract_animations
import swf_timeline

ASSIST_PIPELINE_VERSION = "6B-2.2b"

CTRLER = "this.$assisterCtrler"
EFFECT = "this.$assisterCtrler.effect"
OWNER = f"{CTRLER}.getOwner()"
OWNER_BUFF = f"{OWNER}.getBuffCtrl()"

# (receiver, method) -> native class. Gameplay entries must have a matching arm in
# `MatchSimState::step_assists` (src/simulation/mod.rs, `ASSIST_GAMEPLAY_METHODS`).
GAMEPLAY_CALLS: dict[tuple[str, str], str] = {
    (CTRLER, "move"): "AssisiterCtrler.move -> setVelocity(x*direct, y)",
    (CTRLER, "damping"): "AssisiterCtrler.damping -> setDamping(x, y)",
    (CTRLER, "moveToTarget"): "AssisiterCtrler.moveToTarget(x, y, setDirect=true)",
    (CTRLER, "setDirectToTarget"): "AssisiterCtrler.setDirectToTarget() -> facing toward target",
    (CTRLER, "setApplyG"): "AssisiterCtrler.setApplyG -> isApplyG",
    (CTRLER, "gotoAndPlay"): "AssisiterCtrler.gotoAndPlay(target) -> jump frame/label",
    (CTRLER, "setHitTarget"): "AssisiterCtrler.setHitTarget(checker, action) -> sensor jump",
    (CTRLER, "justHit"): "AssisiterCtrler.justHit(hit_id, action, check_def)",
    (CTRLER, "endAct"): "AssisiterCtrler.endAct -> isAttacking=false",
    (CTRLER, "finish"): "AssisiterCtrler.finish -> removeSelf",
    (CTRLER, "removeSelf"): "AssisiterCtrler.removeSelf",
    (CTRLER, "addAttacker"): "AssisiterCtrler.addAttacker(mcName, params) -> spawn child attacker",
    (CTRLER, "fire"): "AssisiterCtrler.fire(mcName, params) -> fire child bullet",
    (EFFECT, "bisha"): "FighterEffectCtrl.bisha -> EffectCtrl.bisha (freeze others)",
    (EFFECT, "endBisha"): "FighterEffectCtrl.endBisha",
    (EFFECT, "slowDown"): "FighterEffectCtrl.slowDown(s) -> EffectCtrl.slowDown(1.5, s*1000)",
    (OWNER, "addHp"): "BaseGameSprite.addHp(amount) on owner",
    (OWNER_BUFF, "attackUp"): "FighterBuffCtrl.attackUp(rate, seconds) on owner",
    (OWNER_BUFF, "defenseUp"): "FighterBuffCtrl.defenseUp(rate, seconds) on owner",
    (OWNER_BUFF, "speedUp"): "FighterBuffCtrl.speedUp(rate, seconds) on owner",
}
PRESENTATION_CALLS: dict[tuple[str, str], str] = {
    (EFFECT, "shine"): "EffectCtrl.shine (screen flash)",
    (EFFECT, "shadow"): "EffectCtrl.startShadow (afterimage)",
    (EFFECT, "endShadow"): "EffectCtrl.endShadow",
    (EFFECT, "dash"): "EffectCtrl.doEffectById('dash')",
    (EFFECT, "walk"): "SoundCtrl step sound / ghost_step effect",
}
# Calls that are provably no-ops for gameplay and are dropped from the bundle.
IGNORED_CALLS: dict[tuple[str, str], str] = {
    ("this", "stop"): "main_mc MovieClip.stop(): Assister drives frames via gotoAndStop/nextFrame",
    (CTRLER, "getOwner"): "pure getter (receiver of a later call)",
    (f"{CTRLER}.getOwner()", "getBuffCtrl"): "pure getter (receiver of a later call)",
    ("global", "set:judge"): "gaara.swf frame44 write-only dynamic MovieClip flag (unread in gaara/main SWFs)",
}
NATIVE_EVENT_METHODS = sorted({m for (_, m) in GAMEPLAY_CALLS} | {m for (_, m) in PRESENTATION_CALLS})


# --------------------------------------------------------------------------- catalog


def parse_assist_xml(assist_xml_path: pathlib.Path) -> list[dict]:
    """Parse `<fighter>` entries from `assist.xml` in original selection order."""
    text = assist_xml_path.read_text(encoding="utf-8", errors="replace")
    cleaned = re.sub(r"<!--.*?-->", "", text, flags=re.DOTALL)
    root = ET.fromstring(cleaned)
    entries: list[dict] = []
    for node in root.findall("fighter"):
        aid = (node.get("id") or "").strip()
        if not aid:
            continue
        file_el = node.find("file")
        face_el = node.find("face")
        faces = dict(face_el.attrib) if face_el is not None else {}
        entries.append(
            {
                "id": aid,
                "name": (node.get("name") or aid).strip(),
                "comic_type": int(node.get("comic_type", "0")),
                "source_swf": (file_el.get("url") if file_el is not None else None),
                "portrait_path": (
                    f"imported/assets/{faces['url']}" if faces.get("url") else None
                ),
                "faces": faces,
                "has_swf_bundle": False,
            }
        )
    return entries


def is_random_selector(entry: dict) -> bool:
    """`random*` entries carry no SWF and are UI selectors, not playable assists."""
    return entry.get("source_swf") is None or entry["id"].startswith("random")


def resolve_assist_source(entry: dict, imported_assets: pathlib.Path, exported_root: pathlib.Path) -> dict:
    swf_path = imported_assets / entry["source_swf"]
    doc = swf_timeline.SwfDocument.from_file(swf_path)
    roots = sorted(cid for cid, sym in doc.symbols.items() if sym == "main_mc" and cid in doc.sprites)
    if len(roots) != 1:
        raise ValueError(f"assist {entry['id']}: expected exactly one main_mc sprite, got {roots}")
    sid = roots[0]
    adir = exported_root / entry["id"]
    return {
        "swf_path": swf_path,
        "sprite_id": sid,
        "frame_count": len(doc.sprites[sid].frames),
        "sprites_root": adir / "sprites",
        "sounds_dir": adir / "sounds",
        "scripts_export_dir": adir / "scripts",
        "scripts_root": adir / "scripts" / "scripts",
    }


# --------------------------------------------------------------------------- gameplay decode


def _fmt_arg(v: object) -> str:
    if isinstance(v, bool):
        return "true" if v else "false"
    if v is None:
        return "null"
    if isinstance(v, (int, str)):
        return str(v)
    if isinstance(v, float):
        return repr(v)
    return json.dumps(v, sort_keys=True, ensure_ascii=False)


def analyze_assist_gameplay(swf_path: pathlib.Path) -> dict:
    """Decode skills and classified timeline events from the `main_mc` class bytecode."""
    res = assist_abc.analyze_main_class(swf_path, "main_mc")
    skills: list[dict] = []
    unsupported: list[dict] = []
    for hname, h in sorted(res["helpers"].items()):
        for u in h["unsupported"]:
            unsupported.append({"where": f"method:{hname}", **u})
        for c in h["calls"]:
            if c["method"] == "defineAction" and c["receiver"] == CTRLER:
                args = c["args"]
                if len(args) == 2 and isinstance(args[0], str) and isinstance(args[1], dict):
                    skills.append({"id": args[0], **args[1]})
                else:
                    unsupported.append({"where": f"method:{hname}", "kind": "defineAction_args", "args": args})
    events: list[dict] = []
    presentation: set[str] = set()
    gameplay: set[str] = set()
    for frame, fd in sorted(res["frames"].items()):
        for u in fd["unsupported"]:
            unsupported.append({"where": f"frame:{frame}", **u})
        for c in fd["calls"]:
            key = (c["receiver"], c["method"])
            if key in IGNORED_CALLS:
                continue
            if key in GAMEPLAY_CALLS:
                gameplay.add(c["method"])
            elif key in PRESENTATION_CALLS:
                presentation.add(c["method"])
            else:
                unsupported.append(
                    {"where": f"frame:{frame}", "kind": "unsupported_call", "receiver": c["receiver"], "method": c["method"]}
                )
                continue
            events.append({"frame": frame, "method": c["method"], "args": [_fmt_arg(a) for a in c["args"]]})
    return {
        "skills": skills,
        "timeline_events": events,
        "gameplay_methods": sorted(gameplay),
        "presentation_methods": sorted(presentation),
        "unsupported": unsupported,
    }


def classify_blockers(unsupported: list[dict]) -> list[str]:
    """Human-readable, deduplicated blocker categories for the dependency plan."""
    out: set[str] = set()
    for u in unsupported:
        k = u.get("kind")
        if k == "unsupported_call":
            out.add(f"api:{u['method']}")
        elif k == "unsupported_conditional":
            out.add("conditional_runtime_branch")
        else:
            out.add(f"decode:{k}")
    return sorted(out)


# --------------------------------------------------------------------------- FFDec exports


def _assist_child_targets(timeline_events: list[dict]) -> tuple[tuple[str, ...], dict[str, dict]]:
    """Extract unique `fire` projectile names and `addAttacker` spawn configs from assist events."""
    fire_names = tuple(
        dict.fromkeys(
            ev["args"][0]
            for ev in timeline_events
            if ev.get("method") == "fire" and ev.get("args")
        )
    )
    attacker_configs: dict[str, dict] = {}
    for ev in timeline_events:
        if ev.get("method") != "addAttacker" or not ev.get("args"):
            continue
        aname = ev["args"][0]
        cfg = extract_animations.parse_add_attacker_cfg(ev["args"])
        if aname not in attacker_configs or (
            len(ev["args"]) >= 2 and str(ev["args"][1]).startswith("{")
        ):
            attacker_configs[aname] = cfg
    return fire_names, attacker_configs


def _assist_scripts_by_symbol(
    doc: swf_timeline.SwfDocument, scripts_root: pathlib.Path
) -> dict[int, pathlib.Path]:
    """Map SWF `DefineSprite` IDs to FFDec-exported `.as` scripts when present."""
    by_sid: dict[int, pathlib.Path] = {}
    if not scripts_root.is_dir():
        return by_sid
    for cid, sym in doc.symbols.items():
        if cid not in doc.sprites or sym == "main_mc":
            continue
        rel = pathlib.Path(*sym.split(".")).with_suffix(".as")
        cand = scripts_root / rel
        if cand.is_file():
            by_sid[cid] = cand
    return by_sid


def ensure_ffdec_exports(src: dict, sprite_dir_name: str, ffdec: str = "ffdec") -> None:
    """Export root sprite frames, child projectile/attacker sprites, scripts, and sounds."""
    sprite_dir = src["sprites_root"] / sprite_dir_name
    if not sprite_dir.is_dir():
        cmd = export_swf.build_command(ffdec, src["swf_path"], src["sprites_root"], "sprite", str(src["sprite_id"]))
        subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if not src["sounds_dir"].is_dir():
        cmd = export_swf.build_command(ffdec, src["swf_path"], src["sounds_dir"], "sound")
        subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        src["sounds_dir"].mkdir(parents=True, exist_ok=True)
    gp = analyze_assist_gameplay(src["swf_path"])
    fire_names, atk_cfgs = _assist_child_targets(gp["timeline_events"])
    child_names = set(fire_names) | set(atk_cfgs.keys())
    if child_names:
        if atk_cfgs and not src["scripts_root"].is_dir():
            cmd = export_swf.build_command(ffdec, src["swf_path"], src["scripts_export_dir"], "script")
            subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        doc = swf_timeline.SwfDocument.from_file(src["swf_path"])
        parent_sp = doc.sprites[int(src["sprite_id"])]
        child_sids: set[int] = set()
        for fdict in parent_sp.frames:
            for ent in fdict.values():
                if ent.name in child_names and ent.character_id in doc.sprites:
                    child_sids.add(ent.character_id)
        for csid in sorted(child_sids):
            if not _sprite_raw_dir(src["sprites_root"], csid).is_dir():
                cmd = export_swf.build_command(ffdec, src["swf_path"], src["sprites_root"], "sprite", str(csid))
                subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def _sprite_raw_dir(sprites_root: pathlib.Path, sid: int) -> pathlib.Path:
    raw_dir = sprites_root / f"DefineSprite_{sid}"
    if raw_dir.is_dir():
        return raw_dir
    cands = sorted(sprites_root.glob(f"DefineSprite_{sid}_*"))
    if cands:
        return cands[0]
    return sprites_root / f"DefineSprite_{sid}_main_mc"


# --------------------------------------------------------------------------- bundle build


def _hitboxes_and_checks(
    doc: swf_timeline.SwfDocument,
    sid: int,
    frame_count: int,
    hit_ids: set[str],
    excluded_child_names: set[str] | frozenset[str] = frozenset(),
) -> tuple[dict, dict, dict, object]:
    """`Assister.findHitArea` (`hit_ids`) + `getHitCheckRect` sensors (`check_rects_by_frame`)."""
    hitboxes_by_frame: dict[str, list[dict]] = {}
    check_rects_by_frame: dict[str, list[dict]] = {}
    frame_visual_bounds: dict[str, dict] = {}
    union_vis = None
    for f_idx in range(frame_count):
        f1 = f_idx + 1
        hits: list[dict] = []
        checks: list[dict] = []
        vis_rect = None
        for inst in doc.collect_frame_instances(sid, f_idx):
            nm = inst.get("name")
            path = inst.get("path", "")
            parts = path.split(".") if path else []
            if excluded_child_names and (
                (nm and nm in excluded_child_names and len(parts) <= 1)
                or any(p in excluded_child_names for p in parts)
            ):
                continue
            if inst.get("is_named_clip") and nm and len(parts) <= 1 and nm in hit_ids:
                hits.append({"id": nm, **inst["bounds"].to_int_bounds()})
                continue
            if inst.get("is_named_clip") and nm and len(parts) <= 1 and nm != "bdmn":
                checks.append({"id": nm, **inst["bounds"].to_int_bounds()})
                continue
            if inst.get("is_named_clip") and nm and ("atm" in nm or nm == "bdmn"):
                continue
            if any(("atm" in p or p == "bdmn") for p in parts):
                continue
            r = inst["bounds"]
            vis_rect = r if vis_rect is None else vis_rect.union(r)
        if hits:
            hitboxes_by_frame[str(f1)] = hits
        if checks:
            check_rects_by_frame[str(f1)] = checks
        if vis_rect is not None:
            frame_visual_bounds[str(f1)] = vis_rect.to_int_bounds()
            union_vis = vis_rect if union_vis is None else union_vis.union(vis_rect)
    return hitboxes_by_frame, check_rects_by_frame, frame_visual_bounds, union_vis


def gameplay_fingerprint(
    assist_id: str,
    total_frames: int,
    skills: list,
    events: list,
    hitboxes: dict,
    labels: dict[str, int] | None = None,
    check_rects: dict | None = None,
    projectiles_doc: dict | None = None,
) -> str:
    obj: dict[str, object] = {
        "id": assist_id,
        "total_frames": total_frames,
        "skills": skills,
        "timeline_events": events,
        "hitboxes_by_frame": hitboxes,
    }
    if labels:
        obj["labels"] = labels
    if check_rects:
        obj["check_rects_by_frame"] = check_rects
    if projectiles_doc:
        if projectiles_doc.get("projectiles"):
            obj["projectiles"] = projectiles_doc["projectiles"]
        if projectiles_doc.get("attackers"):
            obj["attackers"] = projectiles_doc["attackers"]
        if projectiles_doc.get("attacker_placements"):
            obj["attacker_placements"] = projectiles_doc["attacker_placements"]
    payload = json.dumps(obj, sort_keys=True, separators=(",", ":"))
    return hashlib.sha256(payload.encode("utf-8")).hexdigest()


def _resolve_target_frame(target: str, labels: dict[str, int], total_frames: int) -> int | None:
    if target in labels:
        return labels[target]
    if target.isdigit():
        f = int(target)
        if 1 <= f <= total_frames:
            return f
    return None


def extract_single_assist(
    assist_id: str,
    entry: dict,
    src: dict,
    out_dir: pathlib.Path,
    max_size: int = 2048,
    padding: int = 2,
) -> dict:
    """Write `assist.json`, `atlas.json`, atlas pages and `conversion_report.json` into out_dir."""
    swf_path = src["swf_path"]
    doc = swf_timeline.SwfDocument.from_file(swf_path)
    sid = int(src["sprite_id"])
    sp = doc.sprites[sid]
    gp = analyze_assist_gameplay(swf_path)
    if gp["unsupported"]:
        raise ValueError(f"assist {assist_id}: unsupported gameplay {classify_blockers(gp['unsupported'])}")
    skills = gp["skills"]
    timeline_events = gp["timeline_events"]
    if not skills:
        raise ValueError(f"assist {assist_id}: no defineAction HitVOs")

    hit_ids = {s["id"] for s in skills}
    fire_names, attacker_configs = _assist_child_targets(timeline_events)
    child_names = set(fire_names) | set(attacker_configs.keys())
    projectiles_doc: dict | None = None
    if child_names:
        scripts_by_symbol = _assist_scripts_by_symbol(doc, src["scripts_root"])
        projectiles_doc = extract_animations.extract_projectiles_metadata(
            doc,
            assist_id,
            sid,
            fire_names,
            attacker_configs=attacker_configs,
            scripts_by_symbol=scripts_by_symbol,
            hit_ids=hit_ids,
        )
        if not projectiles_doc.get("projectiles") and not projectiles_doc.get("attackers"):
            projectiles_doc = None
    hitboxes_by_frame, check_rects_by_frame, frame_visual_bounds, union_vis = _hitboxes_and_checks(
        doc, sid, sp.frame_count, hit_ids, excluded_child_names=child_names
    )
    if not hitboxes_by_frame and not projectiles_doc:
        raise ValueError(f"assist {assist_id}: no main_mc children named after HitVO ids {sorted(hit_ids)}")
    labels_map: dict[str, int] = dict(sorted((lbl, int(f)) for f, lbl in sp.labels.items()))
    all_checkers = {
        h["id"]
        for rows in (*hitboxes_by_frame.values(), *check_rects_by_frame.values())
        for h in rows
    }
    for ev in timeline_events:
        m = ev["method"]
        args = ev["args"]
        if m == "gotoAndPlay":
            if not args or _resolve_target_frame(args[0], labels_map, sp.frame_count) is None:
                raise ValueError(f"assist {assist_id}: frame {ev['frame']} gotoAndPlay unresolved target {args}")
        elif m == "setHitTarget":
            if len(args) < 2 or args[0] not in all_checkers or _resolve_target_frame(args[1], labels_map, sp.frame_count) is None:
                raise ValueError(f"assist {assist_id}: frame {ev['frame']} setHitTarget unresolved {args}")
        elif m == "justHit":
            if not args:
                raise ValueError(f"assist {assist_id}: frame {ev['frame']} justHit missing hit_id")
            if len(args) >= 2 and args[1] not in ("", "null") and _resolve_target_frame(args[1], labels_map, sp.frame_count) is None:
                raise ValueError(f"assist {assist_id}: frame {ev['frame']} justHit unresolved target {args}")

    sounds_by_id = extract_animations.extract_sprite_start_sounds(swf_path, {sid})
    sound_cues = sounds_by_id.get(sid, [])

    raw_dir = _sprite_raw_dir(src["sprites_root"], sid)
    frame_ids = list(range(1, sp.frame_count + 1))
    ox, oy = build_atlas.estimate_sprite_canvas_origin(
        raw_dir,
        union_vis.to_int_bounds() if union_vis else None,
        frame_visual_bounds,
        frame_ids,
    )

    unique_by_hash: dict[str, dict] = {}
    frames_out: dict[str, dict] = {}
    missing_frames: list[int] = []
    empty_frames: list[int] = []
    for f1 in frame_ids:
        p = raw_dir / f"{f1}.png"
        if not p.is_file():
            missing_frames.append(f1)
            continue
        with Image.open(p) as raw_im:
            rgba = raw_im.convert("RGBA")
            bbox = rgba.getbbox()
            if bbox is None:
                empty_frames.append(f1)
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
            trimmed = rgba.crop(bbox)
            tw, th = trimmed.size
            h = hashlib.sha256(f"{tw}x{th}:".encode("ascii") + trimmed.tobytes()).hexdigest()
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
    if missing_frames:
        raise ValueError(f"assist {assist_id}: missing exported frames {missing_frames[:8]}")

    pages, placements = build_atlas.pack_sprites_shelf(
        list(unique_by_hash.values()), max_size=max_size, padding=padding
    )
    out_dir.mkdir(parents=True, exist_ok=True)
    page_files: list[dict] = []
    for idx, page_im in enumerate(pages):
        fname = f"atlas_{idx}.png"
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
    for fv in frames_out.values():
        if fv.get("empty"):
            continue
        pl = placements[fv["hash"]]
        fv["page"] = pl["page"]
        fv["x"] = pl["x"]
        fv["y"] = pl["y"]

    fp = gameplay_fingerprint(
        assist_id,
        sp.frame_count,
        skills,
        timeline_events,
        hitboxes_by_frame,
        labels=labels_map or None,
        check_rects=check_rects_by_frame or None,
        projectiles_doc=projectiles_doc,
    )
    sounds_rel = src["sounds_dir"].as_posix()
    assist_doc = {
        "id": assist_id,
        "name": entry["name"],
        "comic_type": entry["comic_type"],
        "source_swf": entry["source_swf"],
        "sprite_id": sid,
        "total_frames": sp.frame_count,
        "fps": 30,
        "portrait_path": entry["portrait_path"],
        "faces": entry["faces"],
        "skills": skills,
        "timeline_events": timeline_events,
        "hitboxes_by_frame": hitboxes_by_frame,
        "sound_cues": sound_cues,
        "exported_sounds_dir": sounds_rel,
        "gameplay_fingerprint_sha256": fp,
    }
    if labels_map:
        assist_doc["labels"] = labels_map
    if check_rects_by_frame:
        assist_doc["check_rects_by_frame"] = check_rects_by_frame
    atlas_doc = {
        "assist_id": assist_id,
        "max_page_size": max_size,
        "padding": padding,
        "canvas_origin": {"x": ox, "y": oy},
        "pages": page_files,
        "frames": frames_out,
    }
    report = {
        "assist_id": assist_id,
        "expected_frames": sp.frame_count,
        "exported_frames": sp.frame_count - len(missing_frames),
        "missing_frames": missing_frames,
        "empty_frames": empty_frames,
        "unique_sprites": len(unique_by_hash),
        "atlas_pages": len(page_files),
        "total_atlas_bytes": sum(p["size_bytes"] for p in page_files),
    }
    (out_dir / "assist.json").write_text(json.dumps(assist_doc, ensure_ascii=False, indent=2), encoding="utf-8")
    (out_dir / "atlas.json").write_text(json.dumps(atlas_doc, ensure_ascii=False, indent=2), encoding="utf-8")
    if projectiles_doc:
        (out_dir / "projectiles.json").write_text(
            json.dumps(projectiles_doc, ensure_ascii=False, indent=2), encoding="utf-8"
        )
        proj_specs = [
            {
                "key": p.get("atlas_key", p["id"]),
                "sprite_id": p["sprite_id"],
                "total_frames": p["total_frames"],
                "union_visual_bounds": p.get("union_visual_bounds"),
                "frame_visual_bounds": p.get("frame_visual_bounds", {}),
            }
            for p in projectiles_doc.get("projectiles", []) + projectiles_doc.get("attackers", [])
        ]
        if proj_specs:
            proj_rep = build_atlas._pack_sprite_collection(
                proj_specs,
                src["sprites_root"],
                out_dir,
                "projectile_atlas.json",
                "projectile_atlas",
                assist_id,
                max_size=max_size,
                padding=padding,
            )
            report["projectile_atlas"] = proj_rep
    (out_dir / "conversion_report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    return report


def promote_staging_dir(staging_dir: pathlib.Path, target_dir: pathlib.Path) -> None:
    """Atomic rename-based promotion; restores the previous bundle if the swap fails."""
    target_dir.parent.mkdir(parents=True, exist_ok=True)
    backup_dir = target_dir.with_name(f".backup_{target_dir.name}")
    if backup_dir.exists():
        shutil.rmtree(backup_dir)
    had_existing = target_dir.exists()
    if had_existing:
        target_dir.rename(backup_dir)
    try:
        staging_dir.rename(target_dir)
    except Exception:
        if had_existing and backup_dir.exists() and not target_dir.exists():
            backup_dir.rename(target_dir)
        raise
    if backup_dir.exists():
        shutil.rmtree(backup_dir)


def build_catalog(
    assist_xml: pathlib.Path,
    imported_assets: pathlib.Path = pathlib.Path("imported/assets"),
    exported_root: pathlib.Path = pathlib.Path("exported/assist"),
    generated_root: pathlib.Path = pathlib.Path("generated/assists"),
) -> dict:
    """Audit every assist.xml entry + unlinked fz SWFs -> machine-readable catalog."""
    entries = parse_assist_xml(assist_xml)
    playable: list[dict] = []
    selectors: list[dict] = []
    linked_swfs: set[str] = set()
    for order, e in enumerate(entries):
        if is_random_selector(e):
            selectors.append({"id": e["id"], "name": e["name"], "comic_type": e["comic_type"], "selection_order": order})
            continue
        linked_swfs.add(pathlib.PurePosixPath(e["source_swf"]).name)
        row: dict = {
            "id": e["id"],
            "name": e["name"],
            "selection_order": order,
            "comic_type": e["comic_type"],
            "source_swf": e["source_swf"],
            "portrait": e["portrait_path"],
            "portrait_exists": bool(e["portrait_path"] and pathlib.Path(e["portrait_path"]).is_file()),
        }
        try:
            src = resolve_assist_source(e, imported_assets, exported_root)
            gp = analyze_assist_gameplay(src["swf_path"])
            row.update(
                {
                    "root_sprite_id": src["sprite_id"],
                    "total_frames": src["frame_count"],
                    "hit_vo_ids": [s["id"] for s in gp["skills"]],
                    "gameplay_methods": gp["gameplay_methods"],
                    "presentation_methods": gp["presentation_methods"],
                    "unsupported": gp["unsupported"],
                    "blockers": classify_blockers(gp["unsupported"]),
                }
            )
        except Exception as exc:  # recorded, never silently skipped
            row.update({"blockers": [f"source_error:{exc}"], "unsupported": []})
        native = (generated_root / e["id"] / "assist.json").is_file()
        row["native_status"] = "native" if native else ("convertible" if not row["blockers"] else "blocked")
        playable.append(row)
    fz_dir = imported_assets / "fighter" / "fz"
    unlinked = sorted(p.name for p in fz_dir.glob("*.swf") if p.name not in linked_swfs)
    return {
        "pipeline_version": ASSIST_PIPELINE_VERSION,
        "source": assist_xml.as_posix(),
        "playable_count": len(playable),
        "random_selector_count": len(selectors),
        "native_count": sum(1 for r in playable if r["native_status"] == "native"),
        "convertible_count": sum(1 for r in playable if r["native_status"] == "convertible"),
        "blocked_count": sum(1 for r in playable if r["native_status"] == "blocked"),
        "native_event_methods": NATIVE_EVENT_METHODS,
        "playable": playable,
        "random_selectors": selectors,
        "unlinked_swfs": unlinked,
    }


def write_manifest(entries: list[dict], out_root: pathlib.Path) -> None:
    for e in entries:
        e["has_swf_bundle"] = (out_root / e["id"] / "assist.json").is_file()
    out_root.mkdir(parents=True, exist_ok=True)
    (out_root / "manifest.json").write_text(
        json.dumps({"version": 1, "assists": entries}, ensure_ascii=False, indent=2), encoding="utf-8"
    )


def extract_all_assists(
    assist_xml: pathlib.Path,
    out_root: pathlib.Path,
    assists: list[str] | None = None,
    max_size: int = 2048,
    padding: int = 2,
    imported_assets: pathlib.Path = pathlib.Path("imported/assets"),
    exported_root: pathlib.Path = pathlib.Path("exported/assist"),
    ffdec: str = "ffdec",
) -> dict:
    """Convert selected assists (default: those already native) via staging + atomic promotion."""
    entries = parse_assist_xml(assist_xml)
    by_id = {e["id"]: e for e in entries if not is_random_selector(e)}
    target_ids = assists if assists is not None else sorted(
        aid for aid in by_id if (out_root / aid / "assist.json").is_file()
    )
    unknown = [a for a in target_ids if a not in by_id]
    if unknown:
        raise ValueError(f"Unknown playable assist IDs {unknown}")
    import validate_native_assets

    reports: dict[str, dict] = {}
    failures: dict[str, str] = {}
    for aid in target_ids:
        staging = out_root / f".staging_{aid}"
        if staging.exists():
            shutil.rmtree(staging)
        try:
            src = resolve_assist_source(by_id[aid], imported_assets, exported_root)
            ensure_ffdec_exports(src, f"DefineSprite_{src['sprite_id']}_main_mc", ffdec)
            rep = extract_single_assist(aid, by_id[aid], src, staging, max_size, padding)
            errs = validate_native_assets.validate_assist_dir(staging)
            if errs:
                raise ValueError("; ".join(errs))
            promote_staging_dir(staging, out_root / aid)
            reports[aid] = rep
            print(f"[assist:{aid}] {json.dumps(rep)}")
        except Exception as exc:
            failures[aid] = str(exc)
            if staging.exists():
                shutil.rmtree(staging)
            print(f"[assist:{aid}] FAILED {exc}", file=sys.stderr)
    write_manifest(entries, out_root)
    return {"manifest_count": len(entries), "reports": reports, "failures": failures}


def main() -> None:
    parser = argparse.ArgumentParser(description="Catalog-driven BVN native assist conversion.")
    parser.add_argument("--assist-xml", type=pathlib.Path, default=pathlib.Path("imported/assets/config/assist.xml"))
    parser.add_argument("--out", type=pathlib.Path, default=pathlib.Path("generated/assists"))
    parser.add_argument("--assists", default="", help="Comma-separated assist IDs (default: already-native bundles).")
    parser.add_argument("--catalog-out", type=pathlib.Path, default=None, help="Write assist catalog JSON and exit.")
    parser.add_argument("--dry-run", action="store_true", help="Classify selected assists without writing bundles.")
    parser.add_argument("--ffdec", default="ffdec")
    parser.add_argument("--max-size", type=int, default=2048)
    parser.add_argument("--padding", type=int, default=2)
    args = parser.parse_args()
    if args.catalog_out:
        cat = build_catalog(args.assist_xml, generated_root=args.out)
        args.catalog_out.parent.mkdir(parents=True, exist_ok=True)
        args.catalog_out.write_text(json.dumps(cat, ensure_ascii=False, indent=2, sort_keys=True), encoding="utf-8")
        print(json.dumps({k: cat[k] for k in ("playable_count", "random_selector_count", "native_count", "convertible_count", "blocked_count")}))
        return
    selected = [a.strip() for a in args.assists.split(",") if a.strip()] or None
    if args.dry_run:
        entries = {e["id"]: e for e in parse_assist_xml(args.assist_xml)}
        for aid in selected or []:
            src = resolve_assist_source(entries[aid], pathlib.Path("imported/assets"), pathlib.Path("exported/assist"))
            gp = analyze_assist_gameplay(src["swf_path"])
            print(json.dumps({"id": aid, "frames": src["frame_count"], "skills": len(gp["skills"]), "events": len(gp["timeline_events"]), "blockers": classify_blockers(gp["unsupported"])}, ensure_ascii=False))
        return
    res = extract_all_assists(args.assist_xml, args.out, assists=selected, max_size=args.max_size, padding=args.padding, ffdec=args.ffdec)
    if res["failures"]:
        sys.exit(1)


if __name__ == "__main__":
    main()
