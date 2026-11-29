"""Generate native audio manifest from imported XML/MP3 assets and exported SWF cues."""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import xml.etree.ElementTree as ET


def _index_exported_sounds(sounds_dir: pathlib.Path) -> dict[int, pathlib.Path]:
    """Map numeric SWF sound ID -> exported MP3 file under exported/ichigo/sounds/."""
    by_id: dict[int, pathlib.Path] = {}
    if not sounds_dir.is_dir():
        return by_id
    for p in sorted(sounds_dir.glob("*.mp3")):
        m = re.match(r"^(\d+)", p.stem)
        if m:
            by_id[int(m.group(1))] = p
    return by_id


def build_audio_manifest(
    imported_assets_dir: pathlib.Path,
    generated_chars_dir: pathlib.Path,
    exported_sounds_dir: pathlib.Path,
) -> dict:
    """Assemble deterministic BGM, global SFX, and character voice/SFX manifest."""
    bgm_entries: list[dict] = []
    seen_bgm_urls: set[str] = set()

    # Collect BGM entries referenced in fighter.xml and map.xml (preserving missing URLs!)
    for xml_name, tag_name in (("fighter.xml", "fighter"), ("map.xml", "map")):
        xml_path = imported_assets_dir / "config" / xml_name
        if not xml_path.is_file():
            continue
        text = xml_path.read_text(encoding="utf-8", errors="replace")
        # Strip XML comments so `--` sequences inside imported game comments don't fail strict ET parsing
        cleaned = re.sub(r"<!--.*?-->", "", text, flags=re.DOTALL)
        root = ET.fromstring(cleaned)
        for node in root.findall(tag_name):
            bgm_el = node.find("bgm")
            if bgm_el is None:
                continue
            url = bgm_el.get("url", "").strip()
            if not url or url in seen_bgm_urls:
                continue
            seen_bgm_urls.add(url)
            resolved = imported_assets_dir / url
            bgm_entries.append(
                {
                    "id": pathlib.Path(url).stem,
                    "url": url,
                    "source": xml_name,
                    "path": resolved.as_posix(),
                    "exists": resolved.is_file(),
                }
            )

    # Also add standalone BGMs present in imported/assets/bgm/ (menu/op/select/win/etc.)
    bgm_dir = imported_assets_dir / "bgm"
    if bgm_dir.is_dir():
        for mp3 in sorted(bgm_dir.rglob("*.mp3")):
            rel = mp3.relative_to(imported_assets_dir).as_posix()
            if rel in seen_bgm_urls:
                continue
            seen_bgm_urls.add(rel)
            bgm_entries.append(
                {
                    "id": mp3.stem,
                    "url": rel,
                    "source": "bgm_scan",
                    "path": mp3.as_posix(),
                    "exists": True,
                }
            )

    bgm_entries.sort(key=lambda x: x["url"])

    # Global SFX from sound.xml (step1..3)
    sfx_entries: list[dict] = []
    sound_xml = imported_assets_dir / "sounds" / "sound.xml"
    if sound_xml.is_file():
        sroot = ET.parse(sound_xml).getroot()
        for el in sroot.findall("sound"):
            fname = (el.text or "").strip()
            if not fname:
                continue
            resolved = imported_assets_dir / "sounds" / fname
            sfx_entries.append(
                {
                    "id": pathlib.Path(fname).stem,
                    "url": f"sounds/{fname}",
                    "path": resolved.as_posix(),
                    "exists": resolved.is_file(),
                }
            )

    # Map character SWF sound cues + voices (hurt, hurt_fly, die) across all generated characters
    sound_index_cache: dict[pathlib.Path, tuple[dict[int, pathlib.Path], dict[str, tuple[int, pathlib.Path]]]] = {}

    def _get_sound_tables(sdir: pathlib.Path) -> tuple[dict[int, pathlib.Path], dict[str, tuple[int, pathlib.Path]]]:
        if sdir not in sound_index_cache:
            by_id = _index_exported_sounds(sdir)
            by_sym: dict[str, tuple[int, pathlib.Path]] = {}
            for sid, path in by_id.items():
                if "_" in path.stem:
                    sym = path.stem.split("_", 1)[1]
                    by_sym[sym] = (sid, path)
            sound_index_cache[sdir] = (by_id, by_sym)
        return sound_index_cache[sdir]

    characters: dict[str, dict] = {}
    char_dirs = sorted(d for d in generated_chars_dir.iterdir() if d.is_dir()) if generated_chars_dir.is_dir() else []
    for char_dir in char_dirs:
        variant_id = char_dir.name
        cues_path = char_dir / "sound_cues.json"
        if not cues_path.is_file():
            continue
        cues_doc = json.loads(cues_path.read_text(encoding="utf-8"))
        cues_sdir = pathlib.Path(cues_doc.get("exported_sounds_dir") or exported_sounds_dir)
        sound_by_swf_id, sound_by_symbol = _get_sound_tables(cues_sdir)

        referenced_ids: set[int] = set()
        resolved_cues: list[dict] = []
        for cue in cues_doc.get("timeline_cues", []):
            sid = int(cue["swf_sound_id"])
            referenced_ids.add(sid)
            p = sound_by_swf_id.get(sid)
            resolved_cues.append(
                {
                    "frame": cue["frame"],
                    "swf_sound_id": sid,
                    "stop": bool(cue.get("stop", False)),
                    "path": p.as_posix() if p else None,
                    "exists": bool(p and p.is_file()),
                }
            )

        voices_out: dict[str, list[dict]] = {}
        for vkind, syms in cues_doc.get("voices", {}).items():
            items: list[dict] = []
            for sym in syms:
                hit = sound_by_symbol.get(sym)
                if hit:
                    sid, p = hit
                    referenced_ids.add(sid)
                    items.append(
                        {
                            "symbol": sym,
                            "swf_sound_id": sid,
                            "path": p.as_posix(),
                            "exists": p.is_file(),
                        }
                    )
                else:
                    items.append(
                        {
                            "symbol": sym,
                            "swf_sound_id": None,
                            "path": None,
                            "exists": False,
                        }
                    )
            voices_out[vkind] = items

        sounds_list = []
        for sid in sorted(referenced_ids):
            p = sound_by_swf_id.get(sid)
            sounds_list.append(
                {
                    "swf_sound_id": sid,
                    "path": p.as_posix() if p else None,
                    "exists": bool(p and p.is_file()),
                }
            )

        characters[variant_id] = {
            "sprite_id": cues_doc["sprite_id"],
            "timeline_cues": resolved_cues,
            "voices": voices_out,
            "sounds": sounds_list,
        }

    missing_bgm = [b["url"] for b in bgm_entries if not b["exists"]]
    missing_sfx = [s["url"] for s in sfx_entries if not s["exists"]]

    # Also index assist sound cues under generated/assists/*/assist.json
    assists: dict[str, dict] = {}
    assists_dir = generated_chars_dir.parent / "assists"
    if assists_dir.is_dir():
        for adir in sorted(d for d in assists_dir.iterdir() if d.is_dir()):
            aj = adir / "assist.json"
            if not aj.is_file():
                continue
            adoc = json.loads(aj.read_text(encoding="utf-8"))
            asdir = pathlib.Path(adoc.get("exported_sounds_dir") or "")
            by_id, _ = _get_sound_tables(asdir)
            ref_ids: set[int] = set()
            resolved_acues: list[dict] = []
            for cue in adoc.get("sound_cues", []):
                sid = int(cue["swf_sound_id"])
                ref_ids.add(sid)
                p = by_id.get(sid)
                resolved_acues.append(
                    {
                        "frame": cue["frame"],
                        "swf_sound_id": sid,
                        "stop": bool(cue.get("stop", False)),
                        "path": p.as_posix() if p else None,
                        "exists": bool(p and p.is_file()),
                    }
                )
            asounds = [
                {
                    "swf_sound_id": sid,
                    "path": by_id[sid].as_posix() if sid in by_id else None,
                    "exists": bool(sid in by_id and by_id[sid].is_file()),
                }
                for sid in sorted(ref_ids)
            ]
            assists[adoc["id"]] = {
                "sprite_id": adoc["sprite_id"],
                "timeline_cues": resolved_acues,
                "sounds": asounds,
            }

    return {
        "version": 2,
        "bgm": bgm_entries,
        "sfx": sfx_entries,
        "characters": characters,
        "assists": assists,
        "missing_assets": {
            "bgm": missing_bgm,
            "sfx": missing_sfx,
        },
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Build generated/audio/manifest.json.")
    parser.add_argument(
        "--imported",
        type=pathlib.Path,
        default=pathlib.Path("imported/assets"),
    )
    parser.add_argument(
        "--generated",
        type=pathlib.Path,
        default=pathlib.Path("generated"),
    )
    parser.add_argument(
        "--exported-sounds",
        type=pathlib.Path,
        default=pathlib.Path("exported/ichigo/sounds"),
    )
    args = parser.parse_args()

    manifest = build_audio_manifest(
        args.imported,
        args.generated / "characters",
        args.exported_sounds,
    )
    out_path = args.generated / "audio" / "manifest.json"
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2), encoding="utf-8")
    print(
        f"[audio] bgm={len(manifest['bgm'])} (missing={len(manifest['missing_assets']['bgm'])}), "
        f"sfx={len(manifest['sfx'])}, chars={list(manifest['characters'].keys())}"
    )


if __name__ == "__main__":
    main()
