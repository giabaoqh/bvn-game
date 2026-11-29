#!/usr/bin/env python3
"""Automated dual-process UDP LAN determinism & regression harness for BVN Native."""

import argparse
import re
import socket
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_BIN = ROOT / "target" / "debug" / "bvn-native"

LAN_LINE_RE = re.compile(
    r"\[lan\] role=(\S+) frames=(\d+) confirmed=(-?\d+) target_frame=(\d+) "
    r"target_hash=(0x[0-9a-fA-F]+) rollbacks=(\d+) max_dist=(\d+) desyncs=(\d+) "
    r"rtt=(.+?) local_behind=(\S+) remote_behind=(\S+) send_q=(\S+) dup_entities=(true|false)"
)
REF_LINE_RE = re.compile(
    r"\[lan-ref\] frames=(\d+) target_frame=(\d+) target_hash=(0x[0-9a-fA-F]+)"
)


def alloc_udp_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def run_case(
    binary: Path,
    frames: int,
    input_delay: int,
    host_delay_s: float = 0.0,
    guest_delay_s: float = 0.15,
    max_prediction: int = 8,
) -> dict:
    p_host = alloc_udp_port()
    p_guest = alloc_udp_port()
    while p_guest == p_host:
        p_guest = alloc_udp_port()

    timeout_s = max(25.0, frames / 60.0 + 20.0)
    host_cmd = [
        str(binary),
        "--lan-host",
        "--bind",
        f"127.0.0.1:{p_host}",
        "--frames",
        str(frames),
        "--input-delay",
        str(input_delay),
        "--max-prediction",
        str(max_prediction),
        "--timeout-ms",
        "10000",
    ]
    guest_cmd = [
        str(binary),
        "--lan-join",
        "--bind",
        f"127.0.0.1:{p_guest}",
        "--peer",
        f"127.0.0.1:{p_host}",
        "--frames",
        str(frames),
        "--input-delay",
        str(input_delay),
        "--max-prediction",
        str(max_prediction),
        "--timeout-ms",
        "10000",
    ]
    ref_cmd = [
        str(binary),
        "--lan-ref",
        "--frames",
        str(frames),
        "--input-delay",
        str(input_delay),
    ]

    ref_proc = subprocess.run(
        ref_cmd, cwd=ROOT, capture_output=True, text=True, timeout=timeout_s
    )
    if ref_proc.returncode != 0:
        raise RuntimeError(f"reference replay failed: {ref_proc.stderr}")
    ref_m = REF_LINE_RE.search(ref_proc.stdout)
    if not ref_m:
        raise RuntimeError(f"missing [lan-ref] line: {ref_proc.stdout}")
    ref_hash = ref_m.group(3).lower()

    proc_h = None
    proc_g = None
    try:
        if host_delay_s <= guest_delay_s:
            if host_delay_s > 0:
                time.sleep(host_delay_s)
            proc_h = subprocess.Popen(
                host_cmd, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True
            )
            time.sleep(guest_delay_s - host_delay_s)
            proc_g = subprocess.Popen(
                guest_cmd, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True
            )
        else:
            if guest_delay_s > 0:
                time.sleep(guest_delay_s)
            proc_g = subprocess.Popen(
                guest_cmd, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True
            )
            time.sleep(host_delay_s - guest_delay_s)
            proc_h = subprocess.Popen(
                host_cmd, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True
            )

        out_h, err_h = proc_h.communicate(timeout=timeout_s)
        out_g, err_g = proc_g.communicate(timeout=timeout_s)
    except Exception:
        for p in (proc_h, proc_g):
            if p is not None and p.poll() is None:
                p.kill()
                p.wait()
        raise

    if proc_h.returncode != 0 or proc_g.returncode != 0:
        raise RuntimeError(
            f"nonzero exit rc=({proc_h.returncode},{proc_g.returncode})\n"
            f"HOST stderr: {err_h}\nGUEST stderr: {err_g}"
        )

    mh = LAN_LINE_RE.search(out_h)
    mg = LAN_LINE_RE.search(out_g)
    if not mh or not mg:
        raise RuntimeError(f"failed to parse output:\nHOST: {out_h}\nGUEST: {out_g}")

    res = {
        "frames": frames,
        "input_delay": input_delay,
        "host_confirmed": int(mh.group(3)),
        "guest_confirmed": int(mg.group(3)),
        "target_frame": int(mh.group(4)),
        "host_hash": mh.group(5).lower(),
        "guest_hash": mg.group(5).lower(),
        "ref_hash": ref_hash,
        "host_rollbacks": int(mh.group(6)),
        "host_max_dist": int(mh.group(7)),
        "guest_rollbacks": int(mg.group(6)),
        "guest_max_dist": int(mg.group(7)),
        "desyncs": int(mh.group(8)) + int(mg.group(8)),
        "rtt_host": mh.group(9),
        "rtt_guest": mg.group(9),
    }
    if res["host_confirmed"] < res["target_frame"] or res["guest_confirmed"] < res["target_frame"]:
        raise AssertionError(f"target_frame not confirmed: {res}")
    if res["desyncs"] != 0:
        raise AssertionError(f"desync detected: {res}")
    if mh.group(13) == "true" or mg.group(13) == "true":
        raise AssertionError("duplicate entity IDs detected")
    if not (res["host_hash"] == res["guest_hash"] == res["ref_hash"]):
        raise AssertionError(f"HASH MISMATCH: {res}")
    return res


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", type=Path, default=DEFAULT_BIN)
    ap.add_argument("--quick", action="store_true", help="Skip 1800/3600 long runs")
    args = ap.parse_args()

    if not args.bin.exists():
        print(f"ERROR: binary not found at {args.bin} (run cargo build first)", file=sys.stderr)
        return 1

    cases = []
    # 10 runs with input_delay=2, frames=300 across varied startup offsets
    offsets = [
        (0.0, 0.0),
        (0.0, 0.10),
        (0.0, 0.20),
        (0.0, 0.30),
        (0.10, 0.0),
        (0.20, 0.0),
        (0.0, 0.05),
        (0.0, 0.25),
        (0.15, 0.0),
        (0.0, 0.15),
    ]
    for idx, (hd, gd) in enumerate(offsets, 1):
        r = run_case(args.bin, 300, 2, hd, gd)
        print(
            f"[delay2-run-{idx:02d}] offset=({hd:.2f},{gd:.2f}) hash={r['host_hash']} "
            f"rb=({r['host_rollbacks']},{r['guest_rollbacks']}) max_d=({r['host_max_dist']},{r['guest_max_dist']}) "
            f"rtt=({r['rtt_host']},{r['rtt_guest']})"
        )
        cases.append(r)

    for delay in (0, 4):
        r = run_case(args.bin, 300, delay, 0.0, 0.20)
        print(
            f"[delay{delay}-300] hash={r['host_hash']} rb=({r['host_rollbacks']},{r['guest_rollbacks']}) "
            f"rtt=({r['rtt_host']},{r['rtt_guest']})"
        )
        cases.append(r)

    if not args.quick:
        for frames in (1800, 3600):
            r = run_case(args.bin, frames, 2, 0.0, 0.20)
            print(
                f"[delay2-{frames}] hash={r['host_hash']} rb=({r['host_rollbacks']},{r['guest_rollbacks']}) "
                f"max_d=({r['host_max_dist']},{r['guest_max_dist']}) rtt=({r['rtt_host']},{r['rtt_guest']})"
            )
            cases.append(r)

    total_rb = sum(c["host_rollbacks"] + c["guest_rollbacks"] for c in cases)
    if total_rb == 0:
        print("WARNING: no rollbacks observed across matrix", file=sys.stderr)
        return 1
    print(f"PASS: {len(cases)} dual-process UDP matrix runs converged with 0 desyncs (total_rollbacks={total_rb})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
