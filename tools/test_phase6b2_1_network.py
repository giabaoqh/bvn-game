#!/usr/bin/env python3
"""Phase 6B-2.1 dual-process network checks with batch-1 assists.

Reuses the LAN and Manual-Signaling (Invite/Reply/ICE/Noise) harnesses unchanged and only
appends `--p1/--p2/--stage/--p1-assist/--p2-assist` to every engine invocation (reference,
host and guest), so each scenario is checked host == guest == offline reference at 3600f.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_internet_invite_dual_process as invite  # noqa: E402
import test_lan_dual_process as lan  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent

LAN_CASES = [
    ("starrk", "suigetsu", "ichigo", "naruto", "xianshi"),
    ("grimmjow", "jiraiya", "kenpachi", "sasuke", "woods"),
    ("ino", "obito_trueColors", "gin", "byakuya", "louding"),
]
INVITE_CASES = [
    ("gin", "halibel", "ichigo", "naruto", "senlin"),
    ("hiruko", "ichigo_padipata", "naruto", "ichigo", "jianchang"),
    ("kenpachi", "hinata", "sasuke", "kenpachi", "wenquan"),
]

_real_popen = subprocess.Popen
_real_run = subprocess.run
_extra: list[str] = []
_bin = ""


def _patch(cmd):
    if isinstance(cmd, list) and cmd and str(cmd[0]) == _bin and "--stun-test-server" not in cmd:
        return [*cmd, *_extra]
    return cmd


def _popen(cmd, *a, **kw):
    return _real_popen(_patch(cmd), *a, **kw)


def _run(cmd, *a, **kw):
    return _real_run(_patch(cmd), *a, **kw)


def _args(a1: str, a2: str, p1: str, p2: str, st: str) -> list[str]:
    return ["--p1", p1, "--p2", p2, "--stage", st, "--p1-assist", a1, "--p2-assist", a2]


def main() -> int:
    global _extra, _bin
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", type=Path, default=ROOT / "target" / "release" / "bvn-native")
    ap.add_argument("--frames", type=int, default=3600)
    args = ap.parse_args()
    _bin = str(args.bin)
    invite.BIN = args.bin
    subprocess.Popen = _popen  # type: ignore[misc]
    subprocess.run = _run  # type: ignore[assignment]

    for case in LAN_CASES:
        _extra = _args(*case)
        r = lan.run_case(args.bin, args.frames, 2, 0.0, 0.20)
        print(f"[lan {'/'.join(case)}] PASS hash={r['host_hash']} rb=({r['host_rollbacks']},{r['guest_rollbacks']}) desyncs={r['desyncs']}")

    with tempfile.TemporaryDirectory() as tmp:
        addr_file = Path(tmp) / "stun.txt"
        _extra = []
        stun = subprocess.Popen(
            [_bin, "--stun-test-server", "--bind", "127.0.0.1:0", "--export-info", str(addr_file), "--timeout-ms", "600000"],
            cwd=str(ROOT), stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
        )
        try:
            deadline = time.time() + 10
            while not addr_file.is_file() or addr_file.stat().st_size == 0:
                if time.time() > deadline or stun.poll() is not None:
                    raise RuntimeError("STUN test server did not start")
                time.sleep(0.02)
            stun_addr = addr_file.read_text(encoding="utf-8").strip()
            for case in INVITE_CASES:
                _extra = _args(*case)
                ref = invite.run_ref(args.frames, 2)
                res = invite.run_invite_dual_case("/".join(case), args.frames, 2, stun_addr, ref)
                print(f"[invite {'/'.join(case)}] PASS hash={res['ref']} rb=({res['host']['rollbacks']},{res['guest']['rollbacks']}) path={res['host']['path']}")
        finally:
            stun.kill()
            stun.wait()
    print(f"PASS: {len(LAN_CASES)} LAN + {len(INVITE_CASES)} Noise invite runs with batch-1 assists, 0 desyncs")
    return 0


if __name__ == "__main__":
    sys.exit(main())
