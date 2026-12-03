#!/usr/bin/env python3
"""Dual-process verification for Phase 5C-4 (Direct Failure -> Confirmed Virtual LAN / Local Fallback -> Noise_XX -> Lobby -> GGRS).

Spawns independent OS processes:
1. Direct Failure check: verifies `--simulate-direct-failure` WITHOUT `--fallback-confirm` fails cleanly with
   `"Direct P2P connection unavailable."` & `"Relay fallback: not configured"` and exits non-zero.
2. Confirmed Fallback dual-process matrix:
   - Host (`--internet-fallback-host --simulate-direct-failure --fallback-confirm virtual_lan`)
   - Guest (`--internet-fallback-join --simulate-direct-failure --fallback-confirm virtual_lan`)
   Exchanges Invite/Reply codes manually, completes Noise_XX mutual authentication, Lobby negotiation,
   and deterministic GGRS gameplay across:
   - 300 frames, delay 0 (verifies rollbacks > 0 across processes)
   - 300 frames, delay 2
   - 300 frames, delay 4
   - 1800 frames, delay 2
   - 3600 frames, delay 2
   Matches Host, Guest, and deterministic `--lan-ref` hashes at confirmed frames.
3. Also verifies `--internet-fallback-test --frames 300` self-test.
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
MAX_DIST_RE = re.compile(r"max_dist=(\d+)")
OVERHEAD_RE = re.compile(r"overhead_bytes=(\d+)")
FB_RE = re.compile(r"\[internet-fallback-(?:host|join)\]\s+path=(.+?)\s+(?:gen=\d+\s+)?(?:invite|reply)_len=(\d+)\s+direct_failed=(true|false)")


def parse_match(out: str) -> dict:
    h = HASH_RE.search(out)
    c = CONF_RE.search(out)
    d = DESYNC_RE.search(out)
    dp = DUP_RE.search(out)
    rb = RB_RE.search(out)
    md = MAX_DIST_RE.search(out)
    ov = OVERHEAD_RE.search(out)
    fb = FB_RE.search(out)
    if not h:
        raise AssertionError(f"Missing target_hash in output:\n{out}")
    if not fb:
        raise AssertionError(f"Missing [internet-fallback-*] banner in output:\n{out}")
    return {
        "hash": h.group(1),
        "confirmed": int(c.group(1)) if c else -1,
        "desyncs": int(d.group(1)) if d else -1,
        "dup": dp.group(1) if dp else "unknown",
        "rollbacks": int(rb.group(1)) if rb else 0,
        "max_dist": int(md.group(1)) if md else 0,
        "overhead": int(ov.group(1)) if ov else 0,
        "path": fb.group(1),
        "code_len": int(fb.group(2)),
        "direct_failed": fb.group(3) == "true",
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


def verify_unconfirmed_fallback_blocked():
    res = subprocess.run(
        [
            str(BIN),
            "--internet-fallback-host",
            "--bind",
            "127.0.0.1:0",
            "--simulate-direct-failure",
        ],
        cwd=str(ROOT),
        text=True,
        capture_output=True,
        timeout=15,
    )
    assert res.returncode != 0, "Direct failure without fallback confirmation must exit non-zero"
    assert "Direct P2P connection unavailable." in res.stderr, res.stderr
    assert "Relay fallback: not configured" in res.stderr, res.stderr


def run_fallback_dual_case(
    name: str,
    frames: int,
    delay: int,
    mode: str,
    ref_hash: str,
) -> dict:
    with tempfile.TemporaryDirectory() as tmpdir:
        tmp = Path(tmpdir)
        invite_file = tmp / "fb_invite.txt"
        reply_file = tmp / "fb_reply.txt"

        t0 = time.monotonic()
        host_proc = subprocess.Popen(
            [
                str(BIN),
                "--internet-fallback-host",
                "--bind",
                "127.0.0.1:0",
                "--simulate-direct-failure",
                "--fallback-confirm",
                mode,
                "--export-info",
                str(invite_file),
                "--peer-info",
                str(reply_file),
                "--frames",
                str(frames),
                "--input-delay",
                str(delay),
                "--timeout-ms",
                "15000",
            ],
            cwd=str(ROOT),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        guest_proc = None
        try:
            deadline = time.time() + 12.0
            while not invite_file.is_file() or invite_file.stat().st_size == 0:
                if host_proc.poll() is not None:
                    ho, he = host_proc.communicate()
                    raise AssertionError(f"{name}: Host exited early:\n{ho}\n{he}")
                if time.time() > deadline:
                    raise TimeoutError(f"{name}: Timed out waiting for Invite file")
                time.sleep(0.02)
            invite_text = invite_file.read_text(encoding="utf-8").strip()
            assert invite_text.startswith("BVN-INVITE1:"), invite_text[:40]

            guest_proc = subprocess.Popen(
                [
                    str(BIN),
                    "--internet-fallback-join",
                    "--bind",
                    "127.0.0.1:0",
                    "--simulate-direct-failure",
                    "--fallback-confirm",
                    mode,
                    "--peer-info",
                    str(invite_file),
                    "--export-info",
                    str(reply_file),
                    "--frames",
                    str(frames),
                    "--input-delay",
                    str(delay),
                    "--timeout-ms",
                    "15000",
                ],
                cwd=str(ROOT),
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )

            deadline_r = time.time() + 12.0
            while not reply_file.is_file() or reply_file.stat().st_size == 0:
                if guest_proc.poll() is not None:
                    go, ge = guest_proc.communicate()
                    raise AssertionError(f"{name}: Guest exited early:\n{go}\n{ge}")
                if time.time() > deadline_r:
                    raise TimeoutError(f"{name}: Timed out waiting for Reply file")
                time.sleep(0.02)
            reply_text = reply_file.read_text(encoding="utf-8").strip()
            assert reply_text.startswith("BVN-REPLY1:"), reply_text[:40]

            match_timeout = max(45, frames // 15 + 25)
            h_out, h_err = host_proc.communicate(timeout=match_timeout)
            g_out, g_err = guest_proc.communicate(timeout=match_timeout)
            elapsed_ms = int((time.monotonic() - t0) * 1000)

            if host_proc.returncode != 0:
                raise AssertionError(f"{name}: Host failed:\n{h_out}\n{h_err}")
            if guest_proc.returncode != 0:
                raise AssertionError(f"{name}: Guest failed:\n{g_out}\n{g_err}")

            assert invite_text not in h_out, f"{name}: leaked Invite code in Host stdout!"
            assert reply_text not in g_out, f"{name}: leaked Reply code in Guest stdout!"

            hm = parse_match(h_out)
            gm = parse_match(g_out)
            assert hm["hash"] == ref_hash, f"{name}: Host {hm['hash']} != ref {ref_hash}"
            assert gm["hash"] == ref_hash, f"{name}: Guest {gm['hash']} != ref {ref_hash}"
            assert hm["confirmed"] >= frames - 1
            assert gm["confirmed"] >= frames - 1
            assert hm["desyncs"] == 0 and gm["desyncs"] == 0
            assert hm["dup"] == "false" and gm["dup"] == "false"
            assert hm["overhead"] == 46 and gm["overhead"] == 46
            assert hm["direct_failed"] and gm["direct_failed"]
            return {"host": hm, "guest": gm, "wall_ms": elapsed_ms}
        finally:
            for p in (host_proc, guest_proc):
                if p is not None and p.poll() is None:
                    p.kill()
                    p.wait()


def main() -> int:
    global BIN
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", type=Path, default=BIN)
    args = parser.parse_args()
    BIN = args.bin

    if not BIN.is_file():
        print(f"ERROR: missing binary {BIN}", file=sys.stderr)
        return 1

    verify_unconfirmed_fallback_blocked()
    print("[fallback-unconfirmed] PASS (direct failure blocks without user consent; Relay not configured)")

    self_res = subprocess.run(
        [str(BIN), "--internet-fallback-test", "--frames", "300"],
        cwd=str(ROOT),
        text=True,
        capture_output=True,
        timeout=60,
        check=True,
    )
    assert "[internet-fallback-test] PASS" in self_res.stdout, self_res.stdout
    print(f"{self_res.stdout.strip()}")

    cases = [
        ("fb_d0_300f", 300, 0, "virtual_lan"),
        ("fb_d2_300f", 300, 2, "virtual_lan"),
        ("fb_d4_300f", 300, 4, "local_interface"),
        ("fb_d2_1800f", 1800, 2, "virtual_lan"),
        ("fb_d2_3600f", 3600, 2, "virtual_lan"),
    ]
    total_rollbacks = 0
    for name, frames, delay, mode in cases:
        ref_hash = run_ref(frames, delay)
        rep = run_fallback_dual_case(name, frames, delay, mode, ref_hash)
        h = rep["host"]
        g = rep["guest"]
        total_rollbacks += h["rollbacks"] + g["rollbacks"]
        print(
            f"[{name}] PASS path={h['path']} hash={h['hash']} conf=({h['confirmed']},{g['confirmed']}) "
            f"rb=({h['rollbacks']},{g['rollbacks']}) max_d=({h['max_dist']},{g['max_dist']}) "
            f"overhead={h['overhead']}B wall_ms={rep['wall_ms']}"
        )

    assert total_rollbacks > 0, "expected >= 1 rollback across delay=0/high-frame matrix"
    print(
        f"PASS: 5 dual-process Phase 5C-4 fallback runs (Noise_XX + Lobby + GGRS) converged with 0 desyncs (total_rollbacks={total_rollbacks})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
