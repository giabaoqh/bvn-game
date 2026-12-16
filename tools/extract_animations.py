"""Extract animation metadata, skills, transformations, events, pivot, and collision boxes from SWF fighters."""

from __future__ import annotations

import argparse
import concurrent.futures
import hashlib
import json
import pathlib
import re
import struct
import sys
import xml.etree.ElementTree as ET
import zlib

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import swf_timeline

COLLISION_MARKERS = {"bdmn", "AImain"}

# Mechanics implemented natively in the Phase 6A-2+ Rust deterministic simulation & animation core.
# Aligns 1:1 with `tools/audit_character_mechanics.py::MECHANIC_SPECS` (41 Supported, 2 Partial).
NATIVE_SUPPORTED_MECHANICS: set[str] = {
    "setAttack",
    "setSkill1",
    "setSkill2",
    "setZhao1",
    "setZhao2",
    "setZhao3",
    "setBisha",
    "setBishaUP",
    "setBishaSUPER",
    "setBishaAIR",
    "setAttackAIR",
    "setSkillAIR",
    "setDash",
    "setJump",
    "setAirMove",
    "setSteelBody",
    "setTouchFloor",
    "setHitTarget",
    "setHurtAction",
    "addHpPercent",
    "loseHp",
    "loseEnergy",
    "setCross",
    "setDirectToTarget",
    "moveOnce",
    "moveTarget",
    "justHit",
    "justHitToPlay",
    "getTargetState",
    "targetInRange",
    "fire",
    "doWanKai",
    "slowDown",
    "getAttacker",
    "setTargetVelocity",
    "setTargetDamping",
    "stopFollowTarget",
    "setAllAct",
    "setCrossMap",
    "hurtFly",
    "speedUp",
    "moveToTarget",
    "getEnergy",
    "getEnergyOverload",
    "main_mc_gotoAndStop",
}

NATIVE_PARTIAL_MECHANICS: set[str] = {
    "addAttacker",
}

CORE_REQUIRED_LABELS: tuple[str, ...] = (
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
)

KNOWN_POP_METHOD_CTRL: dict[str, str] = {
    # mc_ctrler
    "dash": "mc_ctrler",
    "dashStop": "mc_ctrler",
    "stopMove": "mc_ctrler",
    "idle": "mc_ctrler",
    "endAct": "mc_ctrler",
    "stop": "mc_ctrler",
    "loop": "mc_ctrler",
    "move": "mc_ctrler",
    "movePercent": "mc_ctrler",
    "damping": "mc_ctrler",
    "dampingPercent": "mc_ctrler",
    "fire": "mc_ctrler",
    "addAttacker": "mc_ctrler",
    "moveTarget": "mc_ctrler",
    "setActionSlot": "mc_ctrler",
    "isApplyG": "mc_ctrler",
    "setAttack": "mc_ctrler",
    "setSkill1": "mc_ctrler",
    "setSkill2": "mc_ctrler",
    "setZhao1": "mc_ctrler",
    "setZhao2": "mc_ctrler",
    "setZhao3": "mc_ctrler",
    "setCatch1": "mc_ctrler",
    "setCatch2": "mc_ctrler",
    "setBisha": "mc_ctrler",
    "setBishaUP": "mc_ctrler",
    "setBishaSUPER": "mc_ctrler",
    "setAttackAIR": "mc_ctrler",
    "setSkillAIR": "mc_ctrler",
    "setBishaAIR": "mc_ctrler",
    "setDash": "mc_ctrler",
    "setJump": "mc_ctrler",
    "setAirMove": "mc_ctrler",
    "setSteelBody": "mc_ctrler",
    "setHitTarget": "mc_ctrler",
    "setHurtAction": "mc_ctrler",
    "setTouchFloor": "mc_ctrler",
    "justHitToPlay": "mc_ctrler",
    "addQi": "mc_ctrler",
    "endWanKai": "mc_ctrler",
    "gotoAndPlay": "mc_ctrler",
    "gotoAndStop": "mc_ctrler",
    "hurtFly": "mc_ctrler",
    "setAllAct": "mc_ctrler",
    # fighter_ctrler
    "doWanKai": "fighter_ctrler",
    "justHit": "fighter_ctrler",
    "getTargetState": "fighter_ctrler",
    "targetInRange": "fighter_ctrler",
    "addHpPercent": "fighter_ctrler",
    "loseHp": "fighter_ctrler",
    "loseEnergy": "fighter_ctrler",
    "setTargetApplyG": "fighter_ctrler",
    "setTargetVelocity": "fighter_ctrler",
    "setTargetDamping": "fighter_ctrler",
    "setCross": "fighter_ctrler",
    "setDirectToTarget": "fighter_ctrler",
    "moveOnce": "fighter_ctrler",
    "moveToTarget": "fighter_ctrler",
    # buff_ctrler
    "speedUp": "buff_ctrler",
    # effect_ctrler
    "shadow": "effect_ctrler",
    "endShadow": "effect_ctrler",
    "shine": "effect_ctrler",
    "bisha": "effect_ctrler",
    "endBisha": "effect_ctrler",
    "startShake": "effect_ctrler",
    "slowDown": "effect_ctrler",
}


def resolve_character_io_paths(
    cid: str,
    source_swf: str,
    sprite_id: int | None,
    action_symbol: str | None = None,
    exported_root: pathlib.Path = pathlib.Path("exported"),
) -> dict[str, str]:
    """Resolve script, sprite, and sound directories cleanly from exported/ for any catalog fighter."""
    swf_stem = pathlib.Path(source_swf).stem

    # 1. Scripts directory (`exported/<cid>/scripts` or `exported/<swf_stem>/scripts`)
    scripts_dir = exported_root / swf_stem / "scripts"
    for cand_base in (exported_root / cid, exported_root / swf_stem):
        if (cand_base / "scripts" / "main_mc.as").is_file():
            scripts_dir = cand_base / "scripts"
            break

    # 2. Sprites root & specific raw sprite directory
    sprites_root = exported_root / swf_stem / "sprites"
    if (exported_root / cid / "sprites").is_dir():
        sprites_root = exported_root / cid / "sprites"

    raw_sprite_dir = ""
    if sprite_id is not None:
        search_bases = [
            exported_root / f"{cid}_raw",
            exported_root / cid / "sprites",
            exported_root / swf_stem / "sprites",
        ]
        for base in search_bases:
            if not base.is_dir():
                continue
            exact = base / f"DefineSprite_{sprite_id}"
            if exact.is_dir():
                raw_sprite_dir = exact.as_posix()
                break
            globbed = sorted(base.glob(f"DefineSprite_{sprite_id}_*"))
            if globbed and globbed[0].is_dir():
                raw_sprite_dir = globbed[0].as_posix()
                break
        if not raw_sprite_dir:
            raw_sprite_dir = (sprites_root / f"DefineSprite_{sprite_id}").as_posix()

    # 3. Exported sounds directory
    exported_sounds = exported_root / swf_stem / "sounds"
    if (exported_root / cid / "sounds").is_dir():
        exported_sounds = exported_root / cid / "sounds"

    # 4. Timeline ActionScript file relative to `scripts_dir`
    timeline_script = ""
    if action_symbol and "." in action_symbol:
        timeline_script = action_symbol.replace(".", "/") + ".as"

    return {
        "scripts_dir": scripts_dir.as_posix(),
        "sprites_root": sprites_root.as_posix(),
        "raw_sprite_dir": raw_sprite_dir,
        "exported_sounds": exported_sounds.as_posix(),
        "timeline_script": timeline_script,
    }


def discover_conversion_specs(
    catalog_path: pathlib.Path = pathlib.Path("generated/catalog/character_catalog.json"),
    mechanics_path: pathlib.Path = pathlib.Path("generated/catalog/mechanics_matrix.json"),
    coverage_path: pathlib.Path = pathlib.Path("generated/catalog/animation_coverage.json"),
    fighter_xml: pathlib.Path = pathlib.Path("imported/assets/config/fighter.xml"),
    imported_root: pathlib.Path = pathlib.Path("imported/assets"),
    exported_root: pathlib.Path = pathlib.Path("exported"),
) -> dict[str, dict]:
    """Build conversion specs dynamically for all playable characters from the canonical roster catalog."""
    if catalog_path.is_file():
        catalog = json.loads(catalog_path.read_text(encoding="utf-8"))
    else:
        import audit_character_roster
        catalog, _ = audit_character_roster.build_roster_audit(imported_root=imported_root)

    mech_by_id: dict[str, dict] = {}
    if mechanics_path.is_file():
        mdata = json.loads(mechanics_path.read_text(encoding="utf-8"))
        mech_by_id = {c["id"]: c for c in mdata.get("characters", [])}

    cov_by_id: dict[str, dict] = {}
    if coverage_path.is_file():
        cdata = json.loads(coverage_path.read_text(encoding="utf-8"))
        cov_by_id = {f["id"]: f for f in cdata.get("forms", [])}

    specs: dict[str, dict] = {}
    for entry in catalog.get("playable_fighters", []):
        cid = entry["id"]
        src_swf = entry.get("url") or ""
        start_frame = int(entry.get("start_frame") or 1)
        root_frame = int(entry.get("main_mc_frame") or (start_frame + 1))
        sprite_id = entry.get("action_sprite_id")
        action_sym = entry.get("action_sprite_symbol") or ""
        io_paths = resolve_character_io_paths(
            cid, src_swf, sprite_id, action_sym, exported_root=exported_root
        )
        m_info = mech_by_id.get(cid, {})
        c_info = cov_by_id.get(cid, {})
        stance_sprite_ids = [
            int(f_rec["action_sprite_id"])
            for f_id, f_rec in sorted(cov_by_id.items())
            if f_id.startswith(f"{cid}::") and f_rec.get("action_sprite_id")
        ]
        face_rel = (entry.get("faces") or {}).get("url") or ""
        specs[cid] = {
            "id": cid,
            "name": entry.get("name") or cid,
            "comic_type": entry.get("comic_type", 0),
            "category": entry.get("category", "root_grid_fighter"),
            "source_swf": src_swf,
            "swf_path": (imported_root / src_swf).as_posix() if src_swf else "",
            "start_frame": start_frame,
            "root_frame": root_frame,
            "sprite_id": sprite_id,
            "action_sprite_symbol": action_sym,
            "main_mc_func": f"frame{root_frame}",
            "scripts_dir": io_paths["scripts_dir"],
            "raw_sprite_dir": io_paths["raw_sprite_dir"],
            "sprites_root": io_paths["sprites_root"],
            "exported_sounds": io_paths["exported_sounds"],
            "timeline_script": io_paths["timeline_script"],
            "portrait_path": (imported_root / face_rel).as_posix() if face_rel else None,
            "expected_frames": entry.get("swf_frame_count"),
            "expected_labels": entry.get("swf_label_count"),
            "transformation_targets": list(entry.get("transformation_targets", [])),
            "detected_mechanics": list(m_info.get("detected_mechanics", [])),
            "porting_tier": m_info.get("porting_tier", 4),
            "ckm_probe_markers": list(c_info.get("ckm_probe_markers", [])),
            "special_mc_instances": list(c_info.get("special_mc_instances", [])),
            "stance_sprite_ids": stance_sprite_ids,
            "native_status": entry.get("native_status", "not_ported"),
        }
    return specs


def analyze_character_dependencies(
    cid: str,
    specs: dict[str, dict],
    fighter_by_id: dict[str, ET.Element],
    generated_root: pathlib.Path = pathlib.Path("generated"),
) -> dict:
    """Inspect source files, AS3 scripts, sprites, and mechanics blockers before converting."""
    if cid not in specs:
        return {
            "id": cid,
            "status": "INVALID_SOURCE",
            "convertible_assets": False,
            "blocking_mechanics": [],
            "partial_mechanics": [],
            "missing_dependencies": [f"Unknown character id '{cid}' in catalog"],
            "warnings": [],
        }

    spec = specs[cid]
    missing_deps: list[str] = []
    warnings: list[str] = []
    invalid_reasons: list[str] = []

    if cid not in fighter_by_id:
        invalid_reasons.append(f"Missing fighter.xml config entry for '{cid}'")

    swf_p = pathlib.Path(spec["swf_path"]) if spec["swf_path"] else None
    if not swf_p or not swf_p.is_file():
        invalid_reasons.append(f"Missing source SWF: {spec['swf_path']}")

    if spec.get("sprite_id") is None:
        invalid_reasons.append(f"Missing action sprite mapping for '{cid}'")

    if spec.get("portrait_path") and not pathlib.Path(spec["portrait_path"]).is_file():
        invalid_reasons.append(f"Missing portrait PNG: {spec['portrait_path']}")

    # Check FFDec-exported sources on disk (`scripts/` and `sprites/`)
    scripts_dir = pathlib.Path(spec["scripts_dir"])
    main_mc_path = scripts_dir / "main_mc.as"
    if not main_mc_path.is_file():
        missing_deps.append(f"Missing exported main_mc.as: {main_mc_path.as_posix()}")

    tscript_rel = spec.get("timeline_script") or ""
    tscript_path = scripts_dir / tscript_rel if tscript_rel else None
    if not tscript_path or not tscript_path.is_file():
        sid = spec.get("sprite_id")
        sym_map = index_scripts_by_symbol(scripts_dir) if scripts_dir.is_dir() else {}
        if sid not in sym_map:
            missing_deps.append(
                f"Missing exported timeline script for sprite_id={sid} under {scripts_dir.as_posix()}"
            )

    raw_dir = pathlib.Path(spec["raw_sprite_dir"]) if spec.get("raw_sprite_dir") else None
    if not raw_dir or not raw_dir.is_dir():
        missing_deps.append(
            f"Missing exported sprite frames directory: {spec.get('raw_sprite_dir') or '<unresolved>'}"
        )
    else:
        exp_frames = spec.get("expected_frames") or 0
        if exp_frames > 0 and not (raw_dir / "1.png").is_file():
            missing_deps.append(f"Missing frame PNGs inside {raw_dir.as_posix()}")

    sounds_dir = pathlib.Path(spec["exported_sounds"]) if spec.get("exported_sounds") else None
    if not sounds_dir or not sounds_dir.is_dir():
        warnings.append(f"No exported sounds directory at {spec.get('exported_sounds')}")

    # Check missing transformation target bundles (warning if native target absent unless strict)
    for tid in spec.get("transformation_targets", []):
        if not (generated_root / "characters" / tid / "character.json").is_file():
            warnings.append(f"Transformation target '{tid}' not yet present in generated/characters/")

    # Evaluate unsupported gameplay mechanics & animation pipeline gaps
    detected = set(spec.get("detected_mechanics", []))
    # Refine `slowDown` false-positives when it's only a HitVO key vs actual unimplemented API; both HitVO & effect slowDown are now in NATIVE_SUPPORTED_MECHANICS.
    blocking_mech = sorted(
        m for m in detected if m not in NATIVE_SUPPORTED_MECHANICS and m not in NATIVE_PARTIAL_MECHANICS
    )
    partial_mech = sorted(m for m in detected if m in NATIVE_PARTIAL_MECHANICS)
    # `*ckm` hit-probes (`sbs0ckm`, `bs0ckm`) are now supported via generic `FrameCollision::check_rects` + `check_hit_target_sensor`.
    # `sandMc_entity` (`sandMc`, `flyMode` hover, `cd` cooldown, attacker `setTouchFloor`) is now supported in deterministic simulation.

    if invalid_reasons:
        status = "INVALID_SOURCE"
    elif missing_deps:
        status = "BLOCKED_DEPENDENCY"
    elif blocking_mech:
        status = "BLOCKED_MECHANICS"
    else:
        status = "SUCCESS"

    return {
        "id": cid,
        "tier": spec.get("porting_tier", 4),
        "status": status,
        "convertible_assets": not invalid_reasons and not missing_deps,
        "blocking_mechanics": blocking_mech,
        "partial_mechanics": partial_mech,
        "missing_dependencies": invalid_reasons + missing_deps,
        "warnings": warnings,
    }


def _load_variants_compat() -> dict[str, dict]:
    """Load catalog specs lazily for backwards compatibility with scripts importing `VARIANTS`."""
    try:
        return discover_conversion_specs()
    except Exception:
        return {}


VARIANTS: dict[str, dict] = _load_variants_compat()

ATTACKER_METHODS = {
    "move",
    "damping",
    "endAct",
    "removeSelf",
    "stop",
    "gotoAndPlay",
    "gotoAndStop",
    "setTouchFloor",
    "setHitTarget",
    "moveToTarget",
    "stopFollowTarget",
    "setCrossMap",
    "setTargetVelocity",
    "setTargetDamping",
    "setTargetApplyG",
}


def is_collision_marker(name: str | None) -> bool:
    if not name:
        return False
    return name in COLLISION_MARKERS or name.endswith("atm") or name.endswith("ckm")


def parse_fighter_xml_index(
    fighter_xml_path: pathlib.Path,
) -> tuple[dict[str, ET.Element], dict[tuple[str, int], str]]:
    """Parse fighter.xml once -> (by_id, (source_swf_url, start_frame) -> id)."""
    text = fighter_xml_path.read_text(encoding="utf-8", errors="replace")
    cleaned = re.sub(r"<!--.*?-->", "", text, flags=re.DOTALL)
    xml_root = ET.fromstring(cleaned)
    by_id: dict[str, ET.Element] = {}
    by_swf_frame: dict[tuple[str, int], str] = {}
    for node in xml_root.findall("fighter"):
        fid = node.get("id")
        if not fid:
            continue
        by_id[fid] = node
        file_el = node.find("file")
        if file_el is not None:
            url = (file_el.get("url") or "").strip()
            sf_raw = (file_el.get("startFrame") or "").strip()
            if url and sf_raw.isdigit():
                by_swf_frame[(url, int(sf_raw))] = fid
    return by_id, by_swf_frame


def index_scripts_by_symbol(scripts_dir: pathlib.Path) -> dict[int, pathlib.Path]:
    """Map embedded SWF symbol ID -> exported .as script path."""
    result: dict[int, pathlib.Path] = {}
    if not scripts_dir.is_dir():
        return result
    for p in sorted(scripts_dir.rglob("*.as")):
        text = p.read_text(encoding="utf-8", errors="replace")
        m = re.search(r'symbol="symbol(\d+)"', text)
        if m:
            result[int(m.group(1))] = p
    return result


def parse_define_actions(main_mc_path: pathlib.Path, func_name: str) -> list[dict]:
    """Parse this.defineAction("id", {...}) calls inside a specific frame function."""
    text = main_mc_path.read_text(encoding="utf-8", errors="replace")
    m_start = re.search(rf"internal function {re.escape(func_name)}\(\)\s*:\s*\*", text)
    if not m_start:
        return []
    m_end = re.search(r"\n\s*internal function frame\d+\(", text[m_start.end() :])
    block = (
        text[m_start.end() : m_start.end() + m_end.start()]
        if m_end
        else text[m_start.end() :]
    )

    skills: list[dict] = []
    pattern = re.compile(
        r'this\.defineAction\("([^"]+)"\s*,\s*\{([^}]+)\}\s*\)\s*;',
        re.DOTALL,
    )
    for m in pattern.finditer(block):
        action_id = m.group(1)
        body = m.group(2)
        skill: dict = {"id": action_id}
        for kv in re.finditer(r'"([^"]+)"\s*:\s*([^,\n]+)', body):
            k = kv.group(1)
            v_raw = kv.group(2).strip()
            if v_raw == "true":
                v: object = True
            elif v_raw == "false":
                v = False
            else:
                try:
                    v = int(v_raw)
                except ValueError:
                    try:
                        v = float(v_raw)
                    except ValueError:
                        v = v_raw.strip('"')
            skill[k] = v
        skills.append(skill)
    return skills


def parse_movement_stats(main_mc_path: pathlib.Path, func_name: str) -> dict:
    """Extract speed, jumpPower, heavy, and defenseType assigned on $fighter_ctrler in main_mc.as."""
    text = main_mc_path.read_text(encoding="utf-8", errors="replace")
    m_start = re.search(rf"internal function {re.escape(func_name)}\(\)\s*:\s*\*", text)
    stats: dict = {
        "speed": 6.0,
        "jump_power": 15.0,
        "heavy": 2.0,
        "jump_times": 2,
        "air_hit_times": 1,
        "defense_type": 0,
    }
    if not m_start:
        return stats
    m_end = re.search(r"\n\s*internal function frame\d+\(", text[m_start.end() :])
    block = (
        text[m_start.end() : m_start.end() + m_end.start()]
        if m_end
        else text[m_start.end() :]
    )
    for as_key, out_key in (("speed", "speed"), ("jumpPower", "jump_power"), ("heavy", "heavy")):
        m = re.search(rf"\$fighter_ctrler\.{as_key}\s*=\s*([0-9]+(?:\.[0-9]+)?)\s*;", block)
        if m:
            stats[out_key] = float(m.group(1))
    m_def = re.search(r"\$fighter_ctrler\.defenseType\s*=\s*(\d+)\s*;", block)
    if m_def:
        stats["defense_type"] = int(m_def.group(1))
    return stats


def _find_balanced_parens(text: str, open_pos: int) -> tuple[str, int] | None:
    """Return `(inside_text, close_pos)` matching `text[open_pos] == '('`."""
    if open_pos >= len(text) or text[open_pos] != "(":
        return None
    depth = 0
    in_quote: str | None = None
    escape = False
    i = open_pos
    while i < len(text):
        ch = text[i]
        if escape:
            escape = False
        elif ch == "\\" and in_quote is not None:
            escape = True
        elif ch in ('"', "'"):
            if in_quote is None:
                in_quote = ch
            elif in_quote == ch:
                in_quote = None
        elif in_quote is None:
            if ch == "(":
                depth += 1
            elif ch == ")":
                depth -= 1
                if depth == 0:
                    return text[open_pos + 1 : i], i
        i += 1
    return None


def _parse_args_list(raw: str) -> list[str]:
    """Split AS3 call arguments on top-level commas, preserving nested `{...}` literals."""
    args: list[str] = []
    cur: list[str] = []
    depth = 0
    in_quote: str | None = None
    escape = False
    for ch in raw:
        if escape:
            cur.append(ch)
            escape = False
            continue
        if ch == "\\" and in_quote is not None:
            cur.append(ch)
            escape = True
            continue
        if ch in ('"', "'"):
            if in_quote is None:
                in_quote = ch
            elif in_quote == ch:
                in_quote = None
            cur.append(ch)
            continue
        if in_quote is None:
            if ch in "{[(":
                depth += 1
            elif ch in "}])":
                depth = max(0, depth - 1)
            elif ch == "," and depth == 0:
                item = "".join(cur).strip()
                if item:
                    args.append(_normalize_arg_token(item))
                cur = []
                continue
        cur.append(ch)
    tail = "".join(cur).strip()
    if tail:
        args.append(_normalize_arg_token(tail))
    return args


def _normalize_arg_token(token: str) -> str:
    if token.startswith("{") and token.endswith("}"):
        return re.sub(r"\s+", " ", token).strip()
    return token.strip().strip('"').strip("'")


def _extract_pre_call_pushes(prefix: str) -> list[str]:
    """Extract literal / object expressions pushed onto stack before a call site."""
    pushes: list[str] = []
    for m in re.finditer(r"§§push\s*\(", prefix):
        bal = _find_balanced_parens(prefix, m.end() - 1)
        if bal is None:
            continue
        expr = bal[0].strip()
        if any(tok in expr for tok in ("this", "parent", "§§", "_ctrler", "_temp_")):
            continue
        pushes.append(expr)
    # Handle FFDec trailing bare literal expression statements (e.g. `10;\n §§pop().addQi(§§pop());`)
    tail_lit = re.search(
        r"(?:^|\n|\})\s*(-?\d+(?:\.\d+)?|\"[^\"]*\"|'[^']*'|true|false|null)\s*;\s*$",
        prefix,
    )
    if tail_lit and not pushes:
        pushes.append(tail_lit.group(1).strip())
    elif tail_lit and prefix.rstrip().endswith(tail_lit.group(0).strip()):
        lit = tail_lit.group(1).strip()
        if not pushes or pushes[-1] != lit:
            pushes.append(lit)
    return pushes


_OBJECT_ARG_KEYS = {
    "x",
    "y",
    "hold",
    "hits",
    "hp",
    "start",
    "add",
    "min",
    "max",
    "moveToTarget",
    "followTarget",
    "offset",
    "applyG",
    "range",
    "followmc",
    "speed",
}
_OUTER_NESTED_OBJECT_KEYS = {"x", "y", "speed"}
_NESTED_SUBOBJECT_KEYS = {
    "moveToTarget",
    "followTarget",
    "offset",
    "range",
    "start",
    "add",
    "min",
    "max",
    "x",
    "y",
}


def _try_reconstruct_kv_object(items: list[str]) -> str | None:
    if len(items) < 2:
        return None
    first_k = items[0].strip().strip('"').strip("'")
    if first_k not in _OBJECT_ARG_KEYS:
        return None
    pairs: list[str] = []
    i = 0
    while i < len(items):
        k = items[i].strip().strip('"').strip("'")
        if k not in _OBJECT_ARG_KEYS:
            return None
        if (
            k in _OUTER_NESTED_OBJECT_KEYS
            and i + 2 < len(items)
            and items[i + 1].strip().strip('"').strip("'") in _NESTED_SUBOBJECT_KEYS
        ):
            sub_pairs: list[str] = []
            j = i + 1
            while j < len(items) and items[j].strip().strip('"').strip("'") in _NESTED_SUBOBJECT_KEYS:
                sk = items[j].strip().strip('"').strip("'")
                if j + 1 < len(items):
                    sv = re.sub(r"\s+", " ", items[j + 1].strip())
                    sub_pairs.append(f'"{sk}":{sv}')
                    j += 2
                else:
                    sub_pairs.append(f'"{sk}":0')
                    j += 1
            pairs.append(f'"{k}":{{ {", ".join(sub_pairs)} }}')
            i = j
        elif i + 1 < len(items):
            v = re.sub(r"\s+", " ", items[i + 1].strip())
            pairs.append(f'"{k}":{v}')
            i += 2
        else:
            # Dangling final object key stripped by FFDec opaque control flow (e.g. `"hits": 1`)
            default_val = "1" if k == "hits" else "0"
            pairs.append(f'"{k}":{default_val}')
            i += 1
    return "{ " + ", ".join(pairs) + " }"


def _resolve_obfuscated_raw_args(body: str, call_pos: int, raw_args: str) -> str:
    """Resolve `§§pop()` and `var _temp_N = §§pop()` placeholders from preceding `§§push(...)` literals."""
    prefix = body[:call_pos]
    temp_map: dict[str, str] = {}
    if "_temp_" in raw_args:
        # Resolve `var _temp_N:* = §§pop();` AND direct `var _temp_N:* = <rhs>;`
        pop_assigns = list(re.finditer(r"var\s+(_temp_\d+)\s*(?::\s*[^=]+)?=\s*§§pop\(\)\s*;", prefix))
        if pop_assigns:
            pushes_before = _extract_pre_call_pushes(prefix[: pop_assigns[0].start()])
            for am in pop_assigns:
                if pushes_before:
                    temp_map[am.group(1)] = pushes_before[-1]
        for dam in re.finditer(r"var\s+(_temp_\d+)\s*(?::\s*[^=]+)?=\s*([^;\n]+)\s*;", prefix):
            tname = dam.group(1)
            rhs = dam.group(2).strip()
            if tname not in temp_map and "§§pop()" not in rhs:
                temp_map[tname] = rhs
        if temp_map:
            raw_args = re.sub(
                r"\b(_temp_\d+)\b",
                lambda mm: temp_map.get(mm.group(1), mm.group(1)),
                raw_args,
            )

    raw_args = re.sub(
        r'\(\s*("[^"]+"|\'[^\']+\')\s*\)\s*:',
        lambda mm: f'"{mm.group(1).strip(chr(34)).strip(chr(39))}":',
        raw_args,
    )
    if "§§pop()" not in raw_args:
        return raw_args
    value_pushes = _extract_pre_call_pushes(prefix)
    has_null_tail = bool(re.search(r",\s*null\s*$", raw_args))
    pop_slots = len(re.findall(r"\(\s*§§pop\(\)\s*\)|§§pop\(\)", raw_args))
    if not has_null_tail and pop_slots > 0 and len(value_pushes) > pop_slots:
        # Keep leftover pushes when reconstructing nested `(§§pop()):null` objects
        if not re.search(r"\{\s*\(\s*§§pop\(\)\s*\)\s*:\s*null", raw_args):
            value_pushes = value_pushes[-pop_slots:]
    idx = 0

    def _repl(match: re.Match[str]) -> str:
        nonlocal idx
        if idx >= len(value_pushes):
            return match.group(0)
        val = value_pushes[idx]
        idx += 1
        # If matched `(§§pop()):`, strip outer parens so key becomes `"x":` valid JSON-like key
        if match.group(0).startswith("("):
            return val if val.startswith('"') else f'"{val.strip(chr(39))}"'
        return val

    # Match `(§§pop())` object-key placeholders or bare `§§pop()` tokens left-to-right
    resolved = re.sub(r"\(\s*§§pop\(\)\s*\)|§§pop\(\)", _repl, raw_args)
    # Reconstruct `fire(name, null)` or `addAttacker(name, {"x": null, "applyG": false})`
    if resolved.strip().endswith(",null") or resolved.strip().endswith(", null"):
        leftover = value_pushes[idx:]
        obj_str = _try_reconstruct_kv_object(leftover)
        if obj_str:
            resolved = re.sub(r",\s*null\s*$", f", {obj_str}", resolved)
    elif leftover := value_pushes[idx:]:
        null_key_m = re.search(r'\{\s*"(\w+)"\s*:\s*null(\s*,[^}]*)?\}', resolved)
        if null_key_m:
            obj_key = null_key_m.group(1)
            extra = null_key_m.group(2) or ""
            # Clean incomplete trailing `"range", "0"` from FFDec opaque jump
            cleaned = list(leftover)
            if len(cleaned) >= 2 and cleaned[-2].strip('"').strip("'") == "range" and re.fullmatch(r"-?\d+", cleaned[-1].strip()):
                cleaned = cleaned[:-2]
            sub_obj = _try_reconstruct_kv_object([f'"{obj_key}"', *cleaned])
            if sub_obj:
                if extra:
                    sub_obj = sub_obj[:-1] + extra + " }"
                resolved = resolved[: null_key_m.start()] + sub_obj + resolved[null_key_m.end() :]
    return resolved


def _find_balanced_delims(text: str, open_pos: int, open_ch: str, close_ch: str) -> tuple[str, int] | None:
    """Return `(inside_text, close_pos)` matching `text[open_pos] == open_ch` while ignoring strings & comments."""
    if open_pos >= len(text) or text[open_pos] != open_ch:
        return None
    depth = 0
    in_quote: str | None = None
    escape = False
    i = open_pos
    n = len(text)
    while i < n:
        ch = text[i]
        if escape:
            escape = False
        elif ch == "\\" and in_quote is not None:
            escape = True
        elif in_quote is not None:
            if ch == in_quote:
                in_quote = None
        elif ch == "/" and i + 1 < n and text[i + 1] == "/":
            nl = text.find("\n", i + 2)
            i = n if nl == -1 else nl
            continue
        elif ch == "/" and i + 1 < n and text[i + 1] == "*":
            end_c = text.find("*/", i + 2)
            i = n if end_c == -1 else end_c + 2
            continue
        elif ch in ('"', "'"):
            in_quote = ch
        elif ch == open_ch:
            depth += 1
        elif ch == close_ch:
            depth -= 1
            if depth == 0:
                return text[open_pos + 1 : i], i
        i += 1
    return None


def _is_opaque_decoy_condition(cond_str: str, block_str: str) -> bool:
    """Detect FFDec dead-code constant/undefined obfuscation blocks without reachable controller calls."""
    if cond_str.strip() in ("sw == true", "sw === true"):
        return True
    real_markers = (
        "$mc_ctrler",
        "$fighter_ctrler",
        "$attacker_ctrler",
        "$effect_ctrler",
        "$voice_ctrler",
        "gotoAndPlay",
        "gotoAndStop",
        ".stop(",
        "justHit",
        "targetInRange",
        "getTargetState",
        "CDOK",
        "getEnergy",
        "getEnergyOverload",
        "this.beHit",
        "selfState",
        ".actionState",
        "$fighter_ctrler.speed",
        "isInAir",
    )
    if any(m in cond_str or m in block_str for m in real_markers):
        return False
    # Dead-code decoy if condition is purely constant/opaque literals or `§§pop()` isn't consumed as boolean branch
    return "§§pop()" not in cond_str


def _combine_and(lhs: dict | None, rhs: dict | None) -> dict | None:
    if lhs is None:
        return rhs
    if rhs is None:
        return lhs
    parts: list[dict] = []
    for item in (lhs, rhs):
        if item.get("kind") == "and":
            parts.extend(item["exprs"])
        else:
            parts.append(item)
    return {"kind": "and", "exprs": parts}


def _negate_cond(expr: dict) -> dict:
    if expr.get("kind") == "not":
        return expr["expr"]
    return {"kind": "not", "expr": expr}


def _split_top_level_bool(expr: str, op: str) -> list[str]:
    """Split `expr` by top-level `&&` or `||` outside parens/brackets/quotes."""
    parts: list[str] = []
    depth = 0
    in_quote: str | None = None
    escape = False
    start = 0
    i = 0
    n = len(expr)
    while i < n:
        ch = expr[i]
        if escape:
            escape = False
        elif ch == "\\" and in_quote is not None:
            escape = True
        elif in_quote is not None:
            if ch == in_quote:
                in_quote = None
        elif ch in ('"', "'"):
            in_quote = ch
        elif ch in "([{":
            depth += 1
        elif ch in ")]}":
            depth = max(0, depth - 1)
        elif depth == 0 and expr.startswith(op, i):
            parts.append(expr[start:i].strip())
            i += len(op)
            start = i
            continue
        i += 1
    parts.append(expr[start:].strip())
    return [p for p in parts if p]


def _strip_outer_parens(expr: str) -> str:
    s = expr.strip()
    while s.startswith("(") and s.endswith(")"):
        bal = _find_balanced_delims(s, 0, "(", ")")
        if bal is not None and bal[1] == len(s) - 1:
            s = bal[0].strip()
        else:
            break
    return s


def _parse_range_pair_fp(raw_arr: str) -> tuple[int | None, int | None]:
    raw = raw_arr.strip()
    if not raw or raw == "null":
        return (None, None)
    inner = raw.lstrip("[").rstrip("]")
    nums: list[int] = []
    for item in inner.split(","):
        tok = item.strip()
        if not tok:
            continue
        nums.append(int(round(float(tok) * 256.0)))
    if len(nums) >= 2:
        return (nums[0], nums[1])
    return (None, None)


def _is_tautological_target_exists_check(raw_part: str) -> bool:
    s = _strip_outer_parens(raw_part)
    return bool(
        re.fullmatch(
            r"(?:Boolean\s*\(\s*)?(?:[\w$.()§§]+\.)?target\s*\)?",
            s,
        )
    )


def _parse_as3_condition_expr(
    cond_raw: str,
    prefix_text: str,
    cond_push_stack: list[str],
    local_cond_vars: dict[str, str] | None = None,
    attacker_aliases: dict[str, str] | None = None,
    attacker_hit_cond: dict | None = None,
) -> dict:
    """Parse an AS3 boolean condition AST into typed `ConditionExpr` JSON."""
    s = _strip_outer_parens(cond_raw)
    pop_count = s.count("§§pop()")
    if pop_count > 0 and len(cond_push_stack) >= pop_count and s != "§§pop()" and "§§pop()." not in s:
        # Substitute `§§push(lhs); §§push(rhs); ... §§pop() == §§pop()` in order
        tail_pushes = cond_push_stack[-pop_count:]
        del cond_push_stack[-pop_count:]
        it = iter(tail_pushes)
        s = re.sub(r"§§pop\(\)", lambda _: next(it), s)
        s = _strip_outer_parens(s)
    elif s == "§§pop()" and cond_push_stack:
        s = _strip_outer_parens(cond_push_stack.pop())
    if local_cond_vars:
        norm_key = "this." + s.split(".", 1)[1] if s.startswith("§§pop().") else s
        if s in local_cond_vars:
            s = _strip_outer_parens(local_cond_vars[s])
        elif norm_key in local_cond_vars:
            s = _strip_outer_parens(local_cond_vars[norm_key])
        else:
            s = re.sub(
                r"\b(_temp_\d+|_loc\d+_)\b",
                lambda mm: local_cond_vars.get(mm.group(1), mm.group(1)),
                s,
            )

    or_parts = _split_top_level_bool(s, "||")
    if len(or_parts) > 1:
        return {
            "kind": "or",
            "exprs": [
                _parse_as3_condition_expr(
                    p,
                    prefix_text,
                    cond_push_stack,
                    local_cond_vars,
                    attacker_aliases,
                    attacker_hit_cond,
                )
                for p in or_parts
            ],
        }

    and_parts = _split_top_level_bool(s, "&&")
    if len(and_parts) > 1:
        filtered = [p for p in and_parts if not _is_tautological_target_exists_check(p)]
        if len(filtered) == 1:
            return _parse_as3_condition_expr(
                filtered[0],
                prefix_text,
                cond_push_stack,
                local_cond_vars,
                attacker_aliases,
                attacker_hit_cond,
            )
        if filtered:
            return {
                "kind": "and",
                "exprs": [
                    _parse_as3_condition_expr(
                        p,
                        prefix_text,
                        cond_push_stack,
                        local_cond_vars,
                        attacker_aliases,
                        attacker_hit_cond,
                    )
                    for p in filtered
                ],
            }

    if s.startswith("!") and not s.startswith("!="):
        inner = _parse_as3_condition_expr(
            s[1:],
            prefix_text,
            cond_push_stack,
            local_cond_vars,
            attacker_aliases,
            attacker_hit_cond,
        )
        return _negate_cond(inner)

    if s in ("flyMode", "this.flyMode"):
        return {"kind": "var_cmp", "name": "flyMode", "op": "eq", "value": 1}

    # Attacker-internal `isHit` / `hitTarget` boolean checks bound from earlier `justHit(...)`
    if attacker_hit_cond is not None and re.fullmatch(
        r"(?:Boolean\s*\(\s*)?(?:[\w$.()§§]+\.)?(?:isHit|hitTarget)\s*\)?",
        s,
    ):
        return dict(attacker_hit_cond)

    # Match `justHit(hit_id [, include_defense])`
    jh_m = re.search(r"\bjustHit\s*\(", s)
    if jh_m:
        bal = _find_balanced_delims(s, jh_m.end() - 1, "(", ")")
        if bal is not None and jh_m.start() == s.find(jh_m.group(0)):
            resolved_raw = _resolve_obfuscated_raw_args(prefix_text, len(prefix_text), bal[0])
            args = _parse_args_list(resolved_raw) if resolved_raw.strip() else []
            if args:
                inc_def = len(args) > 1 and args[1].lower() == "true"
                return {
                    "kind": "just_hit",
                    "hit_id": args[0],
                    "include_defense": inc_def,
                }

    # Match `targetInRange(x_arr [, y_arr])`
    tir_m = re.search(r"\btargetInRange\s*\(", s)
    if tir_m:
        bal = _find_balanced_delims(s, tir_m.end() - 1, "(", ")")
        if bal is not None:
            resolved_raw = _resolve_obfuscated_raw_args(prefix_text, len(prefix_text), bal[0])
            args = _parse_args_list(resolved_raw) if resolved_raw.strip() else []
            x_min, x_max = _parse_range_pair_fp(args[0]) if len(args) >= 1 else (None, None)
            y_min, y_max = _parse_range_pair_fp(args[1]) if len(args) >= 2 else (None, None)
            return {
                "kind": "target_in_range",
                "x_min_fp": x_min,
                "x_max_fp": x_max,
                "y_min_fp": y_min,
                "y_max_fp": y_max,
            }

    # Match `getAttacker("name")`
    ga_m = re.match(
        r"^(?:Boolean\s*\(\s*)?(?:[\w$.()§§]+\.)?getAttacker\s*\(\s*([^)]+)\s*\)\s*\)?$",
        s,
    )
    if ga_m:
        att_name = _normalize_arg_token(
            _resolve_obfuscated_raw_args(prefix_text, len(prefix_text), ga_m.group(1))
        )
        if att_name:
            return {"kind": "has_attacker", "name": att_name}

    # Match bound attacker alias `this.zz` / `this.bsmc` / `this.tu` / `Boolean(§§pop().fenshen1)`
    if attacker_aliases:
        alias_clean = re.sub(r"^Boolean\s*\(\s*|\s*\)$", "", s).strip()
        alias_short = alias_clean.split(".")[-1]
        if alias_clean in attacker_aliases:
            return {"kind": "has_attacker", "name": attacker_aliases[alias_clean]}
        if alias_short in attacker_aliases:
            return {"kind": "has_attacker", "name": attacker_aliases[alias_short]}

    # Match `getTargetSP().getCurrentTarget().isInAir` (= SELF `is_in_air`, FighterCtrler.as:197)
    if re.fullmatch(
        r"(?:Boolean\s*\(\s*)?(?:[\w$.()§§]+\.)?getTargetSP\s*\(\s*\)\s*\.\s*getCurrentTarget\s*\(\s*\)\s*\.\s*isInAir\s*\)?",
        s,
    ):
        return {"kind": "fighter_is_in_air"}

    # Match `target.isInAir`
    if re.fullmatch(
        r"(?:Boolean\s*\(\s*)?(?:[\w$.()§§]+\.)?(?:target|getTargetSP\s*\(\s*\))\s*\.\s*isInAir\s*\)?",
        s,
    ):
        return {"kind": "target_is_in_air"}

    # Match `getEnergyOverload()`
    if re.fullmatch(
        r"(?:Boolean\s*\(\s*)?(?:[\w$.()§§]+\.)?getEnergyOverload\s*\(\s*\)\s*\)?",
        s,
    ):
        return {"kind": "fighter_energy_overload"}

    # Match `this.beHit` (internal stance hit flag)
    if re.fullmatch(r"(?:Boolean\s*\(\s*)?(?:this\.)?beHit\s*\)?", s):
        return {"kind": "fighter_be_hit"}

    # Match `parent.speedbuff`
    if re.fullmatch(r"(?:Boolean\s*\(\s*)?(?:[\w$.()§§]+\.)?speedbuff\s*\)?", s):
        return {"kind": "speed_buff_active"}

    op_map = {"==": "eq", "===": "eq", "!=": "ne", "!==": "ne", "<": "lt", "<=": "le", ">": "gt", ">=": "ge"}
    flip_map = {"eq": "eq", "ne": "ne", "lt": "gt", "le": "ge", "gt": "lt", "ge": "le"}

    # Match `this.selfState <op> <int>` or `this.self.actionState <op> <int>` (attacker owner state check)
    oas_m = re.match(
        r"^(?:[\w$.()§§]+\.)?(?:selfState|self\.actionState)\s*(===|!==|==|!=|<=|>=|<|>)\s*(-?\d+)$",
        s,
    )
    if oas_m:
        return {
            "kind": "owner_action_state_cmp",
            "op": op_map[oas_m.group(1)],
            "value": int(oas_m.group(2)),
        }
    oas_rev = re.match(
        r"^(-?\d+)\s*(===|!==|==|!=|<=|>=|<|>)\s*(?:[\w$.()§§]+\.)?(?:selfState|self\.actionState)$",
        s,
    )
    if oas_rev:
        return {
            "kind": "owner_action_state_cmp",
            "op": flip_map[op_map[oas_rev.group(2)]],
            "value": int(oas_rev.group(1)),
        }

    # Match `parent.$fighter_ctrler.speed <op> <num>`
    fsp_m = re.match(
        r"^(?:[\w$.()§§]+\.)?\$fighter_ctrler\.speed\s*(===|!==|==|!=|<=|>=|<|>)\s*(-?\d+(?:\.\d+)?)$",
        s,
    )
    if fsp_m:
        return {
            "kind": "fighter_speed_cmp",
            "op": op_map[fsp_m.group(1)],
            "value_fp": int(round(float(fsp_m.group(2)) * 256.0)),
        }

    # Match `getTargetState() <op> <int>` or `<int> <op> getTargetState()`
    gts_m = re.match(
        r"^(?:[\w$.()§§]+\.)?(?:getTargetState\s*\(\s*\)|getTargetSP\s*\(\s*\)\s*\.\s*actionState)\s*(===|!==|==|!=|<=|>=|<|>)\s*(-?\d+)$",
        s,
    )
    if gts_m:
        return {
            "kind": "target_state_cmp",
            "op": op_map[gts_m.group(1)],
            "value": int(gts_m.group(2)),
        }
    gts_rev = re.match(
        r"^(-?\d+)\s*(===|!==|==|!=|<=|>=|<|>)\s*(?:[\w$.()§§]+\.)?(?:getTargetState\s*\(\s*\)|getTargetSP\s*\(\s*\)\s*\.\s*actionState)$",
        s,
    )
    if gts_rev:
        return {
            "kind": "target_state_cmp",
            "op": flip_map[op_map[gts_rev.group(2)]],
            "value": int(gts_rev.group(1)),
        }

    # Match `getTargetSP().qi <op> <int>`
    tqi_m = re.match(
        r"^(?:[\w$.()§§]+\.)?getTargetSP\s*\(\s*\)\s*\.\s*qi\s*(===|!==|==|!=|<=|>=|<|>)\s*(-?\d+)$",
        s,
    )
    if tqi_m:
        return {
            "kind": "target_qi_cmp",
            "op": op_map[tqi_m.group(1)],
            "value": int(tqi_m.group(2)),
        }
    tqi_rev = re.match(
        r"^(-?\d+)\s*(===|!==|==|!=|<=|>=|<|>)\s*(?:[\w$.()§§]+\.)?getTargetSP\s*\(\s*\)\s*\.\s*qi$",
        s,
    )
    if tqi_rev:
        return {
            "kind": "target_qi_cmp",
            "op": flip_map[op_map[tqi_rev.group(2)]],
            "value": int(tqi_rev.group(1)),
        }

    # Match `energy <op> <number>` or `getEnergy() <op> <number>`
    en_m = re.match(
        r"^(?:[\w$.()§§]+\.)?(?:getEnergy\s*\(\s*\)|energy|\$fighter_ctrler\.energy)\s*(===|!==|==|!=|<=|>=|<|>)\s*(-?\d+(?:\.\d+)?)$",
        s,
    )
    if en_m:
        return {
            "kind": "fighter_energy_cmp",
            "op": op_map[en_m.group(1)],
            "value_fp": int(round(float(en_m.group(2)) * 256.0)),
        }
    en_rev = re.match(
        r"^(-?\d+(?:\.\d+)?)\s*(===|!==|==|!=|<=|>=|<|>)\s*(?:[\w$.()§§]+\.)?(?:getEnergy\s*\(\s*\)|energy|\$fighter_ctrler\.energy)$",
        s,
    )
    if en_rev:
        return {
            "kind": "fighter_energy_cmp",
            "op": flip_map[op_map[en_rev.group(2)]],
            "value_fp": int(round(float(en_rev.group(1)) * 256.0)),
        }

    # Match `parent.$fighter_ctrler.hp <op> <int>` / `<int> <op> ...hp`
    fhp_m = re.match(
        r"^(?:[\w$.()§§]+\.)?\$fighter_ctrler\.hp\s*(===|!==|==|!=|<=|>=|<|>)\s*(-?\d+)$",
        s,
    )
    if fhp_m:
        return {
            "kind": "fighter_hp_cmp",
            "op": op_map[fhp_m.group(1)],
            "value": int(fhp_m.group(2)),
        }
    fhp_rev = re.match(
        r"^(-?\d+)\s*(===|!==|==|!=|<=|>=|<|>)\s*(?:[\w$.()§§]+\.)?\$fighter_ctrler\.hp$",
        s,
    )
    if fhp_rev:
        return {
            "kind": "fighter_hp_cmp",
            "op": flip_map[op_map[fhp_rev.group(2)]],
            "value": int(fhp_rev.group(1)),
        }

    # Match timeline variable comparison: `(?:parent|this).(yh|dist|loops|Loop_num) <op> <int>`
    var_m = re.match(
        r"^(?:[\w$.()§§]+\.)?(yh|dist|loops|Loop_num)\s*(===|!==|==|!=|<=|>=|<|>)\s*(-?\d+)$",
        s,
    )
    if var_m:
        return {
            "kind": "var_cmp",
            "name": var_m.group(1),
            "op": op_map[var_m.group(2)],
            "value": int(var_m.group(3)),
        }
    var_rev = re.match(
        r"^(-?\d+)\s*(===|!==|==|!=|<=|>=|<|>)\s*(?:[\w$.()§§]+\.)?(yh|dist|loops|Loop_num)$",
        s,
    )
    if var_rev:
        return {
            "kind": "var_cmp",
            "name": var_rev.group(3),
            "op": flip_map[op_map[var_rev.group(2)]],
            "value": int(var_rev.group(1)),
        }

    return {"kind": "unknown_unsupported", "raw": s}


def _collect_pushes_in_gap(
    gap_text: str,
    cond_push_stack: list[str],
    local_cond_vars: dict[str, str],
) -> None:
    """Track `§§push(...)` stack predicates/operands & boolean local bindings (`this.justHit = ...`)."""
    pred_tokens = (
        "justHit(",
        "targetInRange(",
        "getTargetState(",
        "getTargetSP().qi",
        "$fighter_ctrler.hp",
        "$fighter_ctrler.speed",
        "getEnergy(",
        "getEnergyOverload(",
        "this.beHit",
        "selfState",
        ".actionState",
        ".energy",
        ".isInAir",
        ".speedbuff",
        ".yh",
        ".dist",
        ".loops",
        ".Loop_num",
        "flyMode",
    )
    for pm in re.finditer(r"§§push\s*\(", gap_text):
        bal = _find_balanced_delims(gap_text, pm.end() - 1, "(", ")")
        if bal is None:
            continue
        expr = bal[0].strip()
        if (
            any(tok in expr for tok in pred_tokens)
            or expr in ("this.target", "§§pop().target")
            or (cond_push_stack and re.fullmatch(r"-?\d+(?:\.\d+)?", expr))
        ):
            cond_push_stack.append(expr)
    for lm in re.finditer(
        r"var\s+(_loc\d+_)\s*(?::\s*[\w*]+)?\s*=\s*int\s*\(\s*(?:[\w$.()§§]+\.)?(loops|dist|yh|Loop_num)\s*\+\s*1\s*\)\s*;",
        gap_text,
    ):
        local_cond_vars[lm.group(1)] = f"this.{lm.group(2)}"
    for am in re.finditer(
        r"(?:var\s+|)(this\.[A-Za-z_]\w*|_loc\d+_|_temp_\d+)\s*(?::\s*[\w*]+)?\s*=\s*([^\n;]+)\s*;",
        gap_text,
    ):
        var_name = am.group(1).strip()
        rhs = am.group(2).strip()
        if var_name == "this.justHit" and "justHit(" in rhs:
            local_cond_vars[var_name] = rhs
            continue
        if var_name in local_cond_vars:
            continue
        if rhs in local_cond_vars:
            local_cond_vars[var_name] = local_cond_vars[rhs]
        elif any(tok in rhs for tok in pred_tokens):
            local_cond_vars[var_name] = rhs


def _extract_events_from_gap(
    full_body: str,
    gap_start: int,
    gap_end: int,
    ambient_cond: dict | None,
    is_attacker: bool,
    attacker_aliases: dict[str, str] | None = None,
    num_var_defaults: dict[str, str] | None = None,
    num_var_cond_overrides: dict[str, list[tuple[dict, str]]] | None = None,
) -> list[dict]:
    """Extract controller/timeline calls within `full_body[gap_start:gap_end]` with optional `condition`."""
    gap = full_body[gap_start:gap_end]
    evts: list[dict] = []
    seen_spans: set[int] = set()

    def _attach(ev: dict, cond_override: dict | None = None) -> dict:
        c = cond_override if cond_override is not None else ambient_cond
        if c is not None:
            ev["condition"] = c
        return ev

    # Exclude calls embedded directly inside `§§push(<predicate>)` statements when they are pushed conditions
    push_predicate_ranges: list[tuple[int, int]] = []
    for pm in re.finditer(r"§§push\s*\(", gap):
        bal = _find_balanced_delims(gap, pm.end() - 1, "(", ")")
        if bal is not None and any(
            k in bal[0]
            for k in (
                "justHit(",
                "targetInRange(",
                "getTargetState(",
                "getTargetSP().qi",
                "$fighter_ctrler.hp",
                "$fighter_ctrler.speed",
                "getEnergy(",
                "getEnergyOverload(",
                ".energy",
                ".yh",
                ".dist",
                ".loops",
            )
        ):
            push_predicate_ranges.append((pm.start(), bal[1] + 1))

    def _in_pushed_pred(pos: int) -> bool:
        return any(s <= pos <= e for s, e in push_predicate_ranges)

    if is_attacker:
        for call in re.finditer(
            r"(?:(?:[\w$.()§§]+\.)?\$attacker_ctrler|(?:[\w$.()§§]+\.)?owner_fighter_ctrler|§§pop\(\)|_temp_\d+)\.(\w+)\s*\(",
            gap,
        ):
            if _in_pushed_pred(call.start()):
                continue
            method = call.group(1)
            if method not in ATTACKER_METHODS:
                continue
            bal = _find_balanced_delims(gap, call.end() - 1, "(", ")")
            if bal is None:
                continue
            resolved_raw = _resolve_obfuscated_raw_args(
                full_body, gap_start + call.start(), bal[0]
            )
            args = _parse_args_list(resolved_raw) if resolved_raw.strip() else []
            evts.append(_attach({"method": method, "args": args}))
        for ag_m in re.finditer(r"this\.target\.isApplyG\s*=\s*(true|false)\s*;", gap):
            evts.append(_attach({"method": "setTargetApplyG", "args": [ag_m.group(1)]}))
        return evts

    # 0a. Bind attacker alias: `this.zz = parent.$mc_ctrler.getAttacker("zzzz");`
    if attacker_aliases is not None:
        for ba_m in re.finditer(
            r"(this\.[A-Za-z_]\w*)\s*=\s*(?:[\w$.()§§]+\.)?\$mc_ctrler\.getAttacker\s*\(\s*([^)]+)\s*\)\s*;",
            gap,
        ):
            lhs_full = ba_m.group(1).strip()
            alias_short = lhs_full.split(".", 1)[1]
            att_name = _normalize_arg_token(ba_m.group(2))
            if att_name:
                attacker_aliases[lhs_full] = att_name
                attacker_aliases[alias_short] = att_name
                evts.append(
                    _attach(
                        {
                            "controller": "mc_ctrler",
                            "method": "bindAttackerAlias",
                            "args": [alias_short, att_name],
                        }
                    )
                )

    # 0b. Attacker handle method invocation via bound alias or direct `getAttacker(...)`
    attacker_ctrl_cmds = (
        "gotoAndPlay",
        "gotoAndStop",
        "stop",
        "removeSelf",
        "stopFollowTarget",
        "setCrossMap",
        "moveToTarget",
    )
    if attacker_aliases:
        for ac_m in re.finditer(
            r"(this\.[A-Za-z_]\w*)\.(" + "|".join(attacker_ctrl_cmds) + r")\s*\(",
            gap,
        ):
            alias_full = ac_m.group(1)
            att_name = attacker_aliases.get(alias_full)
            if not att_name:
                continue
            cmd = ac_m.group(2)
            bal = _find_balanced_delims(gap, ac_m.end() - 1, "(", ")")
            if bal is None:
                continue
            args = _parse_args_list(bal[0]) if bal[0].strip() else []
            seen_spans.add(ac_m.start())
            alias_short = alias_full.split(".", 1)[1]
            evts.append(
                _attach(
                    {
                        "controller": "mc_ctrler",
                        "method": "attackerControl",
                        "args": [att_name, alias_short, cmd, *args],
                    }
                )
            )
    for da_m in re.finditer(
        r"(?:[\w$.()§§]+\.)?getAttacker\s*\(\s*([^)]+)\s*\)\s*\.\s*("
        + "|".join(attacker_ctrl_cmds)
        + r")\s*\(",
        gap,
    ):
        att_name = _normalize_arg_token(da_m.group(1))
        cmd = da_m.group(2)
        bal = _find_balanced_delims(gap, da_m.end() - 1, "(", ")")
        if bal is None or not att_name:
            continue
        args = _parse_args_list(bal[0]) if bal[0].strip() else []
        evts.append(
            _attach(
                {
                    "controller": "mc_ctrler",
                    "method": "attackerControl",
                    "args": [att_name, "", cmd, *args],
                }
            )
        )

    # 0c. Track local numeric var defaults (`this.moveY = 50;`) and timeline vars (`parent.yh = 0;`, `dist`, `loops`, `Loop_num`)
    for tv_m in re.finditer(r"(?:parent|this)\.(yh|dist|loops|Loop_num)\s*=\s*(-?\d+)\s*;", gap):
        evts.append(
            _attach(
                {
                    "controller": "timeline",
                    "method": "setTimelineVar",
                    "args": [tv_m.group(1), tv_m.group(2)],
                }
            )
        )
    for dec_m in re.finditer(
        r"(?:--\s*(?:[\w$.()§§]+\.)?(dist|loops|Loop_num)\b|\+\+\s*(?:[\w$.()§§]+\.)?(loops|Loop_num)\b|(?:_loc\d+_|§§pop\(\))\.(dist)\s*-\s*1\b|int\s*\(\s*(?:[\w$.()§§]+\.)?(loops|dist|Loop_num)\s*\+\s*1\s*\)|var\s+_loc\d+_\s*(?::\s*\w+)?\s*=\s*§§pop\(\)\s*\+\s*1\s*;\s*(?:var\s+_temp_\d+[^;]*;\s*)?_loc\d+_\.(Loop_num|loops|dist)\s*=)",
        gap,
    ):
        if dec_m.group(1):
            vname, dval = dec_m.group(1), "-1"
        elif dec_m.group(2):
            vname, dval = dec_m.group(2), "1"
        elif dec_m.group(3):
            vname, dval = dec_m.group(3), "-1"
        elif dec_m.group(4):
            vname, dval = dec_m.group(4), "1"
        else:
            vname, dval = dec_m.group(5), "1"
        evts.append(
            _attach(
                {
                    "controller": "timeline",
                    "method": "addTimelineVar",
                    "args": [vname, dval],
                }
            )
        )
    if num_var_defaults is not None:
        for nm in re.finditer(r"\b(this\.[A-Za-z_]\w*)\s*=\s*(-?\d+(?:\.\d+)?)\s*;", gap):
            num_var_defaults[nm.group(1)] = nm.group(2)

    for flag in re.finditer(r"(?<![\w.])(?:this\.|§§findproperty\(flyMode\)\.)?flyMode\s*=\s*(true|false)\s*;", gap):
        evts.append(_attach({"controller": "timeline", "method": "setTimelineVar",
                             "args": ["flyMode", "1" if flag[1] == "true" else "0"]}))

    # 0d. Scaled timeline variable moveOnce (`moveOnce((parent.dist * 20) / 3, 0)` & pushed variant)
    for sm_m in re.finditer(
        r"(?:[\w$.()§§]+\.)?moveOnce\s*\(\s*\(?\s*(?:parent|this)\.(dist|yh|loops)\s*\*\s*(-?\d+)\s*\)?\s*/\s*(-?\d+)\s*,\s*([^)]+)\s*\)",
        gap,
    ):
        # Record call start so step 1/2 skips this span
        dot_pos = gap.rfind(".", sm_m.start(), sm_m.end())
        if dot_pos != -1:
            seen_spans.add(gap.rfind("$fighter_ctrler", sm_m.start(), dot_pos))
        seen_spans.add(sm_m.start())
        dy = _normalize_arg_token(sm_m.group(4))
        evts.append(
            _attach(
                {
                    "controller": "fighter_ctrler",
                    "method": "moveOnceScaledVar",
                    "args": [sm_m.group(1), sm_m.group(2), sm_m.group(3), dy],
                }
            )
        )
    for spm in re.finditer(r"§§pop\(\)\.moveOnce\s*\(\s*§§pop\(\)\s*(?:\*\s*(-?\d+)\s*)?,\s*([^)]+)\s*\)", gap):
        prefix = full_body[: gap_start + spm.start()]
        pm = None
        for m in re.finditer(r"§§push\s*\(\s*(?:parent|this)\.(dist|yh|loops)\s*\*\s*(-?\d+)\s*/\s*(-?\d+)\s*\)", prefix):
            pm = m
        if pm is not None:
            seen_spans.add(spm.start())
            mult = int(spm.group(1)) if spm.group(1) else 1
            num = int(pm.group(2)) * mult
            dy = _normalize_arg_token(spm.group(2))
            evts.append(
                _attach(
                    {
                        "controller": "fighter_ctrler",
                        "method": "moveOnceScaledVar",
                        "args": [pm.group(1), str(num), pm.group(3), dy],
                    }
                )
            )

    # 0e. `yoruichi` speed-inverse dash `movePercent(1.6 + 13.5 / parent.$fighter_ctrler.speed, 0)`
    for mp_m in re.finditer(
        r"(\$mc_ctrler|§§pop\(\))\.movePercent\s*\(\s*(\d+(?:\.\d+)?)\s*\+\s*(\d+(?:\.\d+)?)\s*/\s*(?:[\w$.()§§]+\.)?\$fighter_ctrler\.speed\s*,\s*([^)]+)\s*\)",
        gap,
    ):
        call_pos = mp_m.start()
        if mp_m.group(1).startswith("$"):
            call_pos += 0  # points to `$`
        seen_spans.add(call_pos)
        base_v = float(mp_m.group(2))
        num_v = float(mp_m.group(3))
        dy = _normalize_arg_token(mp_m.group(4))
        v_norm = round(base_v + num_v / 13.0, 5)
        v_buff = round(base_v + num_v / 14.5, 5)
        evts.append(
            _attach(
                {"controller": "mc_ctrler", "method": "movePercent", "args": [str(v_norm), dy]},
                cond_override=_combine_and(ambient_cond, {"kind": "not", "expr": {"kind": "speed_buff_active"}}),
            )
        )
        evts.append(
            _attach(
                {"controller": "mc_ctrler", "method": "movePercent", "args": [str(v_buff), dy]},
                cond_override=_combine_and(ambient_cond, {"kind": "speed_buff_active"}),
            )
        )

    # 0f. `uryuu` Target Qi steal/drain (`addQi(target.qi); target.qi = 0;` & `target.qi -= N`)
    for tr_m in re.finditer(
        r"parent\.\$mc_ctrler\.addQi\s*\(\s*(?:[\w$.()§§]+\.)?getTargetSP\s*\(\s*\)\.qi\s*\)\s*;[\s\S]{0,120}?getTargetSP\s*\(\s*\)\.qi\s*=\s*0\s*;",
        gap,
    ):
        # Skip the `$mc_ctrler.addQi(...)` span so step 1 doesn't re-emit an invalid addQi
        idx_ctrl = gap.find("$mc_ctrler", tr_m.start())
        if idx_ctrl != -1:
            seen_spans.add(idx_ctrl)
        evts.append(_attach({"controller": "fighter_ctrler", "method": "transferTargetQiToSelf", "args": []}))
    for tq_m in re.finditer(
        r"(?:getTargetSP\s*\(\s*\)|§§pop\s*\(\s*\))\.qi\s*=\s*(?:[\w$.()§§]+\.)?getTargetSP\s*\(\s*\)\.qi\s*-\s*(\d+)\s*;",
        gap,
    ):
        evts.append(_attach({"controller": "fighter_ctrler", "method": "addTargetQi", "args": ["-" + tq_m.group(1)]}))
    # Match pushed `§§push(parent.$fighter_ctrler.getTargetSP()); §§push(...qi); §§push(N); ... §§pop().qi = §§pop() - §§pop();` across decoy blocks in same frame
    for qi_assign_m in re.finditer(r"§§pop\s*\(\s*\)\.qi\s*=\s*§§pop\s*\(\s*\)\s*-\s*§§pop\s*\(\s*\)\s*;", gap):
        frame_prefix = full_body[max(0, gap_start - 12000) : gap_start + qi_assign_m.start()]
        qm = None
        for m in re.finditer(
            r"§§push\s*\(\s*parent\.\$fighter_ctrler\.getTargetSP\s*\(\s*\)\.qi\s*\)\s*;\s*§§push\s*\(\s*(\d+)\s*\)\s*;",
            frame_prefix,
        ):
            qm = m
        if qm is not None:
            evts.append(_attach({"controller": "fighter_ctrler", "method": "addTargetQi", "args": ["-" + qm.group(1)]}))

    # 0g. Energy gain/loss: `getCurrentTarget().energy = ...energy (+|-) N;`
    for en_m in re.finditer(
        r"getCurrentTarget\s*\(\s*\)\.energy\s*=\s*[^;]+?([+-])\s*(\d+(?:\.\d+)?)\s*;",
        gap,
    ):
        val = en_m.group(2) if en_m.group(1) == "+" else f"-{en_m.group(2)}"
        evts.append(_attach({"controller": "fighter_ctrler", "method": "addEnergy", "args": [val]}))

    # 0h. Stance `this.beHit = true|false;` flag
    if not is_attacker:
        for bh_m in re.finditer(r"\bthis\.beHit\s*=\s*(true|false)\s*;", gap):
            evts.append(_attach({"controller": "mc_ctrler", "method": "setBeHit", "args": [bh_m.group(1)]}))

    # 1. Explicit controller calls: $mc_ctrler.foo(...), $fighter_ctrler.foo(...), $effect_ctrler.foo(...)
    for call in re.finditer(r"\$(\w+_ctrler)\.(\w+)\s*\(", gap):
        if call.start() in seen_spans or _in_pushed_pred(call.start()):
            continue
        ctrl, method = call.group(1), call.group(2)
        if method in (
            "getTargetSP",
            "getCurrentTarget",
            "getBuffCtrl",
            "getAttacker",
            "getEnergy",
            "getEnergyOverload",
            "targetInRange",
            "getTargetState",
        ):
            continue
        if method == "getAction" and (
            re.match(r"\(\s*\)\s*\.\s*\w+\s*=", gap[call.end() - 1 :])
            or (
                re.search(
                    r"§§push\s*\([^;\n]*getAction\s*\(\s*\)\s*\)",
                    gap[max(0, call.start() - 40) : call.end() + 5],
                )
                and "§§pop()." in full_body[gap_start + call.end() : gap_start + call.end() + 20000]
            )
        ):
            continue
        bal = _find_balanced_delims(gap, call.end() - 1, "(", ")")
        if bal is None:
            continue
        seen_spans.add(call.start())
        resolved_raw = _resolve_obfuscated_raw_args(full_body, gap_start + call.start(), bal[0])
        # Expand `moveToTarget(X, this.moveY, fix)` when `this.moveY` had conditional overrides
        if (
            method == "moveToTarget"
            and num_var_cond_overrides
            and num_var_defaults is not None
        ):
            raw_parts = _parse_args_list(resolved_raw) if resolved_raw.strip() else []
            expanded = False
            for var_name, branches_list in num_var_cond_overrides.items():
                if any(p == var_name for p in raw_parts) and branches_list:
                    default_val = num_var_defaults.get(var_name, "0")
                    neg_all: dict | None = None
                    for br_c, br_v in branches_list:
                        br_args = [br_v if p == var_name else p for p in raw_parts]
                        evts.append(
                            _attach(
                                {"controller": ctrl, "method": method, "args": br_args},
                                cond_override=_combine_and(ambient_cond, br_c),
                            )
                        )
                        neg_all = _combine_and(neg_all, _negate_cond(br_c))
                    def_args = [default_val if p == var_name else p for p in raw_parts]
                    evts.append(
                        _attach(
                            {"controller": ctrl, "method": method, "args": def_args},
                            cond_override=_combine_and(ambient_cond, neg_all),
                        )
                    )
                    expanded = True
                    break
            if expanded:
                continue
        args = _parse_args_list(resolved_raw) if resolved_raw.strip() else []
        evts.append(_attach({"controller": ctrl, "method": method, "args": args}))

    # 1c. Main MovieClip stance switch (BEFORE Step 2 so `§§pop().gotoAndStop(§§pop())` with `parent` isn't misread as `$mc_ctrler.gotoAndStop`)
    if not is_attacker:
        for mg_m in re.finditer(r"(parent|_temp_\d+|§§pop\(\))\s*\.\s*gotoAndStop\s*\(\s*(§§pop\(\)|[^)]+)\s*\)", gap):
            recv = mg_m.group(1)
            raw_arg = mg_m.group(2).strip()
            fn_start = full_body.rfind("internal function ", 0, gap_start + mg_m.start())
            frame_prefix = full_body[max(0, fn_start) : gap_start + mg_m.start()]
            # Verify receiver is `parent` (direct, `_temp_N = parent`, or `§§push(parent)`)
            recv_is_parent = recv == "parent"
            if recv.startswith("_temp_"):
                recv_is_parent = bool(re.search(rf"var\s+{re.escape(recv)}\s*(?::\s*[^=]+)?=\s*parent\s*;", frame_prefix))
            elif recv == "§§pop()":
                recv_is_parent = bool(re.search(r"§§push\s*\(\s*parent\s*\)", frame_prefix))
            if not recv_is_parent:
                continue
            target_frame_tok = raw_arg
            if "§§pop()" in target_frame_tok:
                pushes = re.findall(r"§§push\s*\(\s*(\d+)\s*\)", frame_prefix)
                if pushes:
                    target_frame_tok = pushes[-1].strip()
            if re.fullmatch(r"\d+", target_frame_tok) and int(target_frame_tok) >= 2:
                seen_spans.add(mg_m.start())
                evts.append(
                    _attach(
                        {
                            "controller": "main_mc",
                            "method": "gotoAndStop",
                            "args": [target_frame_tok],
                        }
                    )
                )

    # 2. FFDec stack-decompiled §§pop().method(...) or _temp_N.method(...) for known controller methods
    for call in re.finditer(r"(?:§§pop\(\)|_temp_\d+)\.(\w+)\s*\(", gap):
        if call.start() in seen_spans or _in_pushed_pred(call.start()):
            continue
        method = call.group(1)
        ctrl = KNOWN_POP_METHOD_CTRL.get(method)
        if not ctrl:
            continue
        bal = _find_balanced_delims(gap, call.end() - 1, "(", ")")
        if bal is None:
            continue
        seen_spans.add(call.start())
        resolved_raw = _resolve_obfuscated_raw_args(full_body, gap_start + call.start(), bal[0])
        args = _parse_args_list(resolved_raw) if resolved_raw.strip() else []
        evts.append(_attach({"controller": ctrl, "method": method, "args": args}))

    # 2b. FFDec stack-corrupted decoy receiver on `moveTarget(null)` (e.g. `obito_fla/樱_2.as` `"move_mc".moveTarget(null);`)
    for decoy_mt in re.finditer(r'(?:"[^"]*"|\'[^\']*\')\.moveTarget\s*\(\s*null\s*\)', gap):
        evts.append(_attach({"controller": "mc_ctrler", "method": "moveTarget", "args": ["null"]}))

    # 2c. FFDec throw/decoy corrupted `addAttacker` (e.g. `gaara_old` frame270: `"id"; //unpopped ... "x".addAttacker("followTarget",{(true):null});`)
    for dec_aa in re.finditer(r'"(x|y)"\.addAttacker\s*\(\s*"(\w+)"\s*,\s*\{\s*\(\s*(true|false|-?\d+)\s*\)\s*:\s*null\s*\}\s*\)', gap):
        fn_start = full_body.rfind("internal function ", 0, gap_start + dec_aa.start())
        frame_prefix = full_body[max(0, fn_start) : gap_start + dec_aa.start()]
        unpop = re.findall(r'"([^"]+)"\s*;\s*//unpopped', frame_prefix)
        if unpop:
            att_id = unpop[-1]
            axis, prop, pval = dec_aa.group(1), dec_aa.group(2), dec_aa.group(3)
            evts.append(
                _attach(
                    {
                        "controller": "mc_ctrler",
                        "method": "addAttacker",
                        "args": [att_id, json.dumps({axis: {prop: True if pval == "true" else False if pval == "false" else int(pval)}})],
                    }
                )
            )

    # 3. Direct HitVO field mutation: `hitModel.getHitVO("id").hurtType = 1` / `.isBreakDef = true`
    for hv_m in re.finditer(
        r"getHitVO\s*\(\s*([^)]+)\s*\)\s*\.\s*(hurtType|isBreakDef)\s*=\s*(true|false|-?\d+)\s*;",
        gap,
    ):
        hit_id = _normalize_arg_token(hv_m.group(1))
        field = hv_m.group(2)
        val = hv_m.group(3)
        evts.append(
            _attach(
                {
                    "controller": "fighter_ctrler",
                    "method": "setHitVoField",
                    "args": [hit_id, field, val],
                }
            )
        )

    # 3b. Dynamic cancel-window mutation: `getAction().zhao2 = null` / `= "招2"`
    for act_m in re.finditer(
        r"(?:(?:\$mc_ctrler|§§pop\(\)|_temp_\d+)\.)?getAction\(\)\s*\.\s*(\w+)\s*=\s*(null|\"[^\"]*\"|'[^']*')\s*;",
        gap,
    ):
        slot = act_m.group(1)
        val_tok = act_m.group(2).strip()
        val_norm = "null" if val_tok == "null" else val_tok.strip('"').strip("'")
        evts.append(
            _attach(
                {
                    "controller": "mc_ctrler",
                    "method": "setActionSlot",
                    "args": [slot, val_norm],
                }
            )
        )
    # Match pushed `§§push(parent.$mc_ctrler.getAction()); §§push(null|"..."); ... §§pop().<slot> = §§pop();`
    for pop_act_m in re.finditer(
        r"§§pop\s*\(\s*\)\s*\.\s*(\w+)\s*=\s*(?:§§pop\s*\(\s*\)|(null|\"[^\"]*\"|'[^']*'))\s*;",
        gap,
    ):
        slot = pop_act_m.group(1)
        direct_val = pop_act_m.group(2)
        fn_start = full_body.rfind("internal function ", 0, gap_start + pop_act_m.start())
        prefix_start = max(0, fn_start if fn_start != -1 else gap_start - 20000)
        frame_prefix = full_body[prefix_start : gap_start + pop_act_m.start()]
        if direct_val is not None:
            if re.search(
                r"§§push\s*\(\s*(?:[\w$.()§§]+\.)?getAction\s*\(\s*\)\s*\)",
                frame_prefix[-4000:],
            ):
                val_norm = "null" if direct_val == "null" else direct_val.strip('"').strip("'")
                evts.append(
                    _attach(
                        {
                            "controller": "mc_ctrler",
                            "method": "setActionSlot",
                            "args": [slot, val_norm],
                        }
                    )
                )
        else:
            am = None
            for m in re.finditer(
                r"§§push\s*\(\s*(?:[\w$.()§§]+\.)?getAction\s*\(\s*\)\s*\)\s*;\s*§§push\s*\(\s*(null|\"[^\"]*\"|'[^']*')\s*\)\s*;",
                frame_prefix,
            ):
                am = m
            if am is not None:
                val_tok = am.group(1).strip()
                val_norm = "null" if val_tok == "null" else val_tok.strip('"').strip("'")
                evts.append(
                    _attach(
                        {
                            "controller": "mc_ctrler",
                            "method": "setActionSlot",
                            "args": [slot, val_norm],
                        }
                    )
                )

    # 3c. Direct target gravity override: `getTargetSP().getCtrler().getMcCtrl().isApplyG(false)`
    for tg_m in re.finditer(
        r"getTargetSP\s*\(\s*\)\s*\.\s*getCtrler\s*\(\s*\)\s*\.\s*getMcCtrl\s*\(\s*\)\s*\.\s*isApplyG\s*\(\s*(true|false)\s*\)\s*;",
        gap,
    ):
        evts.append(
            _attach(
                {
                    "controller": "fighter_ctrler",
                    "method": "setTargetApplyG",
                    "args": [tg_m.group(1)],
                }
            )
        )

    # 4. Direct gotoAndPlay / gotoAndStop / stop()
    for direct in re.finditer(r"\b(gotoAndPlay|gotoAndStop|stop)\s*\(", gap):
        start_pos = direct.start()
        if start_pos > 0 and gap[start_pos - 1] == ".":
            continue
        method = direct.group(1)
        bal = _find_balanced_delims(gap, direct.end() - 1, "(", ")")
        if bal is None:
            continue
        args = _parse_args_list(bal[0]) if bal[0].strip() else []
        evts.append(_attach({"controller": "timeline", "method": method, "args": args}))

    return evts


def _skip_ws_and_comments(text: str, pos: int, end: int) -> int:
    while pos < end:
        ch = text[pos]
        if ch.isspace():
            pos += 1
        elif ch == "/" and pos + 1 < end and text[pos + 1] == "/":
            nl = text.find("\n", pos + 2)
            pos = end if nl == -1 or nl >= end else nl + 1
        elif ch == "/" and pos + 1 < end and text[pos + 1] == "*":
            ec = text.find("*/", pos + 2)
            pos = end if ec == -1 or ec + 2 > end else ec + 2
        else:
            break
    return pos


def _walk_as3_block(
    full_body: str,
    block_start: int,
    block_end: int,
    ambient_cond: dict | None,
    is_attacker: bool,
    out: list[dict],
    attacker_aliases: dict[str, str] | None = None,
    attacker_hit_state: dict | None = None,
    local_cond_vars: dict[str, str] | None = None,
) -> None:
    """Recursively walk an AS3 frame block extracting `if / else if / else` & `switch(parent.yh)` trees & events."""
    cond_push_stack: list[str] = []
    if local_cond_vars is None:
        local_cond_vars = {}
    num_var_defaults: dict[str, str] = {}
    num_var_cond_overrides: dict[str, list[tuple[dict, str]]] = {}
    cursor = block_start
    i = block_start
    in_quote: str | None = None
    escape = False

    while i < block_end:
        ch = full_body[i]
        if escape:
            escape = False
            i += 1
            continue
        if in_quote is not None:
            if ch == "\\":
                escape = True
            elif ch == in_quote:
                in_quote = None
            i += 1
            continue
        if ch in ('"', "'"):
            in_quote = ch
            i += 1
            continue
        if ch == "/" and i + 1 < block_end and full_body[i + 1] == "/":
            nl = full_body.find("\n", i + 2)
            i = block_end if nl == -1 or nl >= block_end else nl + 1
            continue
        if ch == "/" and i + 1 < block_end and full_body[i + 1] == "*":
            ec = full_body.find("*/", i + 2)
            i = block_end if ec == -1 or ec + 2 > block_end else ec + 2
            continue

        # Match `switch (parent.yh) { case 0: ... }`
        if (
            full_body.startswith("switch", i)
            and (i == block_start or not (full_body[i - 1].isalnum() or full_body[i - 1] == "_"))
            and (i + 6 < block_end and not (full_body[i + 6].isalnum() or full_body[i + 6] == "_"))
        ):
            sp_open = _skip_ws_and_comments(full_body, i + 6, block_end)
            sc_bal = (
                _find_balanced_delims(full_body, sp_open, "(", ")")
                if sp_open < block_end and full_body[sp_open] == "("
                else None
            )
            if sc_bal is not None:
                sb_open = _skip_ws_and_comments(full_body, sc_bal[1] + 1, block_end)
                sb_bal = (
                    _find_balanced_delims(full_body, sb_open, "{", "}")
                    if sb_open < block_end and full_body[sb_open] == "{"
                    else None
                )
                sw_var_m = re.fullmatch(r"(?:parent|this)\.(yh|dist|loops)", sc_bal[0].strip())
                if sb_bal is not None and sw_var_m is not None:
                    if cursor < i:
                        _collect_pushes_in_gap(full_body[cursor:i], cond_push_stack, local_cond_vars)
                        out.extend(
                            _extract_events_from_gap(
                                full_body,
                                cursor,
                                i,
                                ambient_cond,
                                is_attacker,
                                attacker_aliases,
                                num_var_defaults,
                                num_var_cond_overrides,
                            )
                        )
                    sw_var = sw_var_m.group(1)
                    sw_inner_s = sb_open + 1
                    sw_inner_e = sb_bal[1]
                    cases = list(re.finditer(r"\bcase\s+(-?\d+)\s*:", full_body[sw_inner_s:sw_inner_e]))
                    for ci, cm in enumerate(cases):
                        c_val = int(cm.group(1))
                        arm_s = sw_inner_s + cm.end()
                        arm_e = (
                            sw_inner_s + cases[ci + 1].start()
                            if ci + 1 < len(cases)
                            else sw_inner_e
                        )
                        case_cond = _combine_and(
                            ambient_cond,
                            {"kind": "var_cmp", "name": sw_var, "op": "eq", "value": c_val},
                        )
                        _walk_as3_block(
                            full_body,
                            arm_s,
                            arm_e,
                            case_cond,
                            is_attacker,
                            out,
                            attacker_aliases,
                            attacker_hit_state,
                            local_cond_vars,
                        )
                    cursor = sb_bal[1] + 1
                    i = cursor
                    continue

        # Match `if (...) { ... }` at word boundary
        if (
            full_body.startswith("if", i)
            and (i == block_start or not (full_body[i - 1].isalnum() or full_body[i - 1] == "_"))
            and (i + 2 < block_end and not (full_body[i + 2].isalnum() or full_body[i + 2] == "_"))
        ):
            p_open = _skip_ws_and_comments(full_body, i + 2, block_end)
            if p_open < block_end and full_body[p_open] == "(":
                c_bal = _find_balanced_delims(full_body, p_open, "(", ")")
                if c_bal is not None:
                    cond_raw, c_close = c_bal
                    b_open = _skip_ws_and_comments(full_body, c_close + 1, block_end)
                    if b_open < block_end and full_body[b_open] == "{":
                        b_bal = _find_balanced_delims(full_body, b_open, "{", "}")
                        if b_bal is not None:
                            if cursor < i:
                                _collect_pushes_in_gap(
                                    full_body[cursor:i], cond_push_stack, local_cond_vars
                                )
                                out.extend(
                                    _extract_events_from_gap(
                                        full_body,
                                        cursor,
                                        i,
                                        ambient_cond,
                                        is_attacker,
                                        attacker_aliases,
                                        num_var_defaults,
                                        num_var_cond_overrides,
                                    )
                                )

                            then_body, b_close = b_bal
                            branches: list[tuple[str | None, int, int]] = [
                                (cond_raw, b_open + 1, b_close)
                            ]
                            chain_pos = b_close + 1
                            while True:
                                nxt = _skip_ws_and_comments(full_body, chain_pos, block_end)
                                if (
                                    full_body.startswith("else", nxt)
                                    and (nxt + 4 < block_end and not (full_body[nxt + 4].isalnum() or full_body[nxt + 4] == "_"))
                                ):
                                    after_else = _skip_ws_and_comments(full_body, nxt + 4, block_end)
                                    if (
                                        full_body.startswith("if", after_else)
                                        and after_else + 2 < block_end
                                        and not (full_body[after_else + 2].isalnum() or full_body[after_else + 2] == "_")
                                    ):
                                        ep_open = _skip_ws_and_comments(full_body, after_else + 2, block_end)
                                        ec_bal = (
                                            _find_balanced_delims(full_body, ep_open, "(", ")")
                                            if ep_open < block_end and full_body[ep_open] == "("
                                            else None
                                        )
                                        if ec_bal is not None:
                                            eb_open = _skip_ws_and_comments(
                                                full_body, ec_bal[1] + 1, block_end
                                            )
                                            eb_bal = (
                                                _find_balanced_delims(full_body, eb_open, "{", "}")
                                                if eb_open < block_end and full_body[eb_open] == "{"
                                                else None
                                            )
                                            if eb_bal is not None:
                                                branches.append((ec_bal[0], eb_open + 1, eb_bal[1]))
                                                chain_pos = eb_bal[1] + 1
                                                continue
                                    elif after_else < block_end and full_body[after_else] == "{":
                                        eb_bal = _find_balanced_delims(full_body, after_else, "{", "}")
                                        if eb_bal is not None:
                                            branches.append((None, after_else + 1, eb_bal[1]))
                                            chain_pos = eb_bal[1] + 1
                                            break
                                break

                            # Handle dead-code constant obfuscation if no real action exists inside single-if decoy
                            if len(branches) == 1 and _is_opaque_decoy_condition(cond_raw, then_body):
                                cursor = chain_pos
                                i = chain_pos
                                continue

                            negated_prior: dict | None = None
                            for br_cond_raw, br_s, br_e in branches:
                                br_txt = full_body[br_s:br_e]
                                if br_cond_raw is not None:
                                    if _is_opaque_decoy_condition(br_cond_raw, br_txt):
                                        continue
                                    # Special case: `if (Boolean(target))` inside an attacker justHit block (unwraps directly)
                                    if _is_tautological_target_exists_check(br_cond_raw):
                                        _walk_as3_block(
                                            full_body,
                                            br_s,
                                            br_e,
                                            ambient_cond,
                                            is_attacker,
                                            out,
                                            attacker_aliases,
                                            attacker_hit_state,
                                        )
                                        continue
                                    # Special case: `if (§§pop().hitTarget) { ... this.target.isApplyG = true; }`
                                    # where missed instances were already destroyed via `removeSelf()`
                                    if (
                                        is_attacker
                                        and re.fullmatch(
                                            r"(?:Boolean\s*\(\s*)?(?:[\w$.()§§]+\.)?hitTarget\s*\)?",
                                            _strip_outer_parens(br_cond_raw),
                                        )
                                        and "isApplyG = true" in br_txt
                                    ):
                                        _walk_as3_block(
                                            full_body,
                                            br_s,
                                            br_e,
                                            ambient_cond,
                                            is_attacker,
                                            out,
                                            attacker_aliases,
                                            attacker_hit_state,
                                        )
                                        continue

                                    parsed = _parse_as3_condition_expr(
                                        br_cond_raw,
                                        full_body[:i],
                                        cond_push_stack,
                                        local_cond_vars,
                                        attacker_aliases,
                                        attacker_hit_state.get("cond") if attacker_hit_state else None,
                                    )
                                    if parsed.get("kind") == "unknown_unsupported" and _is_tautological_target_exists_check(
                                        parsed.get("raw", "")
                                    ):
                                        _walk_as3_block(
                                            full_body,
                                            br_s,
                                            br_e,
                                            ambient_cond,
                                            is_attacker,
                                            out,
                                            attacker_aliases,
                                            attacker_hit_state,
                                        )
                                        continue
                                    if (
                                        is_attacker
                                        and attacker_hit_state is not None
                                        and parsed.get("kind") == "just_hit"
                                        and ("this.isHit = true" in br_txt or "this.hitTarget =" in br_txt)
                                    ):
                                        attacker_hit_state["cond"] = parsed

                                    # Record conditional local numeric variable assignment (`if (!target.isInAir) { this.moveY = 0; }`)
                                    ov_m = re.fullmatch(
                                        r"\s*(this\.[A-Za-z_]\w*)\s*=\s*(-?\d+(?:\.\d+)?)\s*;\s*",
                                        br_txt,
                                    )
                                    if ov_m and not parsed.get("kind") == "unknown_unsupported":
                                        num_var_cond_overrides.setdefault(ov_m.group(1), []).append(
                                            (parsed, ov_m.group(2))
                                        )
                                        negated_prior = _combine_and(
                                            negated_prior, _negate_cond(parsed)
                                        )
                                        continue

                                    br_cond = _combine_and(
                                        ambient_cond, _combine_and(negated_prior, parsed)
                                    )
                                    negated_prior = _combine_and(
                                        negated_prior, _negate_cond(parsed)
                                    )
                                else:
                                    br_cond = _combine_and(ambient_cond, negated_prior)
                                _walk_as3_block(
                                    full_body,
                                    br_s,
                                    br_e,
                                    br_cond,
                                    is_attacker,
                                    out,
                                    attacker_aliases,
                                    attacker_hit_state,
                                    local_cond_vars,
                                )

                            cursor = chain_pos
                            i = chain_pos
                            continue
        i += 1

    if cursor < block_end:
        _collect_pushes_in_gap(full_body[cursor:block_end], cond_push_stack, local_cond_vars)
        out.extend(
            _extract_events_from_gap(
                full_body,
                cursor,
                block_end,
                ambient_cond,
                is_attacker,
                attacker_aliases,
                num_var_defaults,
                num_var_cond_overrides,
            )
        )


def parse_timeline_events(script_path: pathlib.Path) -> dict[int, list[dict]]:
    """Extract semantic animation events (and structured conditions) per 1-based frame from timeline AS3."""
    text = script_path.read_text(encoding="utf-8", errors="replace")
    events_by_frame: dict[int, list[dict]] = {}
    attacker_aliases: dict[str, str] = {}
    persistent_cond_vars: dict[str, str] = {}

    func_re = re.compile(r"internal function frame(\d+)\(\)\s*:\s*\*\s*\{", re.MULTILINE)
    matches = list(func_re.finditer(text))
    for idx, m in enumerate(matches):
        frame_num = int(m.group(1))
        start = m.end()
        end = matches[idx + 1].start() if idx + 1 < len(matches) else len(text)
        body = text[start:end]

        evts: list[dict] = []
        frame_cond_vars = dict(persistent_cond_vars)
        _walk_as3_block(
            body,
            0,
            len(body),
            None,
            False,
            evts,
            attacker_aliases=attacker_aliases,
            local_cond_vars=frame_cond_vars,
        )
        if "this.justHit" in frame_cond_vars:
            persistent_cond_vars["this.justHit"] = frame_cond_vars["this.justHit"]
        if evts:
            events_by_frame[frame_num] = evts
    return events_by_frame


def parse_attacker_timeline_events(script_path: pathlib.Path) -> list[dict]:
    """Extract $attacker_ctrler timeline actions (including conditional branches)."""
    if not script_path.is_file():
        return []
    text = script_path.read_text(encoding="utf-8", errors="replace")
    func_re = re.compile(r"internal function frame(\d+)\(\)\s*:\s*\*\s*\{", re.MULTILINE)
    matches = list(func_re.finditer(text))
    events: list[dict] = []
    attacker_hit_state: dict = {}
    for idx, m in enumerate(matches):
        frame_num = int(m.group(1))
        start = m.end()
        end = matches[idx + 1].start() if idx + 1 < len(matches) else len(text)
        body = text[start:end]
        frame_evts: list[dict] = []
        _walk_as3_block(body, 0, len(body), None, True, frame_evts, attacker_hit_state=attacker_hit_state)
        for ev in frame_evts:
            item = {"frame": frame_num, "method": ev["method"], "args": ev["args"]}
            if "condition" in ev:
                item["condition"] = ev["condition"]
            events.append(item)
    return events


def build_animation_clips(
    sprite: swf_timeline.SpriteTimeline,
    events_by_frame: dict[int, list[dict]],
) -> list[dict]:
    """Build animation clips from FrameLabels and verified terminal/loop events."""
    sorted_labels = sorted(sprite.labels.items(), key=lambda x: x[0])
    clips: list[dict] = []

    for i, (start_frame, label) in enumerate(sorted_labels):
        next_label_frame = (
            sorted_labels[i + 1][0] if i + 1 < len(sorted_labels) else sprite.frame_count + 1
        )
        end_frame = next_label_frame - 1
        loop_target: str | None = None
        loop_behavior = "none"
        clip_events: list[dict] = []

        needed_follow_anchors: set[str] = set()
        for f in range(start_frame, next_label_frame):
            for ev in events_by_frame.get(f, []):
                clip_events.append({"frame": f, **ev})
                method = ev["method"]
                if method == "loop" and ev["args"] and "condition" not in ev:
                    loop_behavior = "loop"
                    loop_target = ev["args"][0]
                elif method in ("idle", "endAct"):
                    loop_behavior = "end_to_idle"
                elif method == "stop" and loop_behavior == "none":
                    loop_behavior = "stop_at_end"
                elif method == "moveTarget" and ev.get("args"):
                    a0 = ev["args"][0]
                    if isinstance(a0, str) and a0.startswith("{"):
                        try:
                            parsed = json.loads(a0)
                            fm = parsed.get("followmc") if isinstance(parsed, dict) else None
                            if isinstance(fm, str) and fm:
                                needed_follow_anchors.add(fm)
                        except json.JSONDecodeError:
                            pass

        frames_seq = list(range(start_frame, end_frame + 1))
        clip_obj: dict = {
            "label": label,
            "start_frame": start_frame,
            "end_frame": end_frame,
            "frame_count": len(frames_seq),
            "fps": 30,
            "duration_ticks_60hz": len(frames_seq) * 2,
            "loop_behavior": loop_behavior,
            "loop_target": loop_target,
            "frames": frames_seq,
            "events": clip_events,
        }
        if needed_follow_anchors:
            follow_anchors: dict[str, list[dict]] = {}
            for f in range(start_frame, next_label_frame):
                if 1 <= f <= len(sprite.frames):
                    frame_map = sprite.frames[f - 1]
                    for _d, pe in sorted(frame_map.items()):
                        if pe.name in needed_follow_anchors:
                            follow_anchors.setdefault(pe.name, []).append(
                                {
                                    "frame": f,
                                    "dx_fp": int(round(pe.matrix.tx * 256.0)),
                                    "dy_fp": int(round(pe.matrix.ty * 256.0)),
                                }
                            )
            if follow_anchors:
                clip_obj["follow_anchors"] = follow_anchors
        clips.append(clip_obj)
    return clips


def _extract_transformations(
    clips: list[dict],
    source_swf: str,
    root_frame: int,
    swf_frame_to_id: dict[tuple[str, int], str],
) -> list[dict]:
    """Resolve `doWanKai(param)` events into target character variants via FighterCtrler rules."""
    transforms: list[dict] = []
    for clip in clips:
        for ev in clip.get("events", []):
            if ev.get("controller") != "fighter_ctrler" or ev.get("method") != "doWanKai":
                continue
            args = ev.get("args", [])
            param = 0
            if args:
                try:
                    param = int(float(args[0]))
                except ValueError:
                    param = 0
            target_root = root_frame + 1 if param == 0 else param
            target_start_frame = target_root - 1
            target_cid = swf_frame_to_id.get((source_swf, target_start_frame))
            transforms.append(
                {
                    "clip_label": clip["label"],
                    "frame": ev["frame"],
                    "param": param,
                    "target_root_frame": target_root,
                    "target_start_frame": target_start_frame,
                    "target_character_id": target_cid,
                }
            )
    return transforms


def stopped_entry_frames(clips: list[dict]) -> list[int]:
    # FighterMcCtrler enters these movement poses with goFrame(label, false).
    # FighterMC.goFrame still calls MovieClip.gotoAndStop, invoking frame scripts.
    return [c["start_frame"] for c in clips if c["label"] in {"落", "跳", "跳中"}
            and any(e["frame"] == c["start_frame"] for e in c.get("events", []))]


def _compute_gameplay_fingerprint(
    char_def: dict,
    clips: list[dict],
    collisions: dict[int, dict],
    projectiles_doc: dict,
) -> str:
    """Compute canonical SHA-256 fingerprint over gameplay-critical character simulation data."""
    payload = {
        "id": char_def["id"],
        "movement": char_def["movement"],
        "defense_type": char_def["defense_type"],
        "skills": char_def["skills"],
        "transformations": char_def["transformations"],
        "clips": clips,
        "collisions": {str(k): v for k, v in sorted(collisions.items())},
        "projectiles": projectiles_doc.get("projectiles", []),
        "attackers": projectiles_doc.get("attackers", []),
    }
    if placed := projectiles_doc.get("attacker_placements"):
        payload["attacker_placements"] = placed
    if stopped := stopped_entry_frames(clips):
        payload["stopped_entry_frames"] = stopped
    encoded = json.dumps(payload, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
    return hashlib.sha256(encoded.encode("utf-8")).hexdigest()


def _extract_sprite_collisions_and_bounds(
    doc: swf_timeline.SwfDocument,
    sprite_id: int,
) -> tuple[swf_timeline.Rect | None, dict[int, dict], dict[int, dict]]:
    """Extract per-frame visual union bounds and collision boxes (`bdmn`, `*atm`, `*ckm`, `AImain`)."""
    sprite = doc.sprites[sprite_id]
    union_visual: swf_timeline.Rect | None = None
    frame_collisions: dict[int, dict] = {}
    frame_visual_bounds: dict[int, dict] = {}

    for f_idx in range(len(sprite.frames)):
        f1 = f_idx + 1
        instances = doc.collect_frame_instances(sprite_id, f_idx)
        vis_rect: swf_timeline.Rect | None = None
        hurtboxes: list[dict] = []
        hitboxes: list[dict] = []
        check_rects: list[dict] = []
        ai_sensors: list[dict] = []

        for inst in instances:
            name = inst.get("name")
            if inst.get("is_named_clip"):
                if name == "bdmn":
                    hurtboxes.append(inst["bounds"].to_int_bounds())
                elif name == "AImain":
                    ai_sensors.append(inst["bounds"].to_int_bounds())
                elif name and name.endswith("atm"):
                    hitboxes.append({"id": name, **inst["bounds"].to_int_bounds()})
                elif name and name.endswith("ckm"):
                    check_rects.append({"id": name, **inst["bounds"].to_int_bounds()})
                continue

            path = inst.get("path", "")
            parts = path.split(".") if path else []
            if any(is_collision_marker(p) for p in parts):
                continue

            r = inst["bounds"]
            vis_rect = r if vis_rect is None else vis_rect.union(r)

        if vis_rect is not None:
            union_visual = vis_rect if union_visual is None else union_visual.union(vis_rect)
            frame_visual_bounds[f1] = vis_rect.to_int_bounds()

        if hurtboxes or hitboxes or ai_sensors or check_rects:
            fc_entry: dict = {
                "hurtboxes": hurtboxes,
                "hitboxes": hitboxes,
                "ai_sensors": ai_sensors,
            }
            if check_rects:
                fc_entry["check_rects"] = check_rects
            frame_collisions[f1] = fc_entry

    return union_visual, frame_visual_bounds, frame_collisions


def _extract_main_mc_func_body(main_mc_path: pathlib.Path, func_name: str) -> str:
    text = main_mc_path.read_text(encoding="utf-8", errors="replace")
    m_start = re.search(rf"internal function {re.escape(func_name)}\(\)\s*:\s*\*", text)
    if not m_start:
        return ""
    m_end = re.search(r"\n\s*internal function frame\d+\(", text[m_start.end() :])
    return (
        text[m_start.end() : m_start.end() + m_end.start()]
        if m_end
        else text[m_start.end() :]
    )


def _discover_stance_sprite_map(doc: swf_timeline.SwfDocument) -> dict[int, int]:
    """Map 1-based main_mc frame -> action sprite_id inside a SWF document."""
    act_cids = {
        cid
        for cid, sp in doc.sprites.items()
        if any(lbl == "站立" for lbl in sp.labels.values())
    }
    for sp in doc.sprites.values():
        if len(sp.frames) <= 10 and any(
            e.character_id in act_cids for fr in sp.frames for e in fr.values()
        ):
            mapping: dict[int, int] = {}
            for idx, fr in enumerate(sp.frames, 1):
                hits = [e.character_id for e in fr.values() if e.character_id in act_cids]
                if hits:
                    mapping[idx] = hits[0]
            if mapping:
                return mapping
    return {}


def extract_character_metadata(
    doc: swf_timeline.SwfDocument,
    variant_id: str,
    spec: dict,
    fighter_by_id: dict[str, ET.Element],
    swf_frame_to_id: dict[tuple[str, int], str],
    main_mc_path: pathlib.Path,
    timeline_script_path: pathlib.Path,
) -> dict:
    """Extract verified character, animation, bounds, and collision metadata."""
    sprite_id = spec["sprite_id"]
    sprite = doc.sprites[sprite_id]

    if spec.get("expected_frames") is not None and len(sprite.frames) != spec["expected_frames"]:
        raise ValueError(
            f"{variant_id}: expected {spec['expected_frames']} frames, got {len(sprite.frames)}"
        )
    if spec.get("expected_labels") is not None and len(sprite.labels) != spec["expected_labels"]:
        raise ValueError(
            f"{variant_id}: expected {spec['expected_labels']} labels, got {len(sprite.labels)}"
        )

    fighter_node = fighter_by_id.get(variant_id)
    if fighter_node is None:
        raise ValueError(f"Fighter {variant_id} not found in fighter.xml")

    face_el = fighter_node.find("face")
    bgm_el = fighter_node.find("bgm")
    faces = dict(face_el.attrib) if face_el is not None else {}
    portrait_rel = faces.get("url")
    portrait_path = f"imported/assets/{portrait_rel}" if portrait_rel else None

    skills = parse_define_actions(main_mc_path, spec["main_mc_func"])
    movement = parse_movement_stats(main_mc_path, spec["main_mc_func"])
    defense_type = int(movement.pop("defense_type", 0))
    events_by_frame = parse_timeline_events(timeline_script_path)
    clips = build_animation_clips(sprite, events_by_frame)
    transformations = _extract_transformations(
        clips,
        spec["source_swf"],
        spec["root_frame"],
        swf_frame_to_id,
    )

    union_visual, frame_visual_bounds, frame_collisions = _extract_sprite_collisions_and_bounds(
        doc, sprite_id
    )

    character_def = {
        "id": variant_id,
        "name": fighter_node.get("name", variant_id),
        "comic_type": int(fighter_node.get("comic_type", "0")),
        "source_swf": spec["source_swf"],
        "start_frame": spec["start_frame"],
        "root_frame": spec["root_frame"],
        "sprite_id": sprite_id,
        "timeline_frames": len(sprite.frames),
        "labels_count": len(sprite.labels),
        "fps_animate": 30,
        "fps_simulation": 60,
        "defense_type": defense_type,
        "movement": movement,
        "portrait_path": portrait_path,
        "faces": faces,
        "bgm": dict(bgm_el.attrib) if bgm_el is not None else None,
        "skills": skills,
        "transformations": transformations,
    }

    return {
        "character": character_def,
        "clips": clips,
        "union_visual_bounds": union_visual.to_int_bounds() if union_visual else None,
        "frame_visual_bounds": frame_visual_bounds,
        "collisions": frame_collisions,
    }


def extract_sprite_start_sounds(
    swf_path: pathlib.Path,
    target_sprite_ids: set[int],
) -> dict[int, list[dict]]:
    """Extract 1-based frame -> StartSound (SWF tag 15) cues for given DefineSprite IDs."""
    raw = swf_path.read_bytes()
    body = zlib.decompress(raw[8:]) if raw[:3] == b"CWS" else raw[8:]
    reader = swf_timeline.BitReader(body, 0)
    _ = swf_timeline.read_rect(reader)
    pos = reader.byte_pos + 4

    cues_by_sprite: dict[int, list[dict]] = {sid: [] for sid in target_sprite_ids}
    for tag_type, data in swf_timeline.iter_tags(body, pos):
        if tag_type != 39:  # DefineSprite
            continue
        sp_id, _ = struct.unpack_from("<HH", data, 0)
        if sp_id not in target_sprite_ids:
            continue
        cur_frame = 1
        cues: list[dict] = []
        for sub_type, sub_data in swf_timeline.iter_tags(data, 4):
            if sub_type == 1:  # ShowFrame
                cur_frame += 1
            elif sub_type == 15 and len(sub_data) >= 3:  # StartSound
                sound_id = struct.unpack_from("<H", sub_data, 0)[0]
                flags = sub_data[2]
                cues.append(
                    {
                        "frame": cur_frame,
                        "swf_sound_id": sound_id,
                        "stop": bool(flags & 0x20),
                    }
                )
        cues_by_sprite[sp_id] = cues
    return cues_by_sprite


def parse_character_voice_defs(main_mc_path: pathlib.Path, func_name: str) -> dict:
    """Extract defineHurtSound, defineHurtFlySound, and defineDieSound symbol names."""
    text = main_mc_path.read_text(encoding="utf-8", errors="replace")
    m_start = re.search(rf"internal function {re.escape(func_name)}\(\)\s*:\s*\*", text)
    if not m_start:
        return {"hurt": [], "hurt_fly": [], "die": []}
    m_end = re.search(r"\n\s*internal function frame\d+\(", text[m_start.end() :])
    block = (
        text[m_start.end() : m_start.end() + m_end.start()]
        if m_end
        else text[m_start.end() :]
    )

    def _find(method: str) -> list[str]:
        m = re.search(rf"\$fighter_ctrler\.{method}\(([^)]*)\)", block)
        if not m:
            return []
        return [s.strip() for s in m.group(1).split(",") if s.strip()]

    return {
        "hurt": _find("defineHurtSound"),
        "hurt_fly": _find("defineHurtFlySound"),
        "die": _find("defineDieSound"),
    }


def extract_fired_projectile_names(clips: list[dict]) -> tuple[str, ...]:
    """Return ordered unique projectile names spawned via `$mc_ctrler.fire(...)`."""
    found: list[str] = []
    for clip in clips:
        for ev in clip.get("events", []):
            if ev.get("controller") == "mc_ctrler" and ev.get("method") == "fire":
                args = ev.get("args", [])
                if args and args[0] != "§§pop()" and args[0] not in found:
                    found.append(args[0])
    return tuple(found)


def parse_add_attacker_cfg(args: list[str]) -> dict:
    """Parse `$*_ctrler.addAttacker(name, params)` spawn config into canonical dictionary."""
    cfg: dict = {
        "move_to_target_x": False,
        "move_to_target_y": False,
        "has_offset_x": False,
        "has_offset_y": False,
        "offset_x": 0.0,
        "offset_y": 0.0,
        "follow_target_x": False,
        "follow_target_y": False,
        "apply_g": True,
    }
    if len(args) >= 2 and args[1].startswith("{"):
        try:
            parsed = json.loads(args[1])
            if isinstance(parsed.get("applyG"), bool):
                cfg["apply_g"] = parsed["applyG"]
            x_val = parsed.get("x")
            if isinstance(x_val, dict):
                cfg["move_to_target_x"] = bool(x_val.get("moveToTarget", False))
                cfg["follow_target_x"] = bool(x_val.get("followTarget", False))
                if "offset" in x_val:
                    cfg["has_offset_x"] = True
                    cfg["offset_x"] = float(x_val["offset"])
                if isinstance(x_val.get("range"), list) and len(x_val["range"]) == 2:
                    cfg["range_x"] = [float(x_val["range"][0]), float(x_val["range"][1])]
            elif isinstance(x_val, (int, float)):
                cfg["has_offset_x"] = True
                cfg["offset_x"] = float(x_val)
            y_val = parsed.get("y")
            if isinstance(y_val, dict):
                cfg["move_to_target_y"] = bool(y_val.get("moveToTarget", False))
                cfg["follow_target_y"] = bool(y_val.get("followTarget", False))
                if "offset" in y_val:
                    cfg["has_offset_y"] = True
                    cfg["offset_y"] = float(y_val["offset"])
                if isinstance(y_val.get("range"), list) and len(y_val["range"]) == 2:
                    cfg["range_y"] = [float(y_val["range"][0]), float(y_val["range"][1])]
            elif isinstance(y_val, (int, float)):
                cfg["has_offset_y"] = True
                cfg["offset_y"] = float(y_val)
        except json.JSONDecodeError:
            pass
    return cfg


def extract_spawned_attackers(clips: list[dict]) -> dict[str, dict]:
    """Return ordered unique attacker names -> parsed spawn config from `$mc_ctrler.addAttacker(...)`."""
    attackers: dict[str, dict] = {}
    for clip in clips:
        for ev in clip.get("events", []):
            if ev.get("controller") == "mc_ctrler" and ev.get("method") == "addAttacker":
                args = ev.get("args", [])
                if not args or args[0] == "§§pop()":
                    continue
                name = args[0]
                cfg = parse_add_attacker_cfg(args)
                if name not in attackers or (len(args) >= 2 and args[1].startswith("{")):
                    attackers[name] = cfg
    return attackers


def _collect_spawn_placements(
    parent_sprite: swf_timeline.SpriteTimeline,
    names: set[str],
) -> dict[str, dict]:
    found: dict[str, dict] = {}
    for f_idx, frame in enumerate(parent_sprite.frames):
        f1 = f_idx + 1
        for _depth, entry in sorted(frame.items()):
            if entry.name not in names:
                continue
            pname = entry.name
            cid = entry.character_id
            rec = found.setdefault(pname, {}).setdefault(
                cid,
                {
                    "id": pname,
                    "sprite_id": cid,
                    "spawn_placements": [],
                },
            )
            rec["spawn_placements"].append(
                {
                    "parent_frame": f1,
                    "offset_x": round(entry.matrix.tx, 2),
                    "offset_y": round(entry.matrix.ty, 2),
                    "scale_x": round(entry.matrix.a, 4),
                    "scale_y": round(entry.matrix.d, 4),
                }
            )
    return found


def extract_projectiles_metadata(
    doc: swf_timeline.SwfDocument,
    variant_id: str,
    parent_sprite_id: int,
    projectile_names: tuple[str, ...],
    attacker_configs: dict[str, dict] | None = None,
    scripts_by_symbol: dict[int, pathlib.Path] | None = None,
    hit_ids: set[str] | None = None,
) -> dict:
    """Extract projectile and addAttacker sprite definitions."""
    parent_sprite = doc.sprites[parent_sprite_id]
    attacker_configs = attacker_configs or {}
    scripts_by_symbol = scripts_by_symbol or {}
    target_names = set(projectile_names) | set(attacker_configs.keys())
    found = _collect_spawn_placements(parent_sprite, target_names)

    projectiles: list[dict] = []
    for pname in projectile_names:
        if pname not in found:
            continue
        info = next(iter(found[pname].values()))
        cid = info["sprite_id"]
        csp = doc.sprites.get(cid)
        if not csp:
            continue

        hit_areas: dict[str, dict] = {}
        frame_visual_bounds: dict[str, dict] = {}
        union_vis: swf_timeline.Rect | None = None

        for pf in range(len(csp.frames)):
            pf1 = pf + 1
            insts = doc.collect_frame_instances(cid, pf)
            main_rect: swf_timeline.Rect | None = None
            vis_rect: swf_timeline.Rect | None = None
            for inst in insts:
                nm = inst.get("name")
                path = inst.get("path", "")
                if nm == "main" or path == "main" or path.startswith("main."):
                    if inst.get("is_named_clip"):
                        main_rect = (
                            inst["bounds"]
                            if main_rect is None
                            else main_rect.union(inst["bounds"])
                        )
                    continue
                r = inst["bounds"]
                vis_rect = r if vis_rect is None else vis_rect.union(r)

            if main_rect is not None:
                hit_areas[str(pf1)] = main_rect.to_int_bounds()
            if vis_rect is not None:
                frame_visual_bounds[str(pf1)] = vis_rect.to_int_bounds()
                union_vis = vis_rect if union_vis is None else union_vis.union(vis_rect)

        # AS3 Bullet.as:246-256: use child "main" bounds when present; else mc.getBounds(owner).
        default_hit = (
            hit_areas.get("1")
            or (next(iter(hit_areas.values())) if hit_areas else None)
            or frame_visual_bounds.get("1")
            or (union_vis.to_int_bounds() if union_vis else None)
        )
        labels_by_name = {lbl: f for f, lbl in sorted(csp.labels.items())}
        first_spawn = info["spawn_placements"][0]
        projectiles.append(
            {
                "id": pname,
                "sprite_id": cid,
                "total_frames": csp.frame_count,
                "fps": 30,
                "labels": labels_by_name,
                "loop_start_frame": labels_by_name.get("loop_start", 1),
                "loop_trigger_frame": labels_by_name.get("loop"),
                "timeout_label_frame": labels_by_name.get("timeout"),
                "hit_label_frame": labels_by_name.get("hit"),
                "default_spawn_offset": {
                    "x": first_spawn["offset_x"],
                    "y": first_spawn["offset_y"],
                    "scale_x": first_spawn["scale_x"],
                    "scale_y": first_spawn["scale_y"],
                },
                "default_hit_area": default_hit,
                "hit_areas_by_frame": hit_areas,
                "union_visual_bounds": union_vis.to_int_bounds() if union_vis else None,
                "frame_visual_bounds": frame_visual_bounds,
                "spawn_placements": info["spawn_placements"],
            }
        )

    attackers: list[dict] = []
    # getChildByName resolves the current display list. A name may identify
    # several MovieClips with independent labels, collision and controller code.
    placements = {}
    definitions = (
        (name, config, cid, info)
        for name, config in attacker_configs.items()
        for cid, info in found.get(name, {}).items()
    )
    for aname, spawn_cfg, cid, info in definitions:
        csp = doc.sprites.get(cid)
        if not csp:
            continue

        hitboxes_by_frame: dict[str, list[dict]] = {}
        check_rects_by_frame: dict[str, list[dict]] = {}
        frame_visual_bounds: dict[str, dict] = {}
        union_vis: swf_timeline.Rect | None = None
        for pf in range(len(csp.frames)):
            pf1 = pf + 1
            insts = doc.collect_frame_instances(cid, pf)
            frame_hits: list[dict] = []
            frame_checks: list[dict] = []
            vis_rect: swf_timeline.Rect | None = None
            for inst in insts:
                nm = inst.get("name")
                path = inst.get("path", "")
                parts = path.split(".") if path else []
                if hit_ids is not None:
                    # Assist attackers name hitboxes by `defineAction` id (`atm1`, `atm2`) and
                    # sensors by `atm0` or `*ckm`.
                    if inst.get("is_named_clip") and nm and len(parts) <= 1 and (
                        nm in hit_ids or nm.endswith("atm")
                    ):
                        frame_hits.append({"id": nm, **inst["bounds"].to_int_bounds()})
                        continue
                    if inst.get("is_named_clip") and nm and len(parts) <= 1 and (
                        "atm" in nm or "ckm" in nm
                    ):
                        frame_checks.append({"id": nm, **inst["bounds"].to_int_bounds()})
                        continue
                    if any(("atm" in p or "ckm" in p or p == "bdmn") for p in parts):
                        continue
                else:
                    if inst.get("is_named_clip") and nm and is_collision_marker(nm):
                        if nm.endswith("atm"):
                            frame_hits.append({"id": nm, **inst["bounds"].to_int_bounds()})
                        elif nm.endswith("ckm"):
                            frame_checks.append({"id": nm, **inst["bounds"].to_int_bounds()})
                        continue
                    if any(is_collision_marker(p) for p in parts):
                        continue
                r = inst["bounds"]
                vis_rect = r if vis_rect is None else vis_rect.union(r)

            if frame_hits:
                hitboxes_by_frame[str(pf1)] = frame_hits
            if frame_checks:
                check_rects_by_frame[str(pf1)] = frame_checks
            if vis_rect is not None:
                frame_visual_bounds[str(pf1)] = vis_rect.to_int_bounds()
                union_vis = vis_rect if union_vis is None else union_vis.union(vis_rect)

        labels_by_name = {lbl: f for f, lbl in sorted(csp.labels.items())}
        first_spawn = info["spawn_placements"][0]
        script_path = scripts_by_symbol.get(cid)
        timeline_events = (
            parse_attacker_timeline_events(script_path) if script_path else []
        )
        atk_entry = {
            "id": aname,
            "sprite_id": cid,
            "total_frames": csp.frame_count,
            "fps": 30,
            "labels": labels_by_name,
            "spawn_params": spawn_cfg,
            "timeline_events": timeline_events,
            "default_spawn_offset": {
                "x": first_spawn["offset_x"],
                "y": first_spawn["offset_y"],
                "scale_x": first_spawn["scale_x"],
                "scale_y": first_spawn["scale_y"],
            },
            "hitboxes_by_frame": hitboxes_by_frame,
            "union_visual_bounds": union_vis.to_int_bounds() if union_vis else None,
            "frame_visual_bounds": frame_visual_bounds,
            "spawn_placements": info["spawn_placements"],
        }
        if len(found[aname]) > 1:
            atk_entry["atlas_key"] = f"{aname}#{cid}"
            frames = placements.setdefault(aname, {})
            for place in info["spawn_placements"]:
                frame = place["parent_frame"]
                if frame in frames:
                    raise ValueError(f"{variant_id}: ambiguous {aname} placement at frame {frame}")
                frames[frame] = {
                    "sprite_id": cid,
                    "x_fp": round(place["offset_x"] * 256),
                    "y_fp": round(place["offset_y"] * 256),
                }
        if check_rects_by_frame:
            atk_entry["check_rects_by_frame"] = check_rects_by_frame
        attackers.append(atk_entry)

    return {
        "character_id": variant_id,
        "projectiles": projectiles,
        "attackers": attackers,
        **({"attacker_placements": placements} if placements else {}),
    }


def extract_nested_animations_metadata(
    doc: swf_timeline.SwfDocument,
    variant_id: str,
    parent_sprite_id: int,
    excluded_names: set[str] | None = None,
) -> dict:
    """Extract multi-frame visual child MovieClip metadata & parent timeline placements."""
    parent_sprite = doc.sprites[parent_sprite_id]
    excluded_names = excluded_names or set()
    child_runs: dict[int, list[dict]] = {}

    active: dict[tuple[int, int], dict] = {}
    for f_idx, frame in enumerate(parent_sprite.frames):
        f1 = f_idx + 1
        seen_keys: set[tuple[int, int]] = set()
        non_collision_entries = [
            (d, e)
            for d, e in frame.items()
            if not is_collision_marker(e.name) and e.name not in excluded_names
        ]
        for depth, entry in sorted(frame.items()):
            csp = doc.sprites.get(entry.character_id)
            if not csp or csp.frame_count < 2:
                continue
            if is_collision_marker(entry.name) or entry.name in excluded_names:
                continue
            replaces_parent = len(non_collision_entries) == 1
            key = (entry.character_id, depth)
            seen_keys.add(key)
            mat_dict = {
                "a": round(entry.matrix.a, 6),
                "b": round(entry.matrix.b, 6),
                "c": round(entry.matrix.c, 6),
                "d": round(entry.matrix.d, 6),
                "tx": round(entry.matrix.tx, 3),
                "ty": round(entry.matrix.ty, 3),
            }
            cx = entry.color_transform
            cx_dict = {
                "r_mult": round(cx.r_mult, 4),
                "g_mult": round(cx.g_mult, 4),
                "b_mult": round(cx.b_mult, 4),
                "a_mult": round(cx.a_mult, 4),
                "r_add": cx.r_add,
                "g_add": cx.g_add,
                "b_add": cx.b_add,
                "a_add": cx.a_add,
            }
            cur = active.get(key)
            if (
                cur is not None
                and cur["parent_frame_end"] == f1 - 1
                and cur["matrix"] == mat_dict
                and cur["color_transform"] == cx_dict
                and cur["visible"] == entry.visible
                and cur.get("replaces_parent", False) == replaces_parent
            ):
                cur["parent_frame_end"] = f1
            else:
                if cur is not None:
                    child_runs.setdefault(entry.character_id, []).append(cur)
                active[key] = {
                    "depth": depth,
                    "name": entry.name,
                    "parent_frame_start": f1,
                    "parent_frame_end": f1,
                    "visible": entry.visible,
                    "replaces_parent": replaces_parent,
                    "matrix": mat_dict,
                    "color_transform": cx_dict,
                }
        for key in list(active.keys()):
            if key not in seen_keys:
                cid, _ = key
                child_runs.setdefault(cid, []).append(active.pop(key))

    for key, run in list(active.items()):
        child_runs.setdefault(key[0], []).append(run)

    children: list[dict] = []
    for cid in sorted(child_runs):
        csp = doc.sprites[cid]
        stop_frames = [f for f, lbl in sorted(csp.labels.items()) if lbl == "stop"]
        frame_vis: dict[str, dict] = {}
        union_vis: swf_timeline.Rect | None = None
        for pf in range(csp.frame_count):
            insts = doc.collect_frame_instances(cid, pf)
            r: swf_timeline.Rect | None = None
            for inst in insts:
                ir = inst["bounds"]
                r = ir if r is None else r.union(ir)
            if r is not None:
                frame_vis[str(pf + 1)] = r.to_int_bounds()
                union_vis = r if union_vis is None else union_vis.union(r)

        runs = sorted(
            child_runs[cid],
            key=lambda x: (x["parent_frame_start"], x["depth"]),
        )
        children.append(
            {
                "sprite_id": cid,
                "total_frames": csp.frame_count,
                "fps": 30,
                "labels": {str(f): lbl for f, lbl in sorted(csp.labels.items())},
                "stop_frame": stop_frames[0] if stop_frames else None,
                "loop": len(stop_frames) == 0,
                "union_visual_bounds": union_vis.to_int_bounds() if union_vis else None,
                "frame_visual_bounds": frame_vis,
                "placements": runs,
            }
        )

    return {
        "character_id": variant_id,
        "parent_sprite_id": parent_sprite_id,
        "children": children,
    }


def extract_single_character(
    variant_id: str,
    spec: dict,
    doc: swf_timeline.SwfDocument,
    fighter_by_id: dict[str, ET.Element],
    swf_frame_to_id: dict[tuple[str, int], str],
    start_sounds: list[dict],
    scripts_by_symbol: dict[int, pathlib.Path],
    out_root: pathlib.Path,
) -> str:
    """Extract and write all JSON metadata files for a single character variant."""
    scripts_dir = pathlib.Path(spec["scripts_dir"])
    main_mc_path = scripts_dir / "main_mc.as"
    timeline_script = scripts_dir / spec["timeline_script"]
    if not timeline_script.is_file() and spec["sprite_id"] in scripts_by_symbol:
        timeline_script = scripts_by_symbol[spec["sprite_id"]]

    data = extract_character_metadata(
        doc=doc,
        variant_id=variant_id,
        spec=spec,
        fighter_by_id=fighter_by_id,
        swf_frame_to_id=swf_frame_to_id,
        main_mc_path=main_mc_path,
        timeline_script_path=timeline_script,
    )
    fired_names = extract_fired_projectile_names(data["clips"])
    attacker_configs = extract_spawned_attackers(data["clips"])
    projectiles_doc = extract_projectiles_metadata(
        doc=doc,
        variant_id=variant_id,
        parent_sprite_id=spec["sprite_id"],
        projectile_names=fired_names,
        attacker_configs=attacker_configs,
        scripts_by_symbol=scripts_by_symbol,
    )
    excluded_nested = set(fired_names) | set(attacker_configs.keys())
    nested_doc = extract_nested_animations_metadata(
        doc=doc,
        variant_id=variant_id,
        parent_sprite_id=spec["sprite_id"],
        excluded_names=excluded_nested,
    )
    sound_cues_doc = {
        "character_id": variant_id,
        "sprite_id": spec["sprite_id"],
        "exported_sounds_dir": spec["exported_sounds"],
        "timeline_cues": start_sounds,
        "voices": parse_character_voice_defs(main_mc_path, spec["main_mc_func"]),
    }

    out_dir = out_root / variant_id
    out_dir.mkdir(parents=True, exist_ok=True)

    # Extract any referenced internal stances (`main_mc::gotoAndStop(N)` e.g. sasuke_susanoo frame 3)
    target_stance_frames = sorted(
        {
            int(ev["args"][0])
            for clip in data["clips"]
            for ev in clip.get("events", [])
            if ev.get("controller") == "main_mc"
            and ev.get("method") == "gotoAndStop"
            and ev.get("args")
            and re.fullmatch(r"\d+", str(ev["args"][0]))
            and int(ev["args"][0]) != int(spec["root_frame"])
        }
    )
    stances_list: list[dict] = []
    if target_stance_frames:
        fmap = _discover_stance_sprite_map(doc)
        swf_sounds = extract_sprite_start_sounds(
            pathlib.Path(spec["swf_path"]),
            {fmap[rf] for rf in target_stance_frames if rf in fmap},
        )
        for rf in target_stance_frames:
            st_sid = fmap.get(rf)
            st_script = scripts_by_symbol.get(st_sid) if st_sid else None
            if not st_sid or not st_script or not st_script.is_file() or st_sid not in doc.sprites:
                continue
            st_sprite = doc.sprites[st_sid]
            st_func = f"frame{rf}"
            st_body = _extract_main_mc_func_body(main_mc_path, st_func)
            st_skills = parse_define_actions(main_mc_path, st_func)
            st_mv = parse_movement_stats(main_mc_path, st_func)
            st_def_type = int(st_mv.pop("defense_type", 0))
            st_start_steel = bool(re.search(r"setSteelBody\s*\(\s*true\s*\)", st_body))
            st_events = parse_timeline_events(st_script)
            st_clips = build_animation_clips(st_sprite, st_events)
            # Frame 1 initialization logic (runs when `main_mc.gotoAndStop(rf)` enters the child clip)
            st_first_start = st_clips[0]["start_frame"] if st_clips else 2
            st_enter_events = [
                {"frame": f_idx, **ev}
                for f_idx in range(1, st_first_start)
                for ev in st_events.get(f_idx, [])
            ]
            st_union, st_fbounds, st_cols = _extract_sprite_collisions_and_bounds(doc, st_sid)
            st_fired = extract_fired_projectile_names(st_clips)
            st_attackers = extract_spawned_attackers(st_clips + [{"events": st_enter_events}])
            st_proj = extract_projectiles_metadata(
                doc=doc,
                variant_id=variant_id,
                parent_sprite_id=st_sid,
                projectile_names=st_fired,
                attacker_configs=st_attackers,
                scripts_by_symbol=scripts_by_symbol,
            )
            st_cues = {
                "character_id": variant_id,
                "sprite_id": st_sid,
                "exported_sounds_dir": spec["exported_sounds"],
                "timeline_cues": swf_sounds.get(st_sid, []),
                "voices": parse_character_voice_defs(main_mc_path, st_func),
            }
            st_char_stub = {
                "id": f"{variant_id}::stance_{rf}",
                "movement": st_mv,
                "defense_type": st_def_type,
                "skills": st_skills,
                "transformations": [],
            }
            st_fp = _compute_gameplay_fingerprint(
                st_char_stub,
                st_clips + [{"label": "__enter__", "events": st_enter_events}],
                st_cols,
                st_proj,
            )
            stances_list.append(
                {
                    "root_frame": rf,
                    "sprite_id": st_sid,
                    "name": f"form_susanoo" if variant_id == "sasuke_susanoo" and rf == 3 else f"stance_{rf}",
                    "timeline_frames": len(st_sprite.frames),
                    "start_steel_body": st_start_steel,
                    "defense_type": st_def_type,
                    "movement": st_mv,
                    "skills": st_skills,
                    "clips": st_clips,
                    "enter_events": st_enter_events,
                    "union_visual_bounds": st_union.to_int_bounds() if st_union else None,
                    "frame_visual_bounds": {str(k): v for k, v in sorted(st_fbounds.items())},
                    "collision": {
                        "character_id": variant_id,
                        "coordinate_space": "character_origin_pixels",
                        "frames": {str(k): v for k, v in sorted(st_cols.items())},
                    },
                    "atlas": {
                        "character_id": variant_id,
                        "max_page_size": 2048,
                        "padding": 2,
                        "canvas_origin": {"x": 0, "y": 0},
                        "pages": [],
                        "frames": {},
                    },
                    "projectiles": st_proj,
                    "projectile_atlas": None,
                    "sound_cues": st_cues,
                    "gameplay_fingerprint_sha256": st_fp,
                }
            )
        data["character"]["internal_stances"] = [
            {
                "root_frame": st["root_frame"],
                "sprite_id": st["sprite_id"],
                "name": st["name"],
                "gameplay_fingerprint_sha256": st["gameplay_fingerprint_sha256"],
            }
            for st in stances_list
        ]
        (out_dir / "internal_stances.json").write_text(
            json.dumps(
                {"character_id": variant_id, "stances": stances_list},
                ensure_ascii=False,
                indent=2,
                sort_keys=True,
            ),
            encoding="utf-8",
        )
    else:
        st_path_old = out_dir / "internal_stances.json"
        if st_path_old.is_file():
            st_path_old.unlink()

    data["character"]["gameplay_fingerprint_sha256"] = _compute_gameplay_fingerprint(
        data["character"],
        data["clips"],
        data["collisions"],
        projectiles_doc,
    )
    if stances_list:
        h_combo = hashlib.sha256(
            (
                data["character"]["gameplay_fingerprint_sha256"]
                + ":"
                + ",".join(st["gameplay_fingerprint_sha256"] for st in stances_list)
            ).encode("utf-8")
        ).hexdigest()
        data["character"]["gameplay_fingerprint_sha256"] = h_combo

    (out_dir / "character.json").write_text(
        json.dumps(data["character"], ensure_ascii=False, indent=2, sort_keys=True), encoding="utf-8"
    )
    (out_dir / "animations.json").write_text(
        json.dumps(
            {
                "character_id": variant_id,
                "fps": 30,
                "union_visual_bounds": data["union_visual_bounds"],
                "frame_visual_bounds": data["frame_visual_bounds"],
                "clips": data["clips"],
                "stopped_entry_frames": stopped_entry_frames(data["clips"]),
            },
            ensure_ascii=False,
            indent=2,
            sort_keys=True,
        ),
        encoding="utf-8",
    )
    (out_dir / "collision.json").write_text(
        json.dumps(
            {
                "character_id": variant_id,
                "coordinate_space": "character_origin_pixels",
                "frames": data["collisions"],
            },
            ensure_ascii=False,
            indent=2,
            sort_keys=True,
        ),
        encoding="utf-8",
    )
    (out_dir / "projectiles.json").write_text(
        json.dumps(projectiles_doc, ensure_ascii=False, indent=2, sort_keys=True), encoding="utf-8"
    )
    (out_dir / "nested_animations.json").write_text(
        json.dumps(nested_doc, ensure_ascii=False, indent=2, sort_keys=True), encoding="utf-8"
    )
    (out_dir / "sound_cues.json").write_text(
        json.dumps(sound_cues_doc, ensure_ascii=False, indent=2, sort_keys=True), encoding="utf-8"
    )
    return (
        f"[{variant_id}] clips={len(data['clips'])}, skills={len(data['character']['skills'])}, "
        f"collision_frames={len(data['collisions'])}, "
        f"projectiles={len(projectiles_doc['projectiles'])}, "
        f"attackers={len(projectiles_doc['attackers'])}, "
        f"nested_children={len(nested_doc['children'])}, "
        f"sound_cues={len(sound_cues_doc['timeline_cues'])}, "
        f"transforms={len(data['character']['transformations'])}"
    )


def extract_variants(
    fighter_xml: pathlib.Path,
    out_root: pathlib.Path,
    characters: list[str] | None = None,
    workers: int = 1,
    specs: dict[str, dict] | None = None,
) -> list[str]:
    """Run character metadata extraction across selected catalog variants (supports bounded parallelism)."""
    all_specs = specs if specs is not None else discover_conversion_specs(fighter_xml=fighter_xml)
    if characters is not None:
        selected = list(characters)
    else:
        selected = [
            cid
            for cid, sp in sorted(all_specs.items())
            if sp.get("native_status") == "implemented" or (out_root / cid / "character.json").is_file()
        ]
    unknown = [c for c in selected if c not in all_specs]
    if unknown:
        raise ValueError(f"Unknown character variants: {unknown}")

    fighter_by_id, swf_frame_to_id = parse_fighter_xml_index(fighter_xml)

    # Preload per-SWF documents, StartSound tables, and script indexes once per SWF
    docs: dict[str, swf_timeline.SwfDocument] = {}
    sounds_by_swf: dict[str, dict[int, list[dict]]] = {}
    scripts_by_dir: dict[str, dict[int, pathlib.Path]] = {}
    for cid in selected:
        spec = all_specs[cid]
        swf_p = spec["swf_path"]
        if swf_p not in docs:
            docs[swf_p] = swf_timeline.SwfDocument.from_file(pathlib.Path(swf_p))
            same_swf_ids = {
                all_specs[c]["sprite_id"] for c in selected if all_specs[c]["swf_path"] == swf_p
            }
            sounds_by_swf[swf_p] = extract_sprite_start_sounds(pathlib.Path(swf_p), same_swf_ids)
        sdir = spec["scripts_dir"]
        if sdir not in scripts_by_dir:
            scripts_by_dir[sdir] = index_scripts_by_symbol(pathlib.Path(sdir))

    def _run_one(cid: str) -> str:
        spec = all_specs[cid]
        return extract_single_character(
            variant_id=cid,
            spec=spec,
            doc=docs[spec["swf_path"]],
            fighter_by_id=fighter_by_id,
            swf_frame_to_id=swf_frame_to_id,
            start_sounds=sounds_by_swf[spec["swf_path"]].get(spec["sprite_id"], []),
            scripts_by_symbol=scripts_by_dir[spec["scripts_dir"]],
            out_root=out_root,
        )

    worker_count = max(1, min(workers, len(selected) or 1))
    if worker_count == 1:
        return [_run_one(cid) for cid in selected]

    with concurrent.futures.ThreadPoolExecutor(max_workers=worker_count) as pool:
        return list(pool.map(_run_one, selected))


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Extract fighter animation metadata, collisions, projectiles, and voices."
    )
    parser.add_argument(
        "--fighter-xml",
        type=pathlib.Path,
        default=pathlib.Path("imported/assets/config/fighter.xml"),
    )
    parser.add_argument(
        "--out",
        type=pathlib.Path,
        default=pathlib.Path("generated/characters"),
    )
    parser.add_argument(
        "--characters",
        default="",
        help="Comma-separated list of variants to extract (default: all configured variants).",
    )
    parser.add_argument(
        "--workers",
        type=int,
        default=2,
        help="Max concurrent extraction workers (default: 2).",
    )
    args = parser.parse_args()
    chars = [c.strip() for c in args.characters.split(",") if c.strip()] or None
    for summary in extract_variants(args.fighter_xml, args.out, characters=chars, workers=args.workers):
        print(summary)


if __name__ == "__main__":
    main()
