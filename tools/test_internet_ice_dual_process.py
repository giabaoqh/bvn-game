#!/usr/bin/env python3
"""Dual-process localhost verification for Phase 5C-2 (STUN + ICE + Noise_XX + Lobby + GGRS).

Spawns three independent OS processes per test case:
1. Local RFC 8489 STUN responder (`--stun-test-server`)
2. ICE Host (`--internet-ice-host --stun <addr>`) keeping its UDP socket and keys alive
3. ICE Guest (`--internet-ice-join --stun <addr>`) gathering, exchanging BVN5C2 descriptors,
   completing ICE connectivity checks + nomination, Noise_XX mutual authentication, Lobby,
   and 60 Hz GGRS P2PSession across:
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
PAIR_RE = re.compile(r"\[internet-ice-connected\].*path=(\S+) connect_ms=(\d+) stun_rtt_ms=(\S+)")


def parse_out(out: str) -> dict:
    h = HASH_RE.search(out)
    c = CONF_RE.search(out)
    d = DESYNC_RE.search(out)
    dp = DUP_RE.search(out)
    rb = RB_RE.search(out)
    pr = PAIR_RE.search(out)
    if not h:
        raise AssertionError(f"Missing target_hash in output:\n{out}")
    if not pr:
        raise AssertionError(f"Missing [internet-ice-connected] in output:\n{out}")
    return {
        "hash": h.group(1),
        "confirmed": int(c.group(1)) if c else -1,
        "desyncs": int(d.group(1)) if d else -1,
        "dup": dp.group(1) if dp else "unknown",
        "rollbacks": int(rb.group(1)) if rb else 0,
        "path": pr.group(1),
        "connect_ms": int(pr.group(2)),
        "stun_rtt": pr.group(3),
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


def run_ice_dual_case(name: str, frames: int, delay: int, stun_addr: str, ref_hash: str) -> dict:
    with tempfile.TemporaryDirectory() as tmpdir:
        tmp = Path(tmpdir)
        host_desc = tmp / "host_ice.json"
        guest_desc = tmp / "guest_ice.json"
        host_diag = tmp / "host_diag"
        guest_diag = tmp / "guest_diag"

        host_proc = subprocess.Popen(
            [
                str(BIN),
                "--internet-ice-host",
                "--bind",
                "127.0.0.1:0",
                "--stun",
                stun_addr,
                "--export-info",
                str(host_desc),
                "--peer-info",
                str(guest_desc),
                "--diag-out",
                str(host_diag),
                "--frames",
                str(frames),
                "--input-delay",
                str(delay),
                "--timeout-ms",
                "12000",
            ],
            cwd=str(ROOT),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        guest_proc = None
        try:
            deadline = time.time() + 10.0
            while not host_desc.is_file() or host_desc.stat().st_size == 0:
                if host_proc.poll() is not None:
                    out, err = host_proc.communicate()
                    raise AssertionError(f"{name}: Host exited early:\n{out}\n{err}")
                if time.time() > deadline:
                    raise TimeoutError(f"{name}: Timed out waiting for host_ice.json")
                time.sleep(0.02)

            guest_proc = subprocess.Popen(
                [
                    str(BIN),
                    "--internet-ice-join",
                    "--bind",
                    "127.0.0.1:0",
                    "--stun",
                    stun_addr,
                    "--peer-info",
                    str(host_desc),
                    "--export-info",
                    str(guest_desc),
                    "--diag-out",
                    str(guest_diag),
                    "--frames",
                    str(frames),
                    "--input-delay",
                    str(delay),
                    "--timeout-ms",
                    "12000",
                ],
                cwd=str(ROOT),
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )

            proc_timeout = max(40, frames // 60 + 25)
            h_out, h_err = host_proc.communicate(timeout=proc_timeout)
            g_out, g_err = guest_proc.communicate(timeout=proc_timeout)
            if host_proc.returncode != 0:
                raise AssertionError(f"{name}: Host failed:\n{h_out}\n{h_err}")
            if guest_proc.returncode != 0:
                raise AssertionError(f"{name}: Guest failed:\n{g_out}\n{g_err}")

            hm = parse_out(h_out)
            gm = parse_out(g_out)
            target_frame = frames - 1
            assert hm["hash"] == ref_hash, f"{name}: Host {hm['hash']} != ref {ref_hash}"
            assert gm["hash"] == ref_hash, f"{name}: Guest {gm['hash']} != ref {ref_hash}"
            assert hm["confirmed"] >= target_frame
            assert gm["confirmed"] >= target_frame
            assert hm["desyncs"] == 0 and gm["desyncs"] == 0
            assert hm["dup"] == "false" and gm["dup"] == "false"
            assert any(host_diag.glob("*.json")), f"{name}: missing host diagnostics JSON"
            return {"host": hm, "guest": gm, "ref": ref_hash}
        finally:
            if guest_proc is not None and guest_proc.poll() is None:
                guest_proc.kill()
                guest_proc.communicate()
            if host_proc.poll() is None:
                host_proc.kill()
                host_proc.communicate()


def main() -> int:
    parser = argparse.ArgumentParser(description="Verify Phase 5C-2 STUN+ICE+Noise+GGRS dual-process determinism")
    parser.add_argument("--quick", action="store_true", help="Skip 3600f run for quick smoke check")
    args = parser.parse_args()

    if not BIN.is_file():
        print(f"Missing binary at {BIN}. Run `cargo build --locked` first.", file=sys.stderr)
        return 1

    with tempfile.TemporaryDirectory() as stun_tmp:
        stun_addr_file = Path(stun_tmp) / "stun_addr.txt"
        stun_srv = subprocess.Popen(
            [
                str(BIN),
                "--stun-test-server",
                "--bind",
                "127.0.0.1:0",
                "--export-info",
                str(stun_addr_file),
                "--timeout-ms",
                "180000",
            ],
            cwd=str(ROOT),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            deadline = time.time() + 10.0
            while not stun_addr_file.is_file() or stun_addr_file.stat().st_size == 0:
                if stun_srv.poll() is not None:
                    out, err = stun_srv.communicate()
                    raise AssertionError(f"STUN test server exited early:\n{out}\n{err}")
                if time.time() > deadline:
                    raise TimeoutError("Timed out waiting for STUN test server address")
                time.sleep(0.02)
            stun_addr = stun_addr_file.read_text(encoding="utf-8").strip()

            cases = [
                ("ice_d0_300f", 300, 0),
                ("ice_d2_300f", 300, 2),
                ("ice_d4_300f", 300, 4),
                ("ice_d2_1800f", 1800, 2),
            ]
            if not args.quick:
                cases.append(("ice_d2_3600f", 3600, 2))

            refs = {}
            saw_any_rollback = False
            for name, frames, delay in cases:
                if (frames, delay) not in refs:
                    refs[(frames, delay)] = run_ref(frames, delay)
                res = run_ice_dual_case(name, frames, delay, stun_addr, refs[(frames, delay)])
                if res["host"]["rollbacks"] > 0 or res["guest"]["rollbacks"] > 0:
                    saw_any_rollback = True
                print(
                    f"[{name}] PASS hash={res['ref']} h_conf={res['host']['confirmed']} g_conf={res['guest']['confirmed']} "
                    f"rb=({res['host']['rollbacks']},{res['guest']['rollbacks']}) "
                    f"path={res['host']['path']} conn_ms=({res['host']['connect_ms']},{res['guest']['connect_ms']}) "
                    f"stun_rtt={res['host']['stun_rtt']}"
                )
            assert saw_any_rollback, "Expected at least one GGRS rollback across matrix (verify d0)"
            print(f"PASS: {len(cases)} dual-process STUN+ICE+Noise_XX+GGRS runs converged with 0 desyncs")
        finally:
            if stun_srv.poll() is None:
                stun_srv.kill()
                stun_srv.communicate()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
