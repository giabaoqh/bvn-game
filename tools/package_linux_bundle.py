#!/usr/bin/env python3
"""Stage a portable Linux engine, with an opt-in bundle for local asset testing."""

from __future__ import annotations

import argparse
import json
import shutil
import stat
import subprocess
from pathlib import Path

VERSION = "0.1.0-phase6b2.2b"
FIXTURE_NAME = "bvn_3600f_replay_fixture_v15.json"


def build_linux_bundle(
    root: Path,
    out_dir: Path,
    include_assets: bool = False,
    *,
    strip_symbols: bool = False,
) -> dict:
    root = root.resolve()
    # Resolve the parent only. An existing symlink at the output must be rejected.
    out_dir = out_dir.parent.resolve() / out_dir.name
    release_bin = root / "target" / "release" / "bvn-native"
    if not release_bin.is_file():
        raise FileNotFoundError(
            f"Missing release binary at {release_bin}. Run `cargo build --release --locked` first."
        )
    fixture = root / "tests" / "fixtures" / FIXTURE_NAME
    if not fixture.is_file():
        raise FileNotFoundError(f"Missing replay fixture at {fixture}")

    if any(
        out_dir.is_relative_to((root / name).resolve())
        for name in ("original", "generated", "imported", "exported")
    ):
        raise ValueError("Bundle output must be outside the workspace asset directories")
    if include_assets:
        for name in ("generated", "imported"):
            if not (root / name).is_dir():
                raise FileNotFoundError(f"Missing required asset directory: {root / name}")
    strip_tool = shutil.which("strip") if strip_symbols else None
    if strip_symbols and strip_tool is None:
        raise FileNotFoundError("The strip tool is required for --strip")

    # An existing output, including a symlink, belongs to the caller.
    out_dir.mkdir(parents=True, exist_ok=False)
    try:
        return write_linux_bundle(root, out_dir, release_bin, fixture, include_assets, strip_tool)
    except Exception:
        shutil.rmtree(out_dir)
        raise


def exported_audio_paths(node):
    if isinstance(node, dict):
        path = node.get("path")
        if isinstance(path, str) and path.startswith("exported/"):
            relative = Path(path)
            if ".." in relative.parts or relative.suffix.lower() != ".mp3":
                raise ValueError(f"Invalid exported audio path in manifest: {path}")
            yield relative
        for value in node.values():
            yield from exported_audio_paths(value)
    elif isinstance(node, list):
        for item in node:
            yield from exported_audio_paths(item)


def write_linux_bundle(
    root: Path,
    out_dir: Path,
    release_bin: Path,
    fixture: Path,
    include_assets: bool,
    strip_tool: str | None,
) -> dict:
    dst_bin = out_dir / "bvn-native"
    shutil.copy2(release_bin, dst_bin)
    if strip_tool is not None:
        subprocess.run([strip_tool, "--strip-unneeded", str(dst_bin.absolute())], check=True)
    dst_bin.chmod(dst_bin.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)

    if include_assets:
        for asset_dir_name in ("generated", "imported"):
            src = root / asset_dir_name
            shutil.copytree(src, out_dir / asset_dir_name)

        # Copy only audio files under exported/ referenced by generated/audio/manifest.json
        # (excludes decompiled AS3 scripts and raw unbundled SWF sprites).
        audio_manifest = root / "generated" / "audio" / "manifest.json"
        if audio_manifest.is_file():
            manifest_data = json.loads(audio_manifest.read_text(encoding="utf-8"))
            exported_root = root / "exported"
            for rel_path in sorted(set(exported_audio_paths(manifest_data))):
                src_file = (root / rel_path).resolve()
                if not src_file.is_relative_to(exported_root):
                    raise ValueError(f"Exported audio path leaves {exported_root}: {rel_path}")
                if src_file.is_file():
                    dst_file = out_dir / rel_path
                    dst_file.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copy2(src_file, dst_file)

    readme_txt = (
        f"BVN Native Online — Portable Linux Engine ({VERSION})\n"
        "================================================================\n\n"
        "GUI and replay checks require a prepared local asset root. When assets are stored\n"
        "separately, add --asset-root /path/to/your/workspace to the command.\n\n"
        "Launch GUI:\n"
        "  ./bvn-native\n\n"
        "Quick CLI verification:\n"
        "  ./bvn-native --synctest\n"
        "  ./bvn-native --perf-profile\n"
        f"  ./bvn-native --verify-replay-fixture {FIXTURE_NAME}\n"
        "  ./bvn-native --lan-host --gui --bind 0.0.0.0:7000\n"
        "  ./bvn-native --lan-join --gui --peer <HOST_LAN_IP>:7000\n"
        "  ./bvn-native --internet-invite-test --frames 300\n"
        "  ./bvn-native --internet-fallback-test --frames 300\n"
        "  ./bvn-native --internet-invite-host --bind 0.0.0.0:7200 --export-info invite.txt --peer-info reply.txt\n"
        "  ./bvn-native --internet-invite-join --bind 0.0.0.0:7201 --peer-info invite.txt --export-info reply.txt\n\n"
        "Internet P2P & Free Connection Fallback (0 Server Cost):\n"
        "  - Priority: Direct ICE (STUN optional with consent) -> Alternate Local Adapter -> User-Configured Virtual LAN\n"
        "  - Relay fallback: not configured (0 server cost mandate)\n"
        "  - All Internet/Virtual LAN sessions enforce Noise_XX + ChaChaPoly E2EE\n\n"
        "Architecture separation:\n"
        "  - Engine binary: ./bvn-native (open-source Rust + Bevy; no Rust/Python/FFDec required at runtime)\n"
        "  - generated/ & imported/: User-authorized local assets (never redistribute without license)\n"
        "  - Local settings & diagnostics: $XDG_CONFIG_HOME/bvn-native/ (or ~/.config/bvn-native/)\n"
    )
    (out_dir / "README.txt").write_text(readme_txt, encoding="utf-8")
    (out_dir / "VERSION").write_text(f"{VERSION}\n", encoding="utf-8")
    shutil.copy2(fixture, out_dir / FIXTURE_NAME)

    manifest = {
        "name": "bvn-native",
        "version": VERSION,
        "platform": "linux-x86_64",
        "binary": "bvn-native",
        "binary_size_bytes": dst_bin.stat().st_size,
        "stripped": strip_tool is not None,
        "includes_user_local_assets": include_assets,
        "notes": "No Rust, Python, or FFDec runtime dependencies required.",
    }
    (out_dir / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return manifest


def main() -> int:
    parser = argparse.ArgumentParser(description="Package portable Linux BVN Native Online test bundle.")
    parser.add_argument("--root", default=".", help="Workspace root directory")
    parser.add_argument("--out", default="dist/bvn-native-linux-x86_64", help="New output bundle directory")
    parser.add_argument("--strip", action="store_true", help="Strip unneeded symbols from the packaged executable")
    asset_args = parser.add_mutually_exclusive_group()
    asset_args.add_argument("--include-local-assets", action="store_true", help="Copy local assets for private testing")
    asset_args.add_argument("--no-assets", action="store_true", help="Stage the engine only (default)")
    args = parser.parse_args()

    try:
        manifest = build_linux_bundle(
            Path(args.root),
            Path(args.out),
            include_assets=args.include_local_assets,
            strip_symbols=args.strip,
        )
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Packaging failed: {error}\n")
    print(json.dumps(manifest))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
