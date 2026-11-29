"""Optional FFDec export; output timelines are not yet native animation clips."""

import argparse
import pathlib
import shutil
import subprocess


def build_command(
    ffdec: str,
    swf: pathlib.Path,
    out: pathlib.Path,
    export_types: str,
    select_id: str | None = None,
) -> list[str]:
    """Build the FFDec CLI command for either a .jar file or a native/AppImage binary."""
    ffdec_path = pathlib.Path(ffdec).expanduser()
    if ffdec_path.suffix.lower() == ".jar":
        if not ffdec_path.is_file():
            raise FileNotFoundError(f"FFDec jar not found: {ffdec_path}")
        runner = ["java", "-jar", str(ffdec_path)]
    elif ffdec_path.exists():
        runner = [str(ffdec_path)]
    else:
        resolved = shutil.which(ffdec)
        if resolved is None:
            raise FileNotFoundError(
                f"FFDec executable or .jar not found: {ffdec}"
            )
        runner = [resolved]

    select_args = ["-selectid", select_id] if select_id else []
    return [
        *runner,
        *select_args,
        "-export",
        export_types,
        str(out),
        str(swf),
    ]


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Export assets from a SWF file using FFDec (.jar or ffdec binary/AppImage)."
    )
    parser.add_argument(
        "ffdec",
        help="Path to ffdec.jar, ffdec AppImage/binary, or command name in PATH (e.g. ffdec).",
    )
    parser.add_argument("swf", type=pathlib.Path, help="Input SWF file path.")
    parser.add_argument("out", type=pathlib.Path, help="Output directory.")
    parser.add_argument(
        "--types",
        default="script,image,sprite,frame,sound",
        help="Comma-separated FFDec export types (default: script,image,sprite,frame,sound).",
    )
    parser.add_argument(
        "--select-id",
        default=None,
        help="Optional FFDec -selectid character/sprite ID filter.",
    )
    args = parser.parse_args()

    if not args.swf.is_file():
        raise SystemExit(f"SWF file not found: {args.swf}")

    args.out.mkdir(parents=True, exist_ok=True)
    cmd = build_command(args.ffdec, args.swf, args.out, args.types, select_id=args.select_id)
    subprocess.run(cmd, check=True)


if __name__ == "__main__":
    main()
