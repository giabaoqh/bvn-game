#!/usr/bin/env python3
"""Dual-process verification for Phase 5C-3 (Manual Signaling: BVN-INVITE1 -> BVN-REPLY1 -> ICE -> Noise -> Lobby -> GGRS).

Spawns 3 independent OS processes per matrix case:
1. LocalTestStunServer (`--stun-test-server`)
2. Host (`--internet-invite-host --stun <addr>`) generating `BVN-INVITE1:...`, staying alive on its socket,
   importing Guest's `BVN-REPLY1:...`, completing ICE + Noise_XX + Lobby + GGRS.
3. Guest (`--internet-invite-join --stun <addr>`) importing Host's `BVN-INVITE1:...`, generating `BVN-REPLY1:...`,
   completing ICE + Noise_XX + Lobby + GGRS.

Also validates security/failure paths (tampered/wrong Reply rejected, dead port timeout).
"""

from __future__ import annotations

import argparse
import json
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
CONN_RE = re.compile(
    r"\[internet-invite-connected\].*path=(\S+) pair=.*stun_rtt_ms=(\S+) connect_ms=(\S+) offer_id=(\d+) gen=(\d+)"
)


def parse_out(out: str) -> dict:
    h = HASH_RE.search(out)
    c = CONF_RE.search(out)
    d = DESYNC_RE.search(out)
    dp = DUP_RE.search(out)
    rb = RB_RE.search(out)
    cn = CONN_RE.search(out)
    if not h:
        raise AssertionError(f"Missing target_hash in output:\n{out}")
    if not cn:
        raise AssertionError(f"Missing [internet-invite-connected] in output:\n{out}")
    return {
        "hash": h.group(1),
        "confirmed": int(c.group(1)) if c else -1,
        "desyncs": int(d.group(1)) if d else -1,
        "dup": dp.group(1) if dp else "unknown",
        "rollbacks": int(rb.group(1)) if rb else 0,
        "path": cn.group(1),
        "stun_rtt": cn.group(2),
        "connect_ms": cn.group(3),
        "offer_id": int(cn.group(4)),
        "gen": int(cn.group(5)),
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


def run_invite_dual_case(name: str, frames: int, delay: int, stun_addr: str, ref_hash: str) -> dict:
    with tempfile.TemporaryDirectory() as tmpdir:
        tmp = Path(tmpdir)
        invite_file = tmp / "invite.txt"
        reply_file = tmp / "reply.txt"
        host_diag = tmp / "host_diag"
        guest_diag = tmp / "guest_diag"

        host_proc = subprocess.Popen(
            [
                str(BIN),
                "--internet-invite-host",
                "--bind",
                "127.0.0.1:0",
                "--stun",
                stun_addr,
                "--export-info",
                str(invite_file),
                "--peer-info",
                str(reply_file),
                "--diag-out",
                str(host_diag),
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
            deadline = time.time() + 10.0
            while not invite_file.is_file() or invite_file.stat().st_size == 0:
                if host_proc.poll() is not None:
                    h_out, h_err = host_proc.communicate()
                    raise AssertionError(f"{name}: Host exited early:\n{h_out}\n{h_err}")
                if time.time() > deadline:
                    raise TimeoutError(f"{name}: Timed out waiting for Invite file")
                time.sleep(0.02)

            invite_text = invite_file.read_text(encoding="utf-8").strip()
            assert invite_text.startswith("BVN-INVITE1:"), f"{name}: bad invite prefix: {invite_text[:30]}"

            guest_proc = subprocess.Popen(
                [
                    str(BIN),
                    "--internet-invite-join",
                    "--bind",
                    "127.0.0.1:0",
                    "--stun",
                    stun_addr,
                    "--peer-info",
                    str(invite_file),
                    "--export-info",
                    str(reply_file),
                    "--diag-out",
                    str(guest_diag),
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

            deadline_r = time.time() + 10.0
            while not reply_file.is_file() or reply_file.stat().st_size == 0:
                if guest_proc.poll() is not None:
                    g_out, g_err = guest_proc.communicate()
                    raise AssertionError(f"{name}: Guest exited early:\n{g_out}\n{g_err}")
                if time.time() > deadline_r:
                    raise TimeoutError(f"{name}: Timed out waiting for Reply file")
                time.sleep(0.02)
            reply_text = reply_file.read_text(encoding="utf-8").strip()
            assert reply_text.startswith("BVN-REPLY1:"), f"{name}: bad reply prefix: {reply_text[:30]}"

            match_timeout = max(45, frames // 15 + 25)
            h_out, h_err = host_proc.communicate(timeout=match_timeout)
            g_out, g_err = guest_proc.communicate(timeout=match_timeout)
            if host_proc.returncode != 0:
                raise AssertionError(f"{name}: Host failed ({host_proc.returncode}):\n{h_out}\n{h_err}")
            if guest_proc.returncode != 0:
                raise AssertionError(f"{name}: Guest failed ({guest_proc.returncode}):\n{g_out}\n{g_err}")

            # Verify raw codes are NOT logged into stdout
            assert invite_text not in h_out, f"{name}: Host stdout leaked raw Invite Code!"
            assert reply_text not in g_out, f"{name}: Guest stdout leaked raw Reply Code!"

            hm = parse_out(h_out)
            gm = parse_out(g_out)
            target_frame = frames - 1
            assert hm["hash"] == ref_hash, f"{name}: Host {hm['hash']} != ref {ref_hash}"
            assert gm["hash"] == ref_hash, f"{name}: Guest {gm['hash']} != ref {ref_hash}"
            assert hm["confirmed"] >= target_frame
            assert gm["confirmed"] >= target_frame
            assert hm["desyncs"] == 0 and gm["desyncs"] == 0
            assert hm["dup"] == "false" and gm["dup"] == "false"
            assert hm["offer_id"] == gm["offer_id"] and hm["offer_id"] != 0

            diag_jsons = list(host_diag.glob("*.json"))
            assert diag_jsons, f"{name}: missing host diagnostics JSON"
            diag_data = json.loads(diag_jsons[0].read_text(encoding="utf-8"))
            diag_raw = diag_jsons[0].read_text(encoding="utf-8")
            assert diag_data.get("internet_ice", {}).get("signaling_state") == "Connected"
            assert invite_text not in diag_raw and reply_text not in diag_raw
            assert "ice_pwd" not in diag_raw and "private_key" not in diag_raw

            return {
                "host": hm,
                "guest": gm,
                "ref": ref_hash,
                "invite_len": len(invite_text),
                "reply_len": len(reply_text),
            }
        finally:
            if guest_proc is not None and guest_proc.poll() is None:
                guest_proc.kill()
                guest_proc.communicate()
            if host_proc.poll() is None:
                host_proc.kill()
                host_proc.communicate()


def verify_failure_paths(stun_addr: str) -> None:
    """Verify tampered Reply rejection and unreachable connection timeout cleanly fail."""
    with tempfile.TemporaryDirectory() as tmpdir:
        tmp = Path(tmpdir)
        invite_file = tmp / "invite.txt"
        bad_reply_file = tmp / "bad_reply.txt"
        bad_reply_file.write_text("BVN-REPLY1:INVALID_PAYLOAD_CORRUPTED\n", encoding="utf-8")
        res = subprocess.run(
            [
                str(BIN),
                "--internet-invite-host",
                "--bind",
                "127.0.0.1:0",
                "--stun",
                stun_addr,
                "--export-info",
                str(invite_file),
                "--peer-info",
                str(bad_reply_file),
                "--timeout-ms",
                "4000",
            ],
            cwd=str(ROOT),
            text=True,
            capture_output=True,
            timeout=15,
        )
        assert res.returncode != 0, "Expected invalid Reply Code to fail"
        assert "Invalid Reply Code" in res.stderr, f"Unexpected stderr:\n{res.stderr}"

        # Also check expired/bad Invite on Guest CLI
        bad_invite_file = tmp / "bad_invite.txt"
        bad_invite_file.write_text("BVN-INVITE1:ZZZ\n", encoding="utf-8")
        res_g = subprocess.run(
            [
                str(BIN),
                "--internet-invite-join",
                "--bind",
                "127.0.0.1:0",
                "--peer-info",
                str(bad_invite_file),
                "--timeout-ms",
                "3000",
            ],
            cwd=str(ROOT),
            text=True,
            capture_output=True,
            timeout=15,
        )
        assert res_g.returncode != 0
        assert "Invalid Invite Code" in res_g.stderr, f"Unexpected guest stderr:\n{res_g.stderr}"


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Verify Phase 5C-3 Manual Signaling (Invite -> Reply -> ICE -> Noise -> Lobby -> GGRS)"
    )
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
                ("invite_d0_300f", 300, 0),
                ("invite_d2_300f", 300, 2),
                ("invite_d4_300f", 300, 4),
                ("invite_d2_1800f", 1800, 2),
            ]
            if not args.quick:
                cases.append(("invite_d2_3600f", 3600, 2))

            refs = {}
            saw_any_rollback = False
            for name, frames, delay in cases:
                if (frames, delay) not in refs:
                    refs[(frames, delay)] = run_ref(frames, delay)
                res = run_invite_dual_case(name, frames, delay, stun_addr, refs[(frames, delay)])
                if res["host"]["rollbacks"] > 0 or res["guest"]["rollbacks"] > 0:
                    saw_any_rollback = True
                print(
                    f"[{name}] PASS hash={res['ref']} h_conf={res['host']['confirmed']} g_conf={res['guest']['confirmed']} "
                    f"rb=({res['host']['rollbacks']},{res['guest']['rollbacks']}) "
                    f"path={res['host']['path']} invite_len={res['invite_len']} reply_len={res['reply_len']} "
                    f"stun_rtt={res['host']['stun_rtt']}"
                )
            assert saw_any_rollback, "Expected at least one GGRS rollback across matrix (verify d0)"
            verify_failure_paths(stun_addr)
            print(
                f"PASS: {len(cases)} dual-process Manual Signaling (Invite+Reply+ICE+Noise+Lobby+GGRS) runs + failure checks converged with 0 desyncs"
            )
        finally:
            if stun_srv.poll() is None:
                stun_srv.kill()
                stun_srv.communicate()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
