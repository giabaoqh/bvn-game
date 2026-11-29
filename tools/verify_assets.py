"""Automated integrity verifier for imported BVN 3.5 assets."""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import re
import sys
import xml.etree.ElementTree as ET
import zipfile


def parse_xml_lenient(path: pathlib.Path) -> tuple[ET.Element, list[str]]:
    """Parse XML while recording non-standard comment dashes (e.g. map.xml)."""
    raw = path.read_text(encoding="utf-8")
    warnings: list[str] = []
    try:
        return ET.fromstring(raw), warnings
    except ET.ParseError as exc:
        # Original BVN config/map.xml contains '----' inside an XML comment.
        fixed = re.sub(
            r"<!--(.*?)-->",
            lambda m: "<!--" + m.group(1).replace("--", "==") + "-->",
            raw,
            flags=re.DOTALL,
        )
        root = ET.fromstring(fixed)
        warnings.append(f"{path.name}: {exc} (parsed after comment sanitization)")
        return root, warnings


def verify_imported(
    imported_dir: pathlib.Path,
    original_zip: pathlib.Path | None = None,
) -> dict:
    """Verify imported manifest, SWF modules, fighters, assists, and maps."""
    errors: list[str] = []
    warnings: list[str] = []

    manifest_path = imported_dir / "manifest.json"
    if not manifest_path.is_file():
        raise FileNotFoundError(f"Missing manifest: {manifest_path}")

    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    assets_dir = imported_dir / "assets"

    if original_zip is not None and original_zip.is_file():
        with zipfile.ZipFile(original_zip) as zf:
            sha = hashlib.sha256(zf.read("main.swf")).hexdigest()
        if sha != manifest.get("source_sha256"):
            errors.append(
                f"source_sha256 mismatch: manifest={manifest.get('source_sha256')} zip={sha}"
            )

    modules = manifest.get("modules", [])
    for mod in modules:
        mod_path = imported_dir / mod
        if not mod_path.is_file():
            errors.append(f"Missing module SWF: {mod}")
            continue
        sig = mod_path.read_bytes()[:3]
        if sig not in (b"FWS", b"CWS", b"ZWS"):
            errors.append(f"Invalid SWF header in {mod}: {sig!r}")

    fighters = manifest.get("fighters", [])
    for entry in fighters:
        fid = entry.get("id", "<unknown>")
        mod = entry.get("module", "")
        if not mod or not (assets_dir / mod).is_file():
            errors.append(f"Fighter {fid}: missing module {mod}")
        for key, val in entry.get("face", {}).items():
            if val and not (assets_dir / val).is_file():
                errors.append(f"Fighter {fid}: missing face.{key} -> {val}")

    # Verify fighter.xml, assist.xml, map.xml references
    config_dir = assets_dir / "config"
    xml_checks = [
        ("fighter.xml", "fighter", ["file", "bgm"]),
        ("assist.xml", "fighter", ["file"]),
        ("map.xml", "map", ["file", "img", "bgm"]),
    ]
    xml_counts: dict[str, int] = {}
    for filename, tag, subtags in xml_checks:
        xml_path = config_dir / filename
        if not xml_path.is_file():
            errors.append(f"Missing config XML: {xml_path}")
            continue
        root, w = parse_xml_lenient(xml_path)
        warnings.extend(w)
        nodes = root.findall(tag)
        xml_counts[filename] = len(nodes)
        for node in nodes:
            nid = node.get("id", "<unknown>")
            for sub in subtags:
                el = node.find(sub)
                if el is None:
                    continue
                url = el.get("url", "").strip()
                if url and not (assets_dir / url).is_file():
                    msg = f"{filename} [{nid}] missing {sub}: {url}"
                    if sub == "bgm":
                        warnings.append(msg)
                    else:
                        errors.append(msg)

    return {
        "modules_count": len(modules),
        "manifest_fighters_count": len(fighters),
        "xml_counts": xml_counts,
        "warnings": warnings,
        "errors": errors,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Verify imported BVN 3.5 assets.")
    parser.add_argument(
        "--imported",
        type=pathlib.Path,
        default=pathlib.Path("imported"),
        help="Path to imported directory (default: imported).",
    )
    parser.add_argument(
        "--zip",
        type=pathlib.Path,
        default=pathlib.Path("original/bvn-3.5.zip"),
        help="Optional path to original bvn-3.5.zip for SHA-256 verification.",
    )
    args = parser.parse_args()

    report = verify_imported(args.imported, args.zip)
    print(json.dumps(report, ensure_ascii=False, indent=2))
    if report["errors"]:
        sys.exit(1)


if __name__ == "__main__":
    main()
