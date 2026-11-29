"""Extract authentic BVN 3.5 UI textures, bitmap font metrics, and UI/announcer MP3s."""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import shutil
import struct
import subprocess
import tempfile
import xml.etree.ElementTree as ET
import zipfile
import zlib
from PIL import Image

MAIN_SWF_SOUND_MAP: dict[str, tuple[int, str]] = {
    "snd_menu1": (4, "menu_select.mp3"),
    "snd_menu2": (5, "menu_confirm.mp3"),
    "snd_gameover": (19, "gameover.mp3"),
    "snd_ghost_jump": (20, "ghost_jump.mp3"),
    "snd_menu5": (21, "menu_enter.mp3"),
    "snd_ko": (23, "ko.mp3"),
    "snd_ko_bs": (24, "ko_bisha.mp3"),
    "snd_over_hit": (25, "over_hit.mp3"),
}

# Exact module image IDs verified via JPEXS FFDec export against ResUtils SWFs
UI_IMAGE_EXPORTS: dict[str, tuple[str, str]] = {
    "title_bg": ("imported/modules/22.swf", "19.jpg"),
    "title_overlay": ("imported/modules/22.swf", "60.png"),
    "title_art_bleach": ("imported/modules/22.swf", "2.png"),
    "title_art_naruto": ("imported/modules/22.swf", "4.png"),
    "title_logo_purple": ("imported/modules/22.swf", "21.png"),
    "title_logo_gold": ("imported/modules/22.swf", "23.png"),
    "menu_btn_normal": ("imported/modules/9.swf", "11.png"),
    "menu_btn_hover": ("imported/modules/9.swf", "9.png"),
    "menu_arrow": ("imported/modules/9.swf", "6.png"),
    "select_bg": ("imported/modules/17.swf", "1.jpg"),
    "select_map_box": ("imported/modules/17.swf", "100.png"),
    "select_cursor_p1": ("imported/modules/17.swf", "104.png"),
    "select_cursor_p2": ("imported/modules/17.swf", "106.png"),
    "loading_bg": ("imported/modules/15.swf", "1.jpg"),
    "loading_cover": ("imported/modules/15.swf", "105_cover_bgimg.png"),
    "loading_bar": ("imported/modules/15.swf", "101.png"),
    "hud_hp_frame": ("imported/modules/12.swf", "110.png"),
    "hud_hp_fill_green": ("imported/modules/12.swf", "107.png"),
    "hud_hp_fill_red": ("imported/modules/12.swf", "104.png"),
    "hud_energy_frame": ("imported/modules/12.swf", "102.png"),
    "hud_face_frame": ("imported/modules/12.swf", "115.png"),
}


def find_ffdec() -> str:
    found = shutil.which("ffdec")
    if found:
        return found
    jar = pathlib.Path.home() / "Apps" / "ffdec" / "ffdec.jar"
    if jar.is_file():
        return str(jar)
    raise FileNotFoundError("FFDec executable or ~/Apps/ffdec/ffdec.jar not found")


def extract_main_swf_ui_sounds(
    zip_path: pathlib.Path, out_audio_dir: pathlib.Path
) -> dict[str, str]:
    """Read `main.swf` read-only from `original/bvn-3.5.zip` and extract DefineSound MP3s."""
    out_audio_dir.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(zip_path, "r") as zf:
        data = zf.read("main.swf")

    hdr = data[:3]
    if hdr == b"FWS":
        raw = data
    elif hdr == b"CWS":
        raw = data[:8] + zlib.decompress(data[8:])
    else:
        raise ValueError(f"Unsupported SWF header in main.swf: {hdr!r}")

    nbits = raw[8] >> 3
    pos = 8 + (((5 + nbits * 4) + 7) // 8) + 4
    sound_tags: dict[int, bytes] = {}

    while pos + 2 <= len(raw):
        th = struct.unpack_from("<H", raw, pos)[0]
        tid = th >> 6
        tlen = th & 0x3F
        pos += 2
        if tlen == 0x3F:
            tlen = struct.unpack_from("<I", raw, pos)[0]
            pos += 4
        body = raw[pos : pos + tlen]
        pos += tlen
        if tid == 14 and len(body) > 9:
            sid = struct.unpack_from("<H", body, 0)[0]
            # Format 2 = MP3; SWF DefineSound header is 7 bytes + 2-byte SeekSamples
            sound_tags[sid] = body[9:]
        if tid == 0:
            break

    result: dict[str, str] = {}
    for sym, (sid, out_name) in MAIN_SWF_SOUND_MAP.items():
        payload = sound_tags.get(sid)
        if not payload:
            raise KeyError(f"Missing DefineSound id={sid} ({sym}) in main.swf")
        dst = out_audio_dir / out_name
        dst.write_bytes(payload)
        result[sym] = dst.as_posix()
    return result


def parse_font1_xml(xml_path: pathlib.Path) -> dict:
    tree = ET.parse(xml_path)
    root = tree.getroot()
    info = root.find("info")
    common = root.find("common")
    glyphs: dict[str, dict] = {}
    for ch in root.findall("./chars/char"):
        cid = int(ch.attrib["id"])
        glyphs[str(cid)] = {
            "char": chr(cid),
            "x": int(ch.attrib["x"]),
            "y": int(ch.attrib["y"]),
            "w": int(ch.attrib["width"]),
            "h": int(ch.attrib["height"]),
            "xoffset": int(ch.attrib["xoffset"]),
            "yoffset": int(ch.attrib["yoffset"]),
            "xadvance": int(ch.attrib["xadvance"]),
        }
    return {
        "face": info.attrib.get("face", "font1") if info is not None else "font1",
        "size": int(info.attrib.get("size", "35")) if info is not None else 35,
        "line_height": int(common.attrib.get("lineHeight", "35")) if common is not None else 35,
        "scale_w": int(common.attrib.get("scaleW", "316")) if common is not None else 316,
        "scale_h": int(common.attrib.get("scaleH", "316")) if common is not None else 316,
        "glyph_count": len(glyphs),
        "glyphs": glyphs,
    }


def extract_ui_module_textures(out_ui_dir: pathlib.Path) -> dict[str, dict]:
    out_ui_dir.mkdir(parents=True, exist_ok=True)
    ffdec = find_ffdec()
    by_swf: dict[str, list[tuple[str, str]]] = {}
    for key, (swf_rel, fname) in UI_IMAGE_EXPORTS.items():
        by_swf.setdefault(swf_rel, []).append((key, fname))

    extracted: dict[str, dict] = {}
    with tempfile.TemporaryDirectory(prefix="bvn_ui_") as tmp:
        tmp_root = pathlib.Path(tmp)
        for swf_rel, items in by_swf.items():
            swf_path = pathlib.Path(swf_rel)
            if not swf_path.is_file():
                raise FileNotFoundError(f"Missing UI SWF module: {swf_path}")
            mod_out = tmp_root / swf_path.stem
            mod_out.mkdir(parents=True, exist_ok=True)
            cmd = (
                ["java", "-jar", ffdec]
                if ffdec.endswith(".jar")
                else [ffdec]
            ) + ["-export", "image", str(mod_out), str(swf_path)]
            subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            for key, fname in items:
                src = mod_out / fname
                if not src.is_file():
                    raise FileNotFoundError(f"Expected {src} from {swf_path}")
                dst = out_ui_dir / f"{key}.png"
                with Image.open(src) as im:
                    rgba = im.convert("RGBA")
                    rgba.save(dst)
                    extracted[key] = {
                        "path": dst.as_posix(),
                        "width": rgba.width,
                        "height": rgba.height,
                        "source_swf": swf_rel,
                    }
    return extracted


def build_ui_assets(
    zip_path: pathlib.Path = pathlib.Path("original/bvn-3.5.zip"),
    out_ui_dir: pathlib.Path = pathlib.Path("generated/ui"),
    out_audio_dir: pathlib.Path = pathlib.Path("generated/audio/ui"),
) -> dict:
    textures = extract_ui_module_textures(out_ui_dir)
    sounds = extract_main_swf_ui_sounds(zip_path, out_audio_dir)

    font_png_src = pathlib.Path("imported/assets/font/font1.png")
    font_xml_src = pathlib.Path("imported/assets/font/font1.xml")
    if font_png_src.is_file() and font_xml_src.is_file():
        font_png_dst = out_ui_dir / "font1.png"
        shutil.copy2(font_png_src, font_png_dst)
        font_meta = parse_font1_xml(font_xml_src)
        font_meta["image"] = font_png_dst.as_posix()
        (out_ui_dir / "font1.json").write_text(
            json.dumps(font_meta, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
        )
    else:
        raise FileNotFoundError("Missing imported/assets/font/font1.png or font1.xml")

    select_xml = pathlib.Path("imported/assets/config/select.xml")
    sha = hashlib.sha256(select_xml.read_bytes()).hexdigest() if select_xml.is_file() else ""

    manifest = {
        "version": 1,
        "textures": textures,
        "sounds": sounds,
        "bgm": {
            "menu": "imported/assets/bgm/op.mp3",
            "select": "imported/assets/bgm/select.mp3",
            "loading": "imported/assets/bgm/loading.mp3",
            "settings": "imported/assets/bgm/back.mp3",
            "winner": "imported/assets/bgm/win.mp3",
        },
        "font_json": (out_ui_dir / "font1.json").as_posix(),
        "select_xml_sha256": sha,
    }
    (out_ui_dir / "manifest.json").write_text(
        json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    return manifest


def main() -> None:
    parser = argparse.ArgumentParser(description="Extract native BVN 3.5 UI assets & SFX.")
    parser.add_argument("--zip", type=pathlib.Path, default=pathlib.Path("original/bvn-3.5.zip"))
    parser.add_argument("--out-ui", type=pathlib.Path, default=pathlib.Path("generated/ui"))
    parser.add_argument(
        "--out-audio", type=pathlib.Path, default=pathlib.Path("generated/audio/ui")
    )
    args = parser.parse_args()
    manifest = build_ui_assets(args.zip, args.out_ui, args.out_audio)
    print(
        json.dumps(
            {
                "textures": len(manifest["textures"]),
                "sounds": len(manifest["sounds"]),
                "font_json": manifest["font_json"],
            }
        )
    )


if __name__ == "__main__":
    main()
