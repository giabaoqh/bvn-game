"""Validate generated native character assets (JSON schemas, atlas bounds, frames)."""

from __future__ import annotations

import argparse
import json
import pathlib
import sys
from PIL import Image


def _validate_condition_node(cond: object, prefix: str, errors: list[str], depth: int = 0) -> None:
    if depth > 16:
        errors.append(f"{prefix}: condition nesting exceeds max depth 16")
        return
    if not isinstance(cond, dict):
        errors.append(f"{prefix}: condition must be a JSON object")
        return
    kind = cond.get("kind")
    if kind == "just_hit":
        if not isinstance(cond.get("hit_id"), str) or not cond["hit_id"]:
            errors.append(f"{prefix}: just_hit condition missing hit_id")
    elif kind == "target_in_range":
        for k in ("x_min_fp", "x_max_fp", "y_min_fp", "y_max_fp"):
            v = cond.get(k)
            if v is not None and not isinstance(v, int):
                errors.append(f"{prefix}: target_in_range {k} must be integer or null")
    elif kind in ("target_state_cmp", "fighter_hp_cmp", "target_qi_cmp", "owner_action_state_cmp"):
        if cond.get("op") not in ("eq", "ne", "lt", "le", "gt", "ge"):
            errors.append(f"{prefix}: {kind} invalid op {cond.get('op')}")
        if not isinstance(cond.get("value"), int):
            errors.append(f"{prefix}: {kind} missing int value")
    elif kind in ("fighter_energy_cmp", "fighter_speed_cmp"):
        if cond.get("op") not in ("eq", "ne", "lt", "le", "gt", "ge"):
            errors.append(f"{prefix}: {kind} invalid op {cond.get('op')}")
        if not isinstance(cond.get("value_fp"), int):
            errors.append(f"{prefix}: {kind} missing int value_fp")
    elif kind == "var_cmp":
        if not isinstance(cond.get("name"), str) or not cond["name"]:
            errors.append(f"{prefix}: var_cmp missing name")
        if cond.get("op") not in ("eq", "ne", "lt", "le", "gt", "ge"):
            errors.append(f"{prefix}: var_cmp invalid op {cond.get('op')}")
        if not isinstance(cond.get("value"), int):
            errors.append(f"{prefix}: var_cmp missing int value")
    elif kind == "has_attacker":
        if not isinstance(cond.get("name"), str) or not cond["name"]:
            errors.append(f"{prefix}: has_attacker missing name")
    elif kind in (
        "target_is_in_air",
        "speed_buff_active",
        "fighter_energy_overload",
        "fighter_is_in_air",
        "fighter_be_hit",
    ):
        pass
    elif kind == "not":
        _validate_condition_node(cond.get("expr"), f"{prefix}.not", errors, depth + 1)
    elif kind in ("and", "or"):
        exprs = cond.get("exprs")
        if not isinstance(exprs, list) or not exprs:
            errors.append(f"{prefix}: {kind} condition requires non-empty exprs list")
        else:
            for idx, sub_c in enumerate(exprs):
                _validate_condition_node(sub_c, f"{prefix}.{kind}[{idx}]", errors, depth + 1)
    elif kind == "unknown_unsupported":
        if not isinstance(cond.get("raw"), str):
            errors.append(f"{prefix}: unknown_unsupported missing raw string")
    else:
        errors.append(f"{prefix}: unknown condition kind {kind!r}")


def validate_character_dir(
    char_dir: pathlib.Path,
    require_phase4c: bool = False,
) -> list[str]:
    """Return a list of validation errors (empty if valid)."""
    errors: list[str] = []
    required = [
        "character.json",
        "animations.json",
        "collision.json",
        "atlas.json",
        "conversion_report.json",
    ]
    if require_phase4c:
        required.extend(
            [
                "projectiles.json",
                "projectile_atlas.json",
                "nested_animations.json",
                "nested_atlas.json",
                "sound_cues.json",
            ]
        )
    for name in required:
        if not (char_dir / name).is_file():
            errors.append(f"{char_dir.name}: missing {name}")
    if errors:
        return errors

    character = json.loads((char_dir / "character.json").read_text(encoding="utf-8"))
    animations = json.loads((char_dir / "animations.json").read_text(encoding="utf-8"))
    collision = json.loads((char_dir / "collision.json").read_text(encoding="utf-8"))
    atlas = json.loads((char_dir / "atlas.json").read_text(encoding="utf-8"))
    report = json.loads((char_dir / "conversion_report.json").read_text(encoding="utf-8"))

    cid = character.get("id")
    if animations.get("character_id") != cid or atlas.get("character_id") != cid:
        errors.append(f"{char_dir.name}: character_id mismatch across JSON files")

    if require_phase4c:
        fp = character.get("gameplay_fingerprint_sha256")
        if not isinstance(fp, str) or len(fp) != 64:
            errors.append(f"{char_dir.name}: missing valid gameplay_fingerprint_sha256")

    if report.get("missing_frames"):
        errors.append(
            f"{char_dir.name}: missing {len(report['missing_frames'])} exported frames"
        )

    # Verify atlas pages exist and dimensions match
    page_dims: dict[int, tuple[int, int]] = {}
    for p in atlas.get("pages", []):
        p_idx = p["page"]
        p_path = char_dir / p["file"]
        if not p_path.is_file():
            errors.append(f"{char_dir.name}: missing atlas page {p['file']}")
            continue
        with Image.open(p_path) as im:
            if im.size != (p["width"], p["height"]):
                errors.append(
                    f"{char_dir.name}: {p['file']} size {im.size} != declared {(p['width'], p['height'])}"
                )
            page_dims[p_idx] = im.size

    # Verify every frame in atlas is within bounds
    frames_map = atlas.get("frames", {})
    for fk, fv in frames_map.items():
        if fv.get("empty"):
            continue
        pg = fv.get("page")
        if pg not in page_dims:
            errors.append(f"{char_dir.name}: frame {fk} references invalid page {pg}")
            continue
        pw, ph = page_dims[pg]
        x, y, w, h = fv["x"], fv["y"], fv["w"], fv["h"]
        if x < 0 or y < 0 or w <= 0 or h <= 0 or x + w > pw or y + h > ph:
            errors.append(
                f"{char_dir.name}: frame {fk} rect ({x},{y},{w},{h}) out of bounds ({pw}x{ph})"
            )

    # Verify every clip frame exists in atlas & validate event conditions
    for clip in animations.get("clips", []):
        for f1 in clip.get("frames", []):
            if str(f1) not in frames_map:
                errors.append(
                    f"{char_dir.name}: clip '{clip.get('label')}' references missing frame {f1}"
                )
        for ev in clip.get("events", []):
            if "condition" in ev and ev["condition"] is not None:
                _validate_condition_node(
                    ev["condition"],
                    f"{char_dir.name}:clip:{clip.get('label')}@{ev.get('frame')}",
                    errors,
                )
        for anchor_name, samples in clip.get("follow_anchors", {}).items():
            if not isinstance(samples, list):
                errors.append(
                    f"{char_dir.name}: clip '{clip.get('label')}' follow_anchors[{anchor_name}] must be list"
                )
                continue
            for smp in samples:
                if not isinstance(smp, dict) or not all(isinstance(smp.get(k), int) for k in ("frame", "dx_fp", "dy_fp")):
                    errors.append(
                        f"{char_dir.name}: clip '{clip.get('label')}' follow_anchors[{anchor_name}] malformed sample"
                    )
                    break

    proj_path = char_dir / "projectiles.json"
    if proj_path.is_file():
        proj_doc = json.loads(proj_path.read_text(encoding="utf-8"))
        for atk in proj_doc.get("attackers", []):
            for ev in atk.get("timeline_events", []):
                if "condition" in ev and ev["condition"] is not None:
                    _validate_condition_node(
                        ev["condition"],
                        f"{char_dir.name}:attacker:{atk.get('id')}@{ev.get('frame')}",
                        errors,
                    )

    if not isinstance(collision.get("frames"), dict):
        errors.append(f"{char_dir.name}: collision.json frames must be an object")

    # Validate Phase 4C sub-atlases if present or required
    for sub_name in ("projectile_atlas.json", "nested_atlas.json"):
        _validate_sub_atlas_file(char_dir, char_dir.name, sub_name, errors)

    stances_path = char_dir / "internal_stances.json"
    if stances_path.is_file():
        st_doc = json.loads(stances_path.read_text(encoding="utf-8"))
        if st_doc.get("character_id") != cid:
            errors.append(f"{char_dir.name}: internal_stances.json character_id mismatch")
        for st in st_doc.get("stances", []):
            rf = st.get("root_frame")
            s_atlas = st.get("atlas", {})
            s_pages: dict[int, tuple[int, int]] = {}
            for p in s_atlas.get("pages", []):
                p_path = char_dir / p["file"]
                if not p_path.is_file():
                    errors.append(f"{char_dir.name}: stance {rf} missing {p['file']}")
                    continue
                with Image.open(p_path) as im:
                    if im.size != (p["width"], p["height"]):
                        errors.append(f"{char_dir.name}: {p['file']} size mismatch")
                    s_pages[p["page"]] = im.size
            s_frames = s_atlas.get("frames", {})
            for fk, fv in s_frames.items():
                if fv.get("empty"):
                    continue
                pg = fv.get("page")
                if pg not in s_pages:
                    errors.append(f"{char_dir.name}: stance {rf} frame {fk} invalid page {pg}")
                    continue
                pw, ph = s_pages[pg]
                x, y, w, h = fv["x"], fv["y"], fv["w"], fv["h"]
                if x < 0 or y < 0 or w <= 0 or h <= 0 or x + w > pw or y + h > ph:
                    errors.append(f"{char_dir.name}: stance {rf} frame {fk} rect out of bounds")
            for clip in st.get("clips", []):
                for f1 in clip.get("frames", []):
                    if str(f1) not in s_frames:
                        errors.append(
                            f"{char_dir.name}: stance {rf} clip '{clip.get('label')}' missing frame {f1}"
                        )
                for ev in clip.get("events", []):
                    if ev.get("condition") is not None:
                        _validate_condition_node(
                            ev["condition"],
                            f"{char_dir.name}:stance_{rf}:{clip.get('label')}@{ev.get('frame')}",
                            errors,
                        )
            for ev in st.get("enter_events", []):
                if ev.get("condition") is not None:
                    _validate_condition_node(
                        ev["condition"],
                        f"{char_dir.name}:stance_{rf}:enter@{ev.get('frame')}",
                        errors,
                    )
            s_proj = st.get("projectile_atlas")
            if isinstance(s_proj, dict):
                sp_pages: dict[int, tuple[int, int]] = {}
                for p in s_proj.get("pages", []):
                    p_path = char_dir / p["file"]
                    if not p_path.is_file():
                        errors.append(f"{char_dir.name}: stance {rf} missing {p['file']}")
                        continue
                    with Image.open(p_path) as im:
                        sp_pages[p["page"]] = im.size
                for skey, srec in s_proj.get("sprites", {}).items():
                    for fk, fv in srec.get("frames", {}).items():
                        if fv.get("empty"):
                            continue
                        pg = fv.get("page")
                        if pg not in sp_pages:
                            errors.append(
                                f"{char_dir.name}: stance {rf} proj {skey}/{fk} invalid page {pg}"
                            )
                            continue
                        pw, ph = sp_pages[pg]
                        x, y, w, h = fv["x"], fv["y"], fv["w"], fv["h"]
                        if x < 0 or y < 0 or w <= 0 or h <= 0 or x + w > pw or y + h > ph:
                            errors.append(
                                f"{char_dir.name}: stance {rf} proj {skey}/{fk} rect out of bounds"
                            )

    return errors


def validate_audio_manifest(manifest_path: pathlib.Path) -> list[str]:
    """Validate generated/audio/manifest.json (verifies declared present files exist on disk)."""
    errors: list[str] = []
    if not manifest_path.is_file():
        return [f"missing audio manifest {manifest_path}"]
    data = json.loads(manifest_path.read_text(encoding="utf-8"))
    for entry in data.get("bgm", []) + data.get("sfx", []):
        if entry.get("exists"):
            if not pathlib.Path(entry["path"]).is_file():
                errors.append(f"audio entry {entry['id']} missing file {entry['path']}")
    for cid, cdata in data.get("characters", {}).items():
        for snd in cdata.get("sounds", []):
            if snd.get("exists") and not pathlib.Path(snd["path"]).is_file():
                errors.append(f"character {cid} sound {snd['swf_sound_id']} missing {snd['path']}")
    return errors


def validate_stage_dir(stage_dir: pathlib.Path) -> list[str]:
    """Validate a generated stage bundle directory."""
    errors: list[str] = []
    for name in ("stage.json", "floors.json", "layers.json", "atlas.json", "conversion_report.json"):
        if not (stage_dir / name).is_file():
            errors.append(f"stage/{stage_dir.name}: missing {name}")
    if errors:
        return errors
    stage = json.loads((stage_dir / "stage.json").read_text(encoding="utf-8"))
    floors = json.loads((stage_dir / "floors.json").read_text(encoding="utf-8"))
    layers = json.loads((stage_dir / "layers.json").read_text(encoding="utf-8"))
    atlas = json.loads((stage_dir / "atlas.json").read_text(encoding="utf-8"))
    if stage.get("right", 0) <= stage.get("left", 0):
        errors.append(f"stage/{stage_dir.name}: invalid left/right bounds")
    fp = str(stage.get("gameplay_fingerprint_sha256", ""))
    if len(fp) != 64 or any(c not in "0123456789abcdef" for c in fp):
        errors.append(f"stage/{stage_dir.name}: invalid gameplay_fingerprint_sha256 '{fp}'")
    for fl in floors.get("floors", []):
        if fl["x_to"] <= fl["x_from"]:
            errors.append(f"stage/{stage_dir.name}: floor {fl.get('id')} has x_to <= x_from")
    layer_names = {l.get("name") for l in layers.get("layers", [])}
    if "map" not in layer_names:
        errors.append(f"stage/{stage_dir.name}: missing 'map' visual layer")
    for s_val in (stage.get("source_swf"), stage.get("bgm"), stage.get("thumbnail")):
        if isinstance(s_val, str) and (s_val.startswith("/") or ":\\" in s_val):
            errors.append(f"stage/{stage_dir.name}: absolute path not allowed: {s_val}")
    thumb_rel = stage.get("thumbnail")
    if isinstance(thumb_rel, str):
        t_path = stage_dir / thumb_rel
        if not t_path.is_file():
            errors.append(f"stage/{stage_dir.name}: missing thumbnail {thumb_rel}")
        else:
            try:
                with Image.open(t_path) as tim:
                    if tim.width <= 0 or tim.height <= 0:
                        errors.append(f"stage/{stage_dir.name}: invalid thumbnail size")
            except Exception as exc:
                errors.append(f"stage/{stage_dir.name}: corrupt thumbnail {thumb_rel}: {exc}")
    page_dims: dict[int, tuple[int, int]] = {}
    for p in atlas.get("pages", []):
        p_path = stage_dir / p["file"]
        if not p_path.is_file():
            errors.append(f"stage/{stage_dir.name}: missing {p['file']}")
            continue
        with Image.open(p_path) as im:
            page_dims[p["page"]] = im.size
    for fk, fv in atlas.get("frames", {}).items():
        pg = fv.get("page")
        if pg not in page_dims:
            errors.append(f"stage/{stage_dir.name}: frame {fk} invalid page {pg}")
            continue
        pw, ph = page_dims[pg]
        if fv["x"] < 0 or fv["y"] < 0 or fv["w"] <= 0 or fv["h"] <= 0 or fv["x"] + fv["w"] > pw or fv["y"] + fv["h"] > ph:
            errors.append(f"stage/{stage_dir.name}: frame {fk} rect out of bounds")
    return errors


def _validate_sub_atlas_file(
    bundle_dir: pathlib.Path, label: str, sub_name: str, errors: list[str]
) -> None:
    sub_path = bundle_dir / sub_name
    if not sub_path.is_file():
        return
    sub = json.loads(sub_path.read_text(encoding="utf-8"))
    if sub.get("missing_frames"):
        errors.append(f"{label}: {sub_name} missing frames {sub['missing_frames']}")
    sub_pages: dict[int, tuple[int, int]] = {}
    for p in sub.get("pages", []):
        p_path = bundle_dir / p["file"]
        if not p_path.is_file():
            errors.append(f"{label}: missing {p['file']}")
            continue
        with Image.open(p_path) as im:
            if im.size != (p["width"], p["height"]):
                errors.append(f"{label}: {p['file']} size mismatch")
            sub_pages[p["page"]] = im.size
    for skey, srec in sub.get("sprites", {}).items():
        for fk, fv in srec.get("frames", {}).items():
            if fv.get("empty"):
                continue
            pg = fv.get("page")
            if pg not in sub_pages:
                errors.append(f"{label}: {sub_name} {skey}/{fk} invalid page {pg}")
                continue
            pw, ph = sub_pages[pg]
            x, y, w, h = fv["x"], fv["y"], fv["w"], fv["h"]
            if x < 0 or y < 0 or w <= 0 or h <= 0 or x + w > pw or y + h > ph:
                errors.append(f"{label}: {sub_name} {skey}/{fk} rect out of bounds")


def validate_assist_dir(assist_dir: pathlib.Path) -> list[str]:
    """Validate a generated assist bundle directory."""
    errors: list[str] = []
    for name in ("assist.json", "atlas.json", "conversion_report.json"):
        if not (assist_dir / name).is_file():
            errors.append(f"assist/{assist_dir.name}: missing {name}")
    if errors:
        return errors
    assist = json.loads((assist_dir / "assist.json").read_text(encoding="utf-8"))
    atlas = json.loads((assist_dir / "atlas.json").read_text(encoding="utf-8"))
    report = json.loads((assist_dir / "conversion_report.json").read_text(encoding="utf-8"))
    if report.get("missing_frames"):
        errors.append(f"assist/{assist_dir.name}: missing {len(report['missing_frames'])} frames")
    page_dims: dict[int, tuple[int, int]] = {}
    for p in atlas.get("pages", []):
        p_path = assist_dir / p["file"]
        if not p_path.is_file():
            errors.append(f"assist/{assist_dir.name}: missing {p['file']}")
            continue
        with Image.open(p_path) as im:
            page_dims[p["page"]] = im.size
    for fk, fv in atlas.get("frames", {}).items():
        if fv.get("empty"):
            continue
        pg = fv.get("page")
        if pg not in page_dims:
            errors.append(f"assist/{assist_dir.name}: frame {fk} invalid page {pg}")
            continue
        pw, ph = page_dims[pg]
        if fv["x"] + fv["w"] > pw or fv["y"] + fv["h"] > ph:
            errors.append(f"assist/{assist_dir.name}: frame {fk} rect out of bounds")
    if not assist.get("skills"):
        errors.append(f"assist/{assist_dir.name}: missing skills")
    total_frames = int(assist.get("total_frames", 0))
    labels = assist.get("labels", {})
    for lbl, f in labels.items():
        if not isinstance(f, int) or f < 1 or f > total_frames:
            errors.append(f"assist/{assist_dir.name}: label {lbl} frame {f} out of 1..{total_frames}")
    checker_ids = {
        h.get("id")
        for mapping in (assist.get("hitboxes_by_frame", {}), assist.get("check_rects_by_frame", {}))
        for rows in mapping.values()
        for h in rows
    }
    for ev in assist.get("timeline_events", []):
        m = ev.get("method")
        args = ev.get("args", [])
        if m == "gotoAndPlay":
            t = args[0] if args else ""
            if t not in labels and not (t.isdigit() and 1 <= int(t) <= total_frames):
                errors.append(f"assist/{assist_dir.name}: gotoAndPlay unresolved target {t!r}")
        elif m == "setHitTarget":
            if len(args) < 2 or args[0] not in checker_ids:
                errors.append(f"assist/{assist_dir.name}: setHitTarget unknown checker {args}")
            else:
                t = args[1]
                if t not in labels and not (t.isdigit() and 1 <= int(t) <= total_frames):
                    errors.append(f"assist/{assist_dir.name}: setHitTarget unresolved target {t!r}")
        elif m == "justHit" and len(args) >= 2 and args[1] not in ("", "null"):
            t = args[1]
            if t not in labels and not (t.isdigit() and 1 <= int(t) <= total_frames):
                errors.append(f"assist/{assist_dir.name}: justHit unresolved target {t!r}")
    proj_ids: set[str] = set()
    atk_ids: set[str] = set()
    proj_path = assist_dir / "projectiles.json"
    if proj_path.is_file():
        proj_doc = json.loads(proj_path.read_text(encoding="utf-8"))
        proj_ids = {p.get("id", "") for p in proj_doc.get("projectiles", [])}
        atk_ids = {a.get("id", "") for a in proj_doc.get("attackers", [])}
        _validate_sub_atlas_file(assist_dir, f"assist/{assist_dir.name}", "projectile_atlas.json", errors)
    for ev in assist.get("timeline_events", []):
        m = ev.get("method")
        args = ev.get("args", [])
        if m == "fire" and (not args or args[0] not in proj_ids):
            errors.append(f"assist/{assist_dir.name}: fire missing projectile def {args}")
        elif m == "addAttacker" and (not args or args[0] not in atk_ids):
            errors.append(f"assist/{assist_dir.name}: addAttacker missing attacker def {args}")
    return errors


def validate_ui_dir(ui_dir: pathlib.Path) -> list[str]:
    """Validate generated/ui/manifest.json textures, font metadata, and extracted MP3s."""
    errors: list[str] = []
    manifest_path = ui_dir / "manifest.json"
    if not manifest_path.is_file():
        return ["ui: missing generated/ui/manifest.json"]
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    for key, info in manifest.get("textures", {}).items():
        p = pathlib.Path(info["path"])
        if not p.is_file():
            errors.append(f"ui/{key}: missing texture {p}")
    for sym, path_str in manifest.get("sounds", {}).items():
        p = pathlib.Path(path_str)
        if not p.is_file() or p.stat().st_size == 0:
            errors.append(f"ui/{sym}: missing or empty audio {p}")
    font_json = manifest.get("font_json")
    if not font_json or not pathlib.Path(font_json).is_file():
        errors.append("ui: missing font1.json")
    else:
        fmeta = json.loads(pathlib.Path(font_json).read_text(encoding="utf-8"))
        if not pathlib.Path(fmeta.get("image", "")).is_file():
            errors.append("ui: missing font1.png")
    return errors


def _read_release_object(path: pathlib.Path) -> dict:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise ValueError(f"{path}: {error}") from error
    if not isinstance(data, dict):
        raise ValueError(f"{path}: expected a JSON object")
    return data


def _release_ids(
    path: pathlib.Path, key: str, target_count: int, *, excluded: tuple[str, ...] = ()
) -> set[str]:
    rows = _read_release_object(path).get(key)
    if not isinstance(rows, list) or not all(
        isinstance(row, dict) and isinstance(row.get("id"), str) and row["id"]
        for row in rows
    ):
        raise ValueError(f"{path}: {key} must list entries with nonempty IDs")
    ids = {row["id"] for row in rows}
    if len(ids) != len(rows):
        raise ValueError(f"{path}: {key} contains duplicate IDs")
    ids.difference_update(excluded)
    if len(ids) != target_count:
        raise ValueError(f"{path}: {key} must contain {target_count} unique IDs")
    return ids


def _record_bundle_id(
    path: pathlib.Path, ids: set[str], errors: list[str]
) -> None:
    try:
        bundle_id = _read_release_object(path).get("id")
        if not isinstance(bundle_id, str) or not bundle_id:
            raise ValueError(f"{path}: missing bundle ID")
        if bundle_id in ids:
            raise ValueError(f"{path}: duplicate bundle ID {bundle_id}")
        ids.add(bundle_id)
    except ValueError as error:
        errors.append(str(error))


def check_release_completeness(
    root: pathlib.Path, valid_bundles: dict[str, set[str]]
) -> list[str]:
    """Compare validated bundles and existing skill evidence against the release scope."""
    catalog = root / "catalog" / "character_catalog.json"
    targets = (
        ("characters", catalog, "playable_fighters", 65, ()),
        ("stages", root / "stages" / "manifest.json", "stages", 19, ("random",)),
        ("assists", catalog, "assists", 37, ()),
    )
    errors = []
    fighters = set()
    for category, path, key, target_count, excluded in targets:
        try:
            expected = _release_ids(path, key, target_count, excluded=excluded)
        except ValueError as error:
            errors.append(str(error))
            continue
        covered = expected & valid_bundles[category]
        print(f"[release:{category}] {len(covered)}/{len(expected)} validated")
        if missing := sorted(expected - covered):
            errors.append(f"release:{category}: missing valid bundles: {', '.join(missing)}")
        if category == "characters":
            fighters = covered

    missing_reports = []
    pending_runtime = 0
    reviewed = 0
    for fighter in sorted(fighters):
        path = root / "reports" / f"{fighter}_parity_report.json"
        if not path.is_file():
            missing_reports.append(fighter)
            continue
        try:
            report = _read_release_object(path)
            entries = report.get("entries")
            unsupported = report.get("unsupported_events_count")
            if (
                report.get("character_id") != fighter
                or type(unsupported) is not int
                or unsupported < 0
                or not isinstance(entries, list)
                or not entries
                or not all(isinstance(row, dict) for row in entries)
            ):
                raise ValueError(f"{path}: invalid skill evidence")
            evidence_types = [row.get("evidence_type") for row in entries]
            if any(
                kind not in evidence_types
                for kind in ("static_as3_analysis", "native_automated_test")
            ):
                raise ValueError(f"{path}: missing static skill evidence or native test reference")
        except ValueError as error:
            errors.append(str(error))
            continue
        runtime_rows = [
            row for row in entries if row.get("evidence_type") == "original_runtime_comparison"
        ]
        if not runtime_rows or any(row.get("result") != "PASS" for row in runtime_rows):
            pending_runtime += 1
        unresolved = [
            row.get("test_case", "<unnamed>")
            for row in entries
            if row.get("evidence_type") != "original_runtime_comparison"
            and (row.get("result") != "PASS" or row.get("review_required"))
        ]
        if unsupported or unresolved:
            details = ", ".join(map(str, unresolved))
            errors.append(
                f"release:skills:{fighter}: {unsupported} unsupported events; "
                f"review: {details or 'event mapping'}"
            )
        else:
            reviewed += 1

    if missing_reports:
        errors.append(f"release:skills: missing reports: {', '.join(missing_reports)}")
    print(f"[release:skills] {reviewed}/{len(fighters)} validated fighters with no open findings in their reports")
    print(f"[release:runtime-parity] {pending_runtime} reports without a passing runtime comparison")
    return errors


def main() -> None:
    parser = argparse.ArgumentParser(description="Validate generated native character assets.")
    parser.add_argument(
        "--generated",
        type=pathlib.Path,
        default=pathlib.Path("generated/characters"),
    )
    parser.add_argument(
        "--check-completeness", action="store_true",
        help="Report missing roadmap assets and open recorded skill findings",
    )
    args = parser.parse_args()

    if not args.generated.is_dir():
        parser.exit(1, f"ERROR: missing character bundle directory {args.generated}\n")

    all_errors: list[str] = []
    valid_bundles: dict[str, set[str]] = {"characters": set(), "stages": set(), "assists": set()}
    for char_dir in sorted(args.generated.iterdir()):
        if char_dir.is_dir():
            errs = validate_character_dir(char_dir, require_phase4c=True)
            all_errors.extend(errs)
            if args.check_completeness and not errs:
                _record_bundle_id(char_dir / "character.json", valid_bundles["characters"], all_errors)
            print(f"[{char_dir.name}] {'OK' if not errs else f'{len(errs)} errors'}")

    audio_manifest = args.generated.parent / "audio" / "manifest.json"
    audio_errs = validate_audio_manifest(audio_manifest)
    all_errors.extend(audio_errs)
    print(f"[audio/manifest] {'OK' if not audio_errs else f'{len(audio_errs)} errors'}")

    stages_dir = args.generated.parent / "stages"
    if stages_dir.is_dir():
        for sdir in sorted(d for d in stages_dir.iterdir() if d.is_dir() and not d.name.startswith(".")):
            serrs = validate_stage_dir(sdir)
            all_errors.extend(serrs)
            if args.check_completeness and not serrs:
                _record_bundle_id(sdir / "stage.json", valid_bundles["stages"], all_errors)
            print(f"[stage:{sdir.name}] {'OK' if not serrs else f'{len(serrs)} errors'}")

    assists_dir = args.generated.parent / "assists"
    if assists_dir.is_dir():
        for adir in sorted(d for d in assists_dir.iterdir() if d.is_dir()):
            aerrs = validate_assist_dir(adir)
            all_errors.extend(aerrs)
            if args.check_completeness and not aerrs:
                _record_bundle_id(adir / "assist.json", valid_bundles["assists"], all_errors)
            print(f"[assist:{adir.name}] {'OK' if not aerrs else f'{len(aerrs)} errors'}")

    ui_dir = args.generated.parent / "ui"
    if ui_dir.is_dir():
        uerrs = validate_ui_dir(ui_dir)
        all_errors.extend(uerrs)
        print(f"[ui] {'OK' if not uerrs else f'{len(uerrs)} errors'}")
    elif args.check_completeness:
        all_errors.append(f"ui: missing generated UI directory {ui_dir}")

    if args.check_completeness:
        all_errors.extend(check_release_completeness(args.generated.parent, valid_bundles))

    if all_errors:
        for e in all_errors:
            print("ERROR:", e)
        sys.exit(1)


if __name__ == "__main__":
    main()
