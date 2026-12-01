#!/usr/bin/env python3
"""Dual-process localhost verification of the Phase 5C-1 Noise_XX encrypted UDP transport.

Spawns two independent OS processes (`--internet-host` and `--internet-join`) exchanging an
out-of-band peer descriptor file (no private keys), verifies Noise_XX authentication, Lobby
negotiation, GGRS synchronization, and asserts bit-exact confirmed frame hash equality across:
- 300 frames, input_delay = 0
- 300 frames, input_delay = 2
- 300 frames, input_delay = 4
- 1800 frames, input_delay = 2
- 3600 frames, input_delay = 2
against `--lan-ref`.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BIN = ROOT / "target" / "debug" / "bvn-native"

HASH_RE = re.compile(r"target_hash=(0x[0-9a-fA-F]+)")
CONF_RE = re.compile(r"confirmed=(-?\d+)")
DESYNC_RE = re.compile(r"desyncs=(\d+)")
DUP_RE = re.compile(r"dup_entities=(true|false)")
RB_RE = re.compile(r"rollbacks=(\d+)")
OVERHEAD_RE = re.compile(r"overhead_bytes=(\d+)")
CONN_MS_RE = re.compile(r"connect_ms=Some\((\d+)\)")


def parse_metrics(out: str) -> dict:
    h = HASH_RE.search(out)
    c = CONF_RE.search(out)
    d = DESYNC_RE.search(out)
    dp = DUP_RE.search(out)
    rb = RB_RE.search(out)
    ov = OVERHEAD_RE.search(out)
    cm = CONN_MS_RE.search(out)
    if not h:
        raise AssertionError(f"Missing target_hash in output:\n{out}")
    return {
        "hash": h.group(1),
        "confirmed": int(c.group(1)) if c else -1,
        "desyncs": int(d.group(1)) if d else -1,
        "dup": dp.group(1) if dp else "unknown",
        "rollbacks": int(rb.group(1)) if rb else 0,
        "overhead_bytes": int(ov.group(1)) if ov else -1,
        "connect_ms": int(cm.group(1)) if cm else -1,
    }


def run_ref(frames: int, delay: int) -> str:
    res = subprocess.run(
        [str(BIN), "--lan-ref", "--frames", str(frames), "--input-delay", str(delay)],
        cwd=str(ROOT),
        text=True,
        capture_output=True,
        timeout=60,
        check=True,
    )
    m = HASH_RE.search(res.stdout)
    if not m:
        raise AssertionError(f"Missing ref target_hash:\n{res.stdout}")
    return m.group(1)


def run_dual_internet_case(
    name: str,
    frames: int,
    delay: int,
    host_port: int,
    guest_port: int,
    ref_hash: str,
) -> dict:
    with tempfile.TemporaryDirectory() as tmpdir:
        desc_path = Path(tmpdir) / "host_descriptor.json"
        host_cmd = [
            str(BIN),
            "--internet-host",
            "--bind",
            f"127.0.0.1:{host_port}",
            "--export-info",
            str(desc_path),
            "--frames",
            str(frames),
            "--input-delay",
            str(delay),
            "--timeout-ms",
            "10000",
        ]
        host_proc = subprocess.Popen(
            host_cmd,
            cwd=str(ROOT),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            deadline = time.time() + 10.0
            while not desc_path.is_file() or desc_path.stat().st_size == 0:
                if host_proc.poll() is not None:
                    out, err = host_proc.communicate()
                    raise AssertionError(f"{name}: Host exited early:\n{out}\n{err}")
                if time.time() > deadline:
                    raise TimeoutError(f"{name}: Timed out waiting for Host descriptor file")
                time.sleep(0.02)

            guest_cmd = [
                str(BIN),
                "--internet-join",
                "--bind",
                f"127.0.0.1:{guest_port}",
                "--peer-info",
                str(desc_path),
                "--frames",
                str(frames),
                "--input-delay",
                str(delay),
                "--timeout-ms",
                "10000",
            ]
            guest_proc = subprocess.Popen(
                guest_cmd,
                cwd=str(ROOT),
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )

            proc_timeout = max(35, frames // 60 + 25)
            h_out, h_err = host_proc.communicate(timeout=proc_timeout)
            g_out, g_err = guest_proc.communicate(timeout=proc_timeout)
            if host_proc.returncode != 0:
                raise AssertionError(f"{name}: Host failed ({host_proc.returncode}):\n{h_out}\n{h_err}")
            if guest_proc.returncode != 0:
                raise AssertionError(f"{name}: Guest failed ({guest_proc.returncode}):\n{g_out}\n{g_err}")

            hm = parse_metrics(h_out)
            gm = parse_metrics(g_out)
            target_frame = frames - 1
            assert hm["hash"] == ref_hash, f"{name}: Host {hm['hash']} != ref {ref_hash}"
            assert gm["hash"] == ref_hash, f"{name}: Guest {gm['hash']} != ref {ref_hash}"
            assert hm["confirmed"] >= target_frame, f"{name}: Host confirmed {hm['confirmed']} < {target_frame}"
            assert gm["confirmed"] >= target_frame, f"{name}: Guest confirmed {gm['confirmed']} < {target_frame}"
            assert hm["desyncs"] == 0 and gm["desyncs"] == 0
            assert hm["dup"] == "false" and gm["dup"] == "false"
            return {"host": hm, "guest": gm, "ref": ref_hash}
        finally:
            if host_proc.poll() is None:
                host_proc.kill()
                host_proc.communicate()


def main() -> int:
    parser = argparse.ArgumentParser(description="Verify Phase 5C-1 Internet P2P dual-process determinism")
    parser.add_argument("--quick", action="store_true", help="Skip 3600f run for fast smoke test")
    args = parser.parse_args()

    if not BIN.is_file():
        print(f"Missing binary at {BIN}. Run `cargo build --locked` first.", file=sys.stderr)
        return 1

    cases = [
        ("internet_d0_300f", 300, 0, 7220, 7221),
        ("internet_d2_300f", 300, 2, 7222, 7223),
        ("internet_d4_300f", 300, 4, 7224, 7225),
        ("internet_d2_1800f", 1800, 2, 7226, 7227),
    ]
    if not args.quick:
        cases.append(("internet_d2_3600f", 3600, 2, 7228, 7229))

    refs = {}
    for name, frames, delay, hp, gp in cases:
        if (frames, delay) not in refs:
            refs[(frames, delay)] = run_ref(frames, delay)
        ref_hash = refs[(frames, delay)]
        res = run_dual_internet_case(name, frames, delay, hp, gp, ref_hash)
        print(
            f"[{name}] PASS hash={res['ref']} h_conf={res['host']['confirmed']} g_conf={res['guest']['confirmed']} "
            f"rb=({res['host']['rollbacks']},{res['guest']['rollbacks']}) "
            f"conn_ms=({res['host']['connect_ms']},{res['guest']['connect_ms']}) "
            f"overhead={res['host']['overhead_bytes']}B"
        )

    print(f"PASS: {len(cases)} dual-process Phase 5C-1 Noise_XX UDP runs converged with 0 desyncs")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
