"""Lightweight pure-Python AVM2 DoABC parser and per-class call/string extractor for SWF files."""

from __future__ import annotations

import pathlib
import struct
import zlib
from dataclasses import dataclass, field


def _read_u30(buf: bytes, pos: int) -> tuple[int, int]:
    v = 0
    for shift in range(0, 35, 7):
        if pos >= len(buf):
            return v, pos
        b = buf[pos]
        pos += 1
        v |= (b & 0x7F) << shift
        if not (b & 0x80):
            return v, pos
    return v, pos


def _read_s32(buf: bytes, pos: int) -> tuple[int, int]:
    v = 0
    for i in range(5):
        if pos >= len(buf):
            return v, pos
        b = buf[pos]
        pos += 1
        v |= (b & 0x7F) << (7 * i)
        if not (b & 0x80):
            bits = 7 * (i + 1)
            if v & (1 << (bits - 1)):
                v -= 1 << bits
            return v, pos
    return v, pos


def _skip_traits(buf: bytes, pos: int) -> tuple[int, list[int]]:
    count, pos = _read_u30(buf, pos)
    method_ids: list[int] = []
    for _ in range(count):
        _, pos = _read_u30(buf, pos)
        kind_attr = buf[pos]
        pos += 1
        kind = kind_attr & 0x0F
        if kind in (0, 6):  # Trait_Slot, Trait_Const
            _, pos = _read_u30(buf, pos)
            _, pos = _read_u30(buf, pos)
            vindex, pos = _read_u30(buf, pos)
            if vindex:
                pos += 1
        elif kind in (1, 2, 3):  # Method, Getter, Setter
            _, pos = _read_u30(buf, pos)
            mid, pos = _read_u30(buf, pos)
            method_ids.append(mid)
        elif kind == 4:  # Class
            _, pos = _read_u30(buf, pos)
            _, pos = _read_u30(buf, pos)
        elif kind == 5:  # Function
            _, pos = _read_u30(buf, pos)
            mid, pos = _read_u30(buf, pos)
            method_ids.append(mid)
        else:
            raise ValueError(f"Unsupported ABC trait kind: {kind}")
        if kind_attr & 0x40:  # ATTR_Metadata
            meta_count, pos = _read_u30(buf, pos)
            for _ in range(meta_count):
                _, pos = _read_u30(buf, pos)
    return pos, method_ids


def _skip_rect_and_header(raw: bytes) -> int:
    nbits = raw[8] >> 3
    total_bits = 5 + 4 * nbits
    return 8 + ((total_bits + 7) // 8) + 4


def _iter_doabc_blocks(swf_path: pathlib.Path) -> list[bytes]:
    raw = swf_path.read_bytes()
    if raw[:3] == b"CWS":
        raw = b"FWS" + raw[3:8] + zlib.decompress(raw[8:])
    elif raw[:3] == b"ZWS":
        raise ValueError(f"LZMA ZWS not supported in lightweight parser: {swf_path}")
    pos = _skip_rect_and_header(raw)
    blocks: list[bytes] = []
    while pos + 2 <= len(raw):
        hdr = struct.unpack_from("<H", raw, pos)[0]
        pos += 2
        tag = hdr >> 6
        length = hdr & 0x3F
        if length == 0x3F:
            length = struct.unpack_from("<I", raw, pos)[0]
            pos += 4
        payload = raw[pos : pos + length]
        pos += length
        if tag == 0:
            break
        if tag == 82:  # DoABC2
            p = 4
            while payload[p] != 0:
                p += 1
            blocks.append(payload[p + 1 :])
        elif tag == 72:  # DoABC1
            blocks.append(payload)
    return blocks


_OP_U30_1 = {
    0x04, 0x05, 0x06, 0x08,
    0x25, 0x2C, 0x2D, 0x2E, 0x2F, 0x31,
    0x40, 0x41, 0x42,
    0x53, 0x55, 0x56, 0x58, 0x59, 0x5A,
    0x5D, 0x5E, 0x5F, 0x60, 0x61, 0x62, 0x63, 0x65, 0x66, 0x67, 0x68, 0x6A,
    0x6C, 0x6D, 0x6E, 0x6F,
    0x80, 0x86, 0x92, 0x94, 0xB2, 0xC2, 0xC3,
    0xF1, 0xF2,
}

_OP_U30_2 = {0x32, 0x43, 0x44, 0x45, 0x46, 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F}
_OP_S24 = set(range(0x0C, 0x1B))
_OP_ZERO = (
    {0x01, 0x02, 0x03, 0x07, 0x09, 0x1C, 0x1D, 0x1E, 0x1F, 0x20, 0x21, 0x23}
    | set(range(0x26, 0x2C))
    | {0x30, 0x47, 0x48, 0x57, 0x64}
    | set(range(0x35, 0x40))
    | (set(range(0x70, 0x8A)) - {0x80, 0x86})
    | (set(range(0x90, 0xC8)) - {0x92, 0x94, 0xB2, 0xC2, 0xC3})
    | set(range(0xD0, 0xD8))
    | {0xF3}
)


@dataclass
class ClassAbcSummary:
    class_name: str
    called_methods: set[str] = field(default_factory=set)
    call_args_by_method: dict[str, list[list[str | int | None]]] = field(default_factory=dict)
    string_literals: set[str] = field(default_factory=set)
    property_names: set[str] = field(default_factory=set)
    decode_errors: int = 0


def _decode_method_body(
    code: bytes,
    strings: list[str],
    mnames: list[str],
    ints: list[int],
    summary: ClassAbcSummary,
) -> None:
    p = 0
    stack_vals: list[str | int | None] = []
    while p < len(code):
        op = code[p]
        p += 1
        if op == 0x24:  # pushbyte
            if p >= len(code):
                break
            val = code[p]
            if val >= 128:
                val -= 256
            p += 1
            stack_vals.append(val)
        elif op == 0x25:  # pushshort
            val, p = _read_u30(code, p)
            stack_vals.append(val)
        elif op == 0x2D:  # pushint
            idx, p = _read_u30(code, p)
            stack_vals.append(ints[idx] if idx < len(ints) else None)
        elif op == 0x2C:  # pushstring
            idx, p = _read_u30(code, p)
            s = strings[idx] if idx < len(strings) else ""
            summary.string_literals.add(s)
            stack_vals.append(s)
        elif op == 0x26:
            stack_vals.append("true")
        elif op == 0x27:
            stack_vals.append("false")
        elif op == 0x29:  # pop
            if stack_vals:
                stack_vals.pop()
        elif op == 0x2A:  # dup
            stack_vals.append(stack_vals[-1] if stack_vals else None)
        elif op in (0x20, 0x21):
            stack_vals.append(None)
        elif op in (0x45, 0x46, 0x4C, 0x4E, 0x4F):  # call*
            mn_idx, p = _read_u30(code, p)
            argc, p = _read_u30(code, p)
            mname = mnames[mn_idx] if mn_idx < len(mnames) else ""
            args = stack_vals[-argc:] if argc > 0 else []
            if mname:
                summary.called_methods.add(mname)
                summary.call_args_by_method.setdefault(mname, []).append(list(args))
            stack_vals = stack_vals[: max(0, len(stack_vals) - argc)]
            if op in (0x45, 0x46, 0x4C):
                stack_vals.append(None)
        elif op in _OP_U30_2:
            mn_idx, p = _read_u30(code, p)
            argc, p = _read_u30(code, p)
            if op == 0x4A and mn_idx < len(mnames) and mnames[mn_idx]:
                summary.property_names.add(mnames[mn_idx])
            if op != 0x32:
                stack_vals = stack_vals[: max(0, len(stack_vals) - argc)]
                if op != 0x49:
                    stack_vals.append(None)
        elif op in _OP_U30_1:
            mn_idx, p = _read_u30(code, p)
            if op in (0x5D, 0x5E, 0x5F, 0x60, 0x61, 0x66, 0x68, 0x6A, 0x59):
                if mn_idx < len(mnames) and mnames[mn_idx]:
                    summary.property_names.add(mnames[mn_idx])
            if op in (0x60, 0x5D, 0x5E, 0x5F, 0x2E, 0x2F, 0x31, 0x40, 0x41, 0x42, 0x55, 0x56, 0x58, 0x62, 0x66, 0x6C, 0x6E):
                stack_vals.append(None)
        elif op == 0x10:  # unconditional jump (also skips Doswf dead-code obfuscation blocks!)
            delta = int.from_bytes(code[p : p + 3], "little", signed=True)
            p += 3
            if delta > 0 and p + delta <= len(code):
                p += delta
        elif op in _OP_S24:
            p += 3
        elif op == 0x1B:  # lookupswitch
            p += 3
            cnt, p = _read_u30(code, p)
            p += 3 * (cnt + 1)
        elif op == 0xEF:  # debug
            p += 1
            _, p = _read_u30(code, p)
            p += 1
            _, p = _read_u30(code, p)
        elif op in _OP_ZERO:
            pass
        else:
            # Dead/obfuscated unreachable bytes placed after returns by SWF obfuscators
            summary.decode_errors += 1
            break
        if len(stack_vals) > 64:
            stack_vals = stack_vals[-32:]


def parse_swf_abc(swf_path: pathlib.Path) -> dict[str, ClassAbcSummary]:
    """Parse all DoABC blocks in a SWF and return class_name -> ClassAbcSummary."""
    result: dict[str, ClassAbcSummary] = {}
    for abc in _iter_doabc_blocks(swf_path):
        p = 4
        ints = [0]
        n, p = _read_u30(abc, p)
        for _ in range(max(0, n - 1)):
            v, p = _read_s32(abc, p)
            ints.append(v)
        n, p = _read_u30(abc, p)
        for _ in range(max(0, n - 1)):
            _, p = _read_u30(abc, p)
        n, p = _read_u30(abc, p)
        p += 8 * max(0, n - 1)
        strings = [""]
        n, p = _read_u30(abc, p)
        for _ in range(max(0, n - 1)):
            sl, p = _read_u30(abc, p)
            strings.append(abc[p : p + sl].decode("utf-8", errors="replace"))
            p += sl
        n, p = _read_u30(abc, p)
        for _ in range(max(0, n - 1)):
            p += 1
            _, p = _read_u30(abc, p)
        n, p = _read_u30(abc, p)
        for _ in range(max(0, n - 1)):
            cnt, p = _read_u30(abc, p)
            for _ in range(cnt):
                _, p = _read_u30(abc, p)
        mnames = [""]
        n, p = _read_u30(abc, p)
        for _ in range(max(0, n - 1)):
            kind = abc[p]
            p += 1
            mname = ""
            if kind in (0x07, 0x0D):
                _, p = _read_u30(abc, p)
                sidx, p = _read_u30(abc, p)
                mname = strings[sidx] if sidx < len(strings) else ""
            elif kind in (0x0F, 0x10):
                sidx, p = _read_u30(abc, p)
                mname = strings[sidx] if sidx < len(strings) else ""
            elif kind in (0x11, 0x12):
                pass
            elif kind in (0x09, 0x0E):
                sidx, p = _read_u30(abc, p)
                _, p = _read_u30(abc, p)
                mname = strings[sidx] if sidx < len(strings) else ""
            elif kind in (0x1B, 0x1C):
                _, p = _read_u30(abc, p)
            elif kind == 0x1D:
                q, p = _read_u30(abc, p)
                pc, p = _read_u30(abc, p)
                for _ in range(pc):
                    _, p = _read_u30(abc, p)
                mname = mnames[q] if q < len(mnames) else ""
            mnames.append(mname)
        mc, p = _read_u30(abc, p)
        for _ in range(mc):
            pc, p = _read_u30(abc, p)
            _, p = _read_u30(abc, p)
            for _ in range(pc):
                _, p = _read_u30(abc, p)
            _, p = _read_u30(abc, p)
            flags = abc[p]
            p += 1
            if flags & 0x08:
                oc, p = _read_u30(abc, p)
                for _ in range(oc):
                    _, p = _read_u30(abc, p)
                    p += 1
            if flags & 0x80:
                for _ in range(pc):
                    _, p = _read_u30(abc, p)
        mdc, p = _read_u30(abc, p)
        for _ in range(mdc):
            _, p = _read_u30(abc, p)
            ic, p = _read_u30(abc, p)
            for _ in range(ic * 2):
                _, p = _read_u30(abc, p)
        cc, p = _read_u30(abc, p)
        class_names: list[str] = []
        method_to_class: dict[int, str] = {}
        for idx in range(cc):
            nm_idx, p = _read_u30(abc, p)
            _, p = _read_u30(abc, p)
            flags = abc[p]
            p += 1
            if flags & 0x08:
                _, p = _read_u30(abc, p)
            ic, p = _read_u30(abc, p)
            for _ in range(ic):
                _, p = _read_u30(abc, p)
            iinit, p = _read_u30(abc, p)
            p, mids = _skip_traits(abc, p)
            cname = mnames[nm_idx] if nm_idx < len(mnames) else f"cls_{idx}"
            class_names.append(cname)
            result.setdefault(cname, ClassAbcSummary(cname))
            method_to_class[iinit] = cname
            for mid in mids:
                method_to_class[mid] = cname
        for idx in range(cc):
            cinit, p = _read_u30(abc, p)
            p, mids = _skip_traits(abc, p)
            cname = class_names[idx]
            method_to_class[cinit] = cname
            for mid in mids:
                method_to_class[mid] = cname
        sc, p = _read_u30(abc, p)
        for _ in range(sc):
            sinit, p = _read_u30(abc, p)
            p, mids = _skip_traits(abc, p)
            for mid in [sinit, *mids]:
                method_to_class.setdefault(mid, "_script_init")
        mbc, p = _read_u30(abc, p)
        for _ in range(mbc):
            midx, p = _read_u30(abc, p)
            for _ in range(4):
                _, p = _read_u30(abc, p)
            clen, p = _read_u30(abc, p)
            code = abc[p : p + clen]
            p += clen
            ec, p = _read_u30(abc, p)
            for _ in range(ec):
                for _ in range(5):
                    _, p = _read_u30(abc, p)
            p, _ = _skip_traits(abc, p)
            cname = method_to_class.get(midx, "_anon")
            summary = result.setdefault(cname, ClassAbcSummary(cname))
            _decode_method_body(code, strings, mnames, ints, summary)
    return result
