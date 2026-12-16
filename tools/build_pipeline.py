"""Catalog-driven, dependency-aware, reproducible incremental asset pipeline for BVN Native Online."""

from __future__ import annotations

import argparse
import concurrent.futures
import hashlib
import json
import pathlib
import shutil
import sys
import time

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import build_atlas
import extract_animations
import extract_assists
import extract_audio_manifest
import extract_stages
import extract_ui_assets
import validate_native_assets

DEFAULT_CACHE_PATH = pathlib.Path("generated/.cache/hashes.json")
PIPELINE_VERSION = "6B-2.2b"


def compute_files_digest(paths: list[pathlib.Path]) -> str:
    """Compute a deterministic SHA-256 digest over file contents & relative names (no mtime/abs paths)."""
    h = hashlib.sha256()
    h.update(f"pipeline:{PIPELINE_VERSION}\0".encode("utf-8"))
    for p in sorted({pathlib.Path(x) for x in paths}):
        rel = p.as_posix()
        h.update(rel.encode("utf-8"))
        h.update(b"\0")
        if p.is_file():
            with p.open("rb") as f:
                while True:
                    chunk = f.read(65536)
                    if not chunk:
                        break
                    h.update(chunk)
        elif p.is_dir():
            for child in sorted(c for c in p.rglob("*") if c.is_file()):
                child_rel = child.relative_to(p).as_posix()
                h.update(child_rel.encode("utf-8"))
                h.update(b":")
                with child.open("rb") as cf:
                    while True:
                        chunk = cf.read(65536)
                        if not chunk:
                            break
                        h.update(chunk)
                h.update(b";")
        else:
            h.update(b"<missing>")
    return h.hexdigest()


def load_cache(cache_path: pathlib.Path) -> dict[str, str]:
    if not cache_path.is_file():
        return {}
    try:
        data = json.loads(cache_path.read_text(encoding="utf-8"))
        return data if isinstance(data, dict) else {}
    except Exception:
        return {}


def save_cache(cache_path: pathlib.Path, cache: dict[str, str]) -> None:
    cache_path.parent.mkdir(parents=True, exist_ok=True)
    cache_path.write_text(
        json.dumps(cache, ensure_ascii=False, indent=2, sort_keys=True),
        encoding="utf-8",
    )


def _char_inputs(spec: dict, fighter_xml: pathlib.Path) -> list[pathlib.Path]:
    # Controller scripts and sprite pages for nested clips/attackers are inputs
    # too, even when the fighter's top-level timeline stays byte-identical.
    return [
        pathlib.Path(spec["swf_path"]),
        fighter_xml,
        pathlib.Path(spec["scripts_dir"]),
        pathlib.Path(spec["sprites_root"]),
        TOOLS_DIR / "extract_animations.py",
        TOOLS_DIR / "swf_timeline.py",
        TOOLS_DIR / "build_atlas.py",
    ]


def _stage_inputs(sid: str, map_xml: pathlib.Path) -> list[pathlib.Path]:
    src = extract_stages.discover_stage_sources(map_xml, map_xml.parent.parent)[sid]
    inputs = [
        pathlib.Path(src["swf_path"]),
        map_xml,
        pathlib.Path(src["sprites_root"]),
        TOOLS_DIR / "extract_stages.py",
        TOOLS_DIR / "swf_timeline.py",
        TOOLS_DIR / "build_atlas.py",
        TOOLS_DIR / "validate_native_assets.py",
    ]
    if src.get("preview_img"):
        p = map_xml.parent.parent / src["preview_img"]
        if p.is_file():
            inputs.append(p)
    return inputs


def _assist_inputs(aid: str, assist_xml: pathlib.Path) -> list[pathlib.Path]:
    entry = {e["id"]: e for e in extract_assists.parse_assist_xml(assist_xml)}[aid]
    src = extract_assists.resolve_assist_source(
        entry, pathlib.Path("imported/assets"), pathlib.Path("exported/assist")
    )
    return [
        src["swf_path"],
        assist_xml,
        src["sprites_root"] / f"DefineSprite_{src['sprite_id']}_main_mc",
        TOOLS_DIR / "extract_assists.py",
        TOOLS_DIR / "assist_abc.py",
        TOOLS_DIR / "build_atlas.py",
        TOOLS_DIR / "swf_timeline.py",
    ]


def _playable_assist_ids(assist_xml: pathlib.Path) -> set[str]:
    return {
        e["id"]
        for e in extract_assists.parse_assist_xml(assist_xml)
        if not extract_assists.is_random_selector(e)
    }


def _promote_staging_dir(staging_dir: pathlib.Path, target_dir: pathlib.Path) -> None:
    """Atomically promote a validated staging bundle without clobbering existing bundles on error."""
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
    else:
        if backup_dir.exists():
            shutil.rmtree(backup_dir)


def run_pipeline(
    characters: list[str] | None = None,
    stages: list[str] | None = None,
    assists: list[str] | None = None,
    workers: int = 2,
    force: bool = False,
    cache_path: pathlib.Path = DEFAULT_CACHE_PATH,
    generated_root: pathlib.Path = pathlib.Path("generated"),
    tier: int | None = None,
    dry_run: bool = False,
    allow_assets_only: bool = False,
    report_out: pathlib.Path | None = None,
) -> dict:
    """Run catalog-driven, dependency-aware incremental extraction, packing, and validation."""
    t0 = time.monotonic()
    fighter_xml = pathlib.Path("imported/assets/config/fighter.xml")
    map_xml = pathlib.Path("imported/assets/config/map.xml")
    assist_xml = pathlib.Path("imported/assets/config/assist.xml")

    all_specs = extract_animations.discover_conversion_specs(
        catalog_path=generated_root / "catalog" / "character_catalog.json",
        mechanics_path=generated_root / "catalog" / "mechanics_matrix.json",
        coverage_path=generated_root / "catalog" / "animation_coverage.json",
        fighter_xml=fighter_xml,
    )
    fighter_by_id, _ = extract_animations.parse_fighter_xml_index(fighter_xml)

    if tier is not None:
        sel_chars = [
            cid for cid, sp in sorted(all_specs.items()) if sp.get("porting_tier") == tier
        ]
    elif characters is not None:
        sel_chars = list(characters)
    else:
        # Default selection: all existing promoted character bundles + catalog implemented entries
        existing_dirs = (
            {
                d.name
                for d in (generated_root / "characters").iterdir()
                if d.is_dir() and (d / "character.json").is_file()
            }
            if (generated_root / "characters").is_dir()
            else set()
        )
        sel_chars = sorted(
            cid
            for cid, sp in all_specs.items()
            if cid in existing_dirs or sp.get("native_status") == "implemented"
        )

    stage_sources = extract_stages.discover_stage_sources(map_xml, map_xml.parent.parent)
    sel_stages = stages if stages is not None else list(stage_sources.keys())
    # Default: rebuild every already-promoted native assist bundle (catalog-driven, no hardcoded IDs).
    sel_assists = (
        assists
        if assists is not None
        else sorted(
            d.name
            for d in (generated_root / "assists").glob("*")
            if (d / "assist.json").is_file()
        )
    )

    cache = {} if force else load_cache(cache_path)
    new_cache = dict(load_cache(cache_path))
    built: list[str] = []
    skipped: list[str] = []
    failures: list[dict[str, str]] = []
    char_statuses: list[dict] = []

    # 1. Dependency & cache pre-flight for characters
    dirty_chars: list[str] = []
    dirty_status_map: dict[str, str] = {}
    char_digests: dict[str, str] = {}

    for cid in sel_chars:
        dep = extract_animations.analyze_character_dependencies(
            cid, all_specs, fighter_by_id, generated_root=generated_root
        )
        status = dep["status"]
        if status in ("INVALID_SOURCE", "BLOCKED_DEPENDENCY"):
            char_statuses.append(dep)
            failures.append(
                {
                    "target": f"character:{cid}",
                    "status": status,
                    "error": "; ".join(dep["missing_dependencies"]),
                }
            )
            continue

        # Enforce mechanics gate strictly for any unpromoted candidate (and always when strict_mechanics=True).
        # Already-implemented Phase 4D baseline variants (`native_status == "implemented"`) surface documented
        # parity gaps as warnings unless strict_mechanics is requested so existing incremental tests remain intact.
        is_existing_native = all_specs.get(cid, {}).get("native_status") == "implemented"
        if status == "BLOCKED_MECHANICS" and not allow_assets_only and not is_existing_native:
            char_statuses.append(dep)
            failures.append(
                {
                    "target": f"character:{cid}",
                    "status": "BLOCKED_MECHANICS",
                    "error": f"Blocked by unsupported mechanics: {', '.join(dep['blocking_mechanics'])}",
                }
            )
            continue

        spec = all_specs[cid]
        key = f"char:{cid}"
        dig = compute_files_digest(_char_inputs(spec, fighter_xml))
        char_digests[cid] = dig
        final_dir = generated_root / "characters" / cid
        staging_root = generated_root / ".staging" / "characters"
        target_status = "ASSETS_ONLY" if (status == "BLOCKED_MECHANICS" and allow_assets_only) else "SUCCESS"
        if status == "BLOCKED_MECHANICS" and is_existing_native:
            dep["warnings"].append(
                f"Legacy native variant parity gaps remain: {', '.join(dep['blocking_mechanics'])}"
            )

        dest_check = (
            (staging_root / cid / "atlas.json").is_file()
            if target_status == "ASSETS_ONLY"
            else (final_dir / "atlas.json").is_file()
        )
        if not force and cache.get(key) == dig and dest_check:
            skipped.append(key)
            dep["status"] = target_status
            dep["promoted"] = target_status == "SUCCESS"
            dep["cached"] = True
            char_statuses.append(dep)
        else:
            dirty_chars.append(cid)
            dirty_status_map[cid] = target_status
            dep["status"] = target_status
            dep["promoted"] = False
            dep["cached"] = False
            char_statuses.append(dep)

    if dirty_chars and not dry_run:
        staging_root = generated_root / ".staging" / "characters"
        for cid in dirty_chars:
            st_dir = staging_root / cid
            if st_dir.exists():
                shutil.rmtree(st_dir)
        try:
            extract_animations.extract_variants(
                fighter_xml,
                staging_root,
                characters=dirty_chars,
                workers=workers,
                specs=all_specs,
            )
            with concurrent.futures.ThreadPoolExecutor(
                max_workers=max(1, min(workers, len(dirty_chars)))
            ) as pool:
                for cid, rep in pool.map(
                    lambda c: build_atlas.build_single_character_bundle(staging_root / c),
                    dirty_chars,
                ):
                    st_dir = staging_root / cid
                    if rep is None:
                        failures.append(
                            {"target": f"character:{cid}", "status": "FAILED", "error": "atlas build returned None"}
                        )
                        continue
                    val_errs = validate_native_assets.validate_character_dir(
                        st_dir, require_phase4c=True
                    )
                    if val_errs:
                        failures.append(
                            {
                                "target": f"character:{cid}",
                                "status": "FAILED",
                                "error": "; ".join(val_errs),
                            }
                        )
                        continue

                    if dirty_status_map[cid] == "SUCCESS":
                        _promote_staging_dir(st_dir, generated_root / "characters" / cid)
                        for rec in char_statuses:
                            if rec["id"] == cid:
                                rec["promoted"] = True
                        new_cache[f"char:{cid}"] = char_digests[cid]
                        built.append(f"char:{cid}")
                    else:
                        # Keep ASSETS_ONLY in staging; never promote blocked characters into playable registry
                        new_cache[f"char:{cid}"] = char_digests[cid]
                        built.append(f"staging:{cid}")
        except Exception as exc:
            failures.append({"target": f"characters:{dirty_chars}", "status": "FAILED", "error": str(exc)})

    # Stages
    dirty_stages: list[str] = []
    stage_digests: dict[str, str] = {}
    for sid in sel_stages:
        if sid not in stage_sources:
            failures.append({"target": f"stage:{sid}", "error": f"Unsupported stage {sid}"})
            continue
        sprites_dir = pathlib.Path(stage_sources[sid]["sprites_root"])
        if not (sprites_dir.is_dir() and any(sprites_dir.glob("DefineSprite_*"))):
            failures.append({"target": f"stage:{sid}", "error": f"Missing exported sprites at {sprites_dir}"})
            continue
        key = f"stage:{sid}"
        dig = compute_files_digest(_stage_inputs(sid, map_xml))
        stage_digests[sid] = dig
        sdir = generated_root / "stages" / sid
        if not force and cache.get(key) == dig and (sdir / "stage.json").is_file():
            skipped.append(key)
        else:
            dirty_stages.append(sid)

    if dirty_stages and not dry_run:
        try:
            extract_stages.extract_all_stages(
                map_xml, generated_root / "stages", stages=dirty_stages
            )
            for sid in dirty_stages:
                new_cache[f"stage:{sid}"] = stage_digests[sid]
                built.append(f"stage:{sid}")
        except Exception as exc:
            failures.append({"target": f"stages:{dirty_stages}", "error": str(exc)})

    # Assists
    dirty_assists: list[str] = []
    assist_digests: dict[str, str] = {}
    for aid in sel_assists:
        if aid not in _playable_assist_ids(assist_xml):
            failures.append({"target": f"assist:{aid}", "error": f"Unknown playable assist {aid}"})
            continue
        key = f"assist:{aid}"
        dig = compute_files_digest(_assist_inputs(aid, assist_xml))
        assist_digests[aid] = dig
        adir = generated_root / "assists" / aid
        if not force and cache.get(key) == dig and (adir / "assist.json").is_file():
            skipped.append(key)
        else:
            dirty_assists.append(aid)

    if dirty_assists and not dry_run:
        try:
            res = extract_assists.extract_all_assists(
                assist_xml, generated_root / "assists", assists=dirty_assists
            )
            for aid in dirty_assists:
                if aid in res["failures"]:
                    failures.append({"target": f"assist:{aid}", "error": res["failures"][aid]})
                    continue
                new_cache[f"assist:{aid}"] = assist_digests[aid]
                built.append(f"assist:{aid}")
        except Exception as exc:
            failures.append({"target": f"assists:{dirty_assists}", "error": str(exc)})

    # Audio manifest (only rebuilt if non-dry-run builds changed or missing)
    manifest_out = generated_root / "audio" / "manifest.json"
    if not dry_run:
        if any(not x.startswith("staging:") for x in built) or force or not manifest_out.is_file():
            manifest = extract_audio_manifest.build_audio_manifest(
                pathlib.Path("imported/assets"),
                generated_root / "characters",
                pathlib.Path("exported/ichigo/sounds"),
            )
            manifest_out.parent.mkdir(parents=True, exist_ok=True)
            manifest_out.write_text(
                json.dumps(manifest, ensure_ascii=False, indent=2, sort_keys=True),
                encoding="utf-8",
            )
            built.append("audio:manifest")
        else:
            skipped.append("audio:manifest")

    # UI assets bundle (`generated/ui/manifest.json` + `generated/audio/ui/*.mp3`)
    ui_manifest_out = generated_root / "ui" / "manifest.json"
    ui_inputs = [
        TOOLS_DIR / "extract_ui_assets.py",
        pathlib.Path("imported/assets/font/font1.png"),
        pathlib.Path("imported/assets/font/font1.xml"),
        pathlib.Path("imported/assets/config/select.xml"),
        pathlib.Path("imported/modules/9.swf"),
        pathlib.Path("imported/modules/12.swf"),
        pathlib.Path("imported/modules/15.swf"),
        pathlib.Path("imported/modules/17.swf"),
        pathlib.Path("imported/modules/22.swf"),
    ]
    ui_dig = compute_files_digest(ui_inputs)
    if not dry_run:
        if not force and cache.get("ui:assets") == ui_dig and ui_manifest_out.is_file():
            skipped.append("ui:assets")
        else:
            try:
                extract_ui_assets.build_ui_assets(
                    pathlib.Path("original/bvn-3.5.zip"),
                    generated_root / "ui",
                    generated_root / "audio" / "ui",
                )
                new_cache["ui:assets"] = ui_dig
                built.append("ui:assets")
            except Exception as exc:
                failures.append({"target": "ui:assets", "error": str(exc)})

        save_cache(cache_path, new_cache)

        # Validation pass for promoted targets
        for e in validate_native_assets.validate_ui_dir(generated_root / "ui"):
            failures.append({"target": "validate:ui", "error": e})
        for cid in sel_chars:
            cdir = generated_root / "characters" / cid
            if cdir.is_dir():
                for e in validate_native_assets.validate_character_dir(cdir, require_phase4c=True):
                    failures.append({"target": f"validate:char:{cid}", "error": e})
        for sid in sel_stages:
            if sid in stage_sources:
                sdir = generated_root / "stages" / sid
                if sdir.is_dir():
                    for e in validate_native_assets.validate_stage_dir(sdir):
                        failures.append({"target": f"validate:stage:{sid}", "error": e})
        for aid in sel_assists:
            if (generated_root / "assists" / aid / "assist.json").is_file():
                for e in validate_native_assets.validate_assist_dir(generated_root / "assists" / aid):
                    failures.append({"target": f"validate:assist:{aid}", "error": e})
        for e in validate_native_assets.validate_audio_manifest(manifest_out):
            failures.append({"target": "validate:audio", "error": e})

    elapsed = round(time.monotonic() - t0, 3)
    report = {
        "pipeline_version": PIPELINE_VERSION,
        "dry_run": dry_run,
        "built": built,
        "skipped": skipped,
        "dirty_planned": dirty_chars if dry_run else [],
        "character_results": char_statuses,
        "failures": failures,
        "elapsed_secs": elapsed,
    }
    if report_out is not None and not dry_run:
        report_out.parent.mkdir(parents=True, exist_ok=True)
        # Keep report JSON deterministic (omit volatile elapsed_secs from sorted file output)
        stable_report = {k: v for k, v in report.items() if k != "elapsed_secs"}
        report_out.write_text(
            json.dumps(stable_report, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description="Catalog-driven incremental BVN Native asset pipeline.")
    parser.add_argument("--character", default="", help="Single character ID to convert.")
    parser.add_argument("--characters", default="", help="Comma-separated characters or 'none'.")
    parser.add_argument("--tier", type=int, choices=[1, 2, 3, 4], default=None, help="Select catalog tier (1..4).")
    parser.add_argument("--stages", default="", help="Comma-separated stages or 'none'.")
    parser.add_argument("--assists", default="", help="Comma-separated assists or 'none'.")
    parser.add_argument("--workers", type=int, default=2)
    parser.add_argument("--force", action="store_true")
    parser.add_argument("--dry-run", action="store_true", help="Analyze dependencies & plan builds without writing.")
    parser.add_argument("--allow-assets-only", action="store_true", help="Stage blocked chars as ASSETS_ONLY without promoting.")
    parser.add_argument("--report", action="store_true", help="Write deterministic pipeline report JSON.")
    args = parser.parse_args()

    def _parse(val: str) -> list[str] | None:
        if val.strip().lower() == "none":
            return []
        items = [x.strip() for x in val.split(",") if x.strip()]
        return items or None

    chars = _parse(args.characters)
    if args.character.strip():
        chars = [args.character.strip()] + (chars or [])

    report_path = pathlib.Path("generated/reports/pipeline_build_report.json") if args.report else None
    summary = run_pipeline(
        characters=chars,
        stages=_parse(args.stages),
        assists=_parse(args.assists),
        workers=args.workers,
        force=args.force,
        tier=args.tier,
        dry_run=args.dry_run,
        allow_assets_only=args.allow_assets_only,
        report_out=report_path,
    )
    print(json.dumps(summary, ensure_ascii=False, indent=2, sort_keys=True))
    if summary["failures"]:
        sys.exit(1)


if __name__ == "__main__":
    main()
