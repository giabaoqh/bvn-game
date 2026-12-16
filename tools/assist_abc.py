"""Bounded symbolic AVM2 reader for assist SWF classes (`main_mc` frame scripts, `defineAction`).

This module never executes arbitrary AS3. It walks method bytecode with a symbolic stack:

- Literal pushes, `newobject`, `newarray`, property chains and calls are tracked as data.
- Conditional branches are followed only when the condition folds to a constant
  (SWF obfuscators insert opaque `if(!(87 + 87))` style decoys). Any branch whose
  condition depends on runtime game state is recorded as an explicit
  `{"kind": "unsupported_conditional"}` event and the walk of that method stops,
  so conditional gameplay is never flattened.
- Execution is bounded (`MAX_STEPS`, `MAX_STACK`) and fully deterministic.
"""

from __future__ import annotations

import math
import pathlib
import struct
import sys
import zlib
from dataclasses import dataclass, field

MAX_STEPS = 50_000
MAX_STACK = 256


# --------------------------------------------------------------------------- raw readers


def _u30(buf: bytes, pos: int) -> tuple[int, int]:
    v = 0
    for shift in range(0, 35, 7):
        b = buf[pos]
        pos += 1
        v |= (b & 0x7F) << shift
        if not (b & 0x80):
            break
    return v, pos


def _s32(buf: bytes, pos: int) -> tuple[int, int]:
    v = 0
    shift = 0
    for _ in range(5):
        b = buf[pos]
        pos += 1
        v |= (b & 0x7F) << shift
        shift += 7
        if not (b & 0x80):
            break
    if shift < 32 and v & (1 << (shift - 1)):
        v -= 1 << shift
    v &= 0xFFFFFFFF
    return (v - (1 << 32) if v & 0x80000000 else v), pos


def _s24(buf: bytes, pos: int) -> int:
    return int.from_bytes(buf[pos : pos + 3], "little", signed=True)


def iter_doabc(swf_path: pathlib.Path) -> list[bytes]:
    raw = swf_path.read_bytes()
    sig = raw[:3]
    if sig == b"CWS":
        body = raw[:8] + zlib.decompress(raw[8:])
    elif sig == b"FWS":
        body = raw
    else:
        raise ValueError(f"{swf_path}: unsupported SWF signature {sig!r}")
    nbits = body[8] >> 3
    pos = 8 + (5 + nbits * 4 + 7) // 8 + 4
    blocks: list[bytes] = []
    while pos + 2 <= len(body):
        code_len = struct.unpack_from("<H", body, pos)[0]
        pos += 2
        tag, ln = code_len >> 6, code_len & 0x3F
        if ln == 0x3F:
            ln = struct.unpack_from("<I", body, pos)[0]
            pos += 4
        data = body[pos : pos + ln]
        pos += ln
        if tag == 82:  # DoABC2: flags u32 + name cstring
            nul = data.index(b"\x00", 4)
            blocks.append(data[nul + 1 :])
        elif tag == 72:
            blocks.append(data)
        elif tag == 0:
            break
    return blocks


# --------------------------------------------------------------------------- ABC model


@dataclass
class Multiname:
    kind: int
    name: str | None  # None for runtime (L) names
    rt_ns: bool = False
    rt_name: bool = False


@dataclass
class AbcClass:
    name: str
    super_name: str
    iinit: int
    methods: dict[str, int] = field(default_factory=dict)  # trait name -> method idx
    consts: dict[str, object] = field(default_factory=dict)  # slot/const default values


@dataclass
class AbcFile:
    ints: list[int]
    uints: list[int]
    doubles: list[float]
    strings: list[str]
    multinames: list[Multiname]
    classes: list[AbcClass]
    bodies: dict[int, bytes]


def _read_traits(
    abc: bytes,
    p: int,
    mnames: list[Multiname],
    consts: tuple[list[int], list[int], list[float], list[str]] | None = None,
) -> tuple[int, dict[str, int], dict[str, object]]:
    out: dict[str, int] = {}
    trait_consts: dict[str, object] = {}
    count, p = _u30(abc, p)
    for _ in range(count):
        name_idx, p = _u30(abc, p)
        kind_b = abc[p]
        p += 1
        kind = kind_b & 0x0F
        attrs = kind_b >> 4
        if kind in (0, 6):  # slot / const
            _, p = _u30(abc, p)
            _, p = _u30(abc, p)
            vidx, p = _u30(abc, p)
            if vidx:
                vkind = abc[p]
                p += 1
                nm = mnames[name_idx].name if name_idx < len(mnames) else None
                if nm and consts is not None:
                    ints, uints, doubles, strings = consts
                    if vkind == 0x03 and vidx < len(ints):
                        trait_consts[nm] = ints[vidx]
                    elif vkind == 0x04 and vidx < len(uints):
                        trait_consts[nm] = uints[vidx]
                    elif vkind == 0x06 and vidx < len(doubles):
                        trait_consts[nm] = _norm_num(doubles[vidx])
                    elif vkind == 0x01 and vidx < len(strings):
                        trait_consts[nm] = strings[vidx]
                    elif vkind == 0x0A:
                        trait_consts[nm] = False
                    elif vkind == 0x0B:
                        trait_consts[nm] = True
                    elif vkind == 0x0C:
                        trait_consts[nm] = None
        elif kind in (1, 2, 3):  # method / getter / setter
            _, p = _u30(abc, p)
            midx, p = _u30(abc, p)
            nm = mnames[name_idx].name if name_idx < len(mnames) else None
            if nm and kind == 1:
                out[nm] = midx
        elif kind in (4, 5):  # class / function
            _, p = _u30(abc, p)
            _, p = _u30(abc, p)
        else:
            raise ValueError(f"bad trait kind {kind}")
        if attrs & 0x04:
            mc, p = _u30(abc, p)
            for _ in range(mc):
                _, p = _u30(abc, p)
    return p, out, trait_consts


def parse_abc(abc: bytes) -> AbcFile:
    p = 4
    n, p = _u30(abc, p)
    ints = [0]
    for _ in range(max(0, n - 1)):
        v, p = _s32(abc, p)
        ints.append(v)
    n, p = _u30(abc, p)
    uints = [0]
    for _ in range(max(0, n - 1)):
        v, p = _u30(abc, p)
        uints.append(v)
    n, p = _u30(abc, p)
    doubles = [math.nan]
    for _ in range(max(0, n - 1)):
        doubles.append(struct.unpack_from("<d", abc, p)[0])
        p += 8
    n, p = _u30(abc, p)
    strings = [""]
    for _ in range(max(0, n - 1)):
        ln, p = _u30(abc, p)
        strings.append(abc[p : p + ln].decode("utf-8", errors="replace"))
        p += ln
    n, p = _u30(abc, p)
    for _ in range(max(0, n - 1)):  # namespaces
        p += 1
        _, p = _u30(abc, p)
    n, p = _u30(abc, p)
    for _ in range(max(0, n - 1)):  # ns sets
        c, p = _u30(abc, p)
        for _ in range(c):
            _, p = _u30(abc, p)
    n, p = _u30(abc, p)
    mnames: list[Multiname] = [Multiname(0, None)]
    for _ in range(max(0, n - 1)):
        kind = abc[p]
        p += 1
        if kind in (0x07, 0x0D):
            _, p = _u30(abc, p)
            s, p = _u30(abc, p)
            mnames.append(Multiname(kind, strings[s] if s else None))
        elif kind in (0x0F, 0x10):
            s, p = _u30(abc, p)
            mnames.append(Multiname(kind, strings[s] if s else None, rt_ns=True))
        elif kind in (0x11, 0x12):
            mnames.append(Multiname(kind, None, rt_ns=True, rt_name=True))
        elif kind in (0x09, 0x0E):
            s, p = _u30(abc, p)
            _, p = _u30(abc, p)
            mnames.append(Multiname(kind, strings[s] if s else None))
        elif kind in (0x1B, 0x1C):
            _, p = _u30(abc, p)
            mnames.append(Multiname(kind, None, rt_name=True))
        elif kind == 0x1D:
            q, p = _u30(abc, p)
            pc, p = _u30(abc, p)
            for _ in range(pc):
                _, p = _u30(abc, p)
            mnames.append(Multiname(kind, mnames[q].name if q < len(mnames) else None))
        else:
            raise ValueError(f"bad multiname kind {kind:#x}")
    mc, p = _u30(abc, p)
    for _ in range(mc):
        pc, p = _u30(abc, p)
        _, p = _u30(abc, p)
        for _ in range(pc):
            _, p = _u30(abc, p)
        _, p = _u30(abc, p)
        flags = abc[p]
        p += 1
        if flags & 0x08:
            oc, p = _u30(abc, p)
            for _ in range(oc):
                _, p = _u30(abc, p)
                p += 1
        if flags & 0x80:
            for _ in range(pc):
                _, p = _u30(abc, p)
    n, p = _u30(abc, p)
    for _ in range(n):  # metadata
        _, p = _u30(abc, p)
        ic, p = _u30(abc, p)
        for _ in range(ic * 2):
            _, p = _u30(abc, p)
    cc, p = _u30(abc, p)
    classes: list[AbcClass] = []
    pool_tuple = (ints, uints, doubles, strings)
    for _ in range(cc):
        nm, p = _u30(abc, p)
        sup, p = _u30(abc, p)
        flags = abc[p]
        p += 1
        if flags & 0x08:
            _, p = _u30(abc, p)
        ic, p = _u30(abc, p)
        for _ in range(ic):
            _, p = _u30(abc, p)
        iinit, p = _u30(abc, p)
        p, methods, iconsts = _read_traits(abc, p, mnames, pool_tuple)
        classes.append(
            AbcClass(
                name=mnames[nm].name or f"cls_{len(classes)}",
                super_name=mnames[sup].name or "",
                iinit=iinit,
                methods=methods,
                consts=iconsts,
            )
        )
    for ci in range(cc):
        _, p = _u30(abc, p)
        p, _, cconsts = _read_traits(abc, p, mnames, pool_tuple)
        for k, v in cconsts.items():
            classes[ci].consts.setdefault(k, v)
    sc, p = _u30(abc, p)
    for _ in range(sc):
        _, p = _u30(abc, p)
        p, _, _ = _read_traits(abc, p, mnames)
    bc, p = _u30(abc, p)
    bodies: dict[int, bytes] = {}
    for _ in range(bc):
        midx, p = _u30(abc, p)
        for _ in range(4):
            _, p = _u30(abc, p)
        cl, p = _u30(abc, p)
        bodies[midx] = abc[p : p + cl]
        p += cl
        ec, p = _u30(abc, p)
        for _ in range(ec * 5):
            _, p = _u30(abc, p)
        p, _, _ = _read_traits(abc, p, mnames)
    return AbcFile(ints, uints, doubles, strings, mnames, classes, bodies)


# --------------------------------------------------------------------------- symbolic values


class _This:
    def __repr__(self) -> str:
        return "this"


THIS = _This()


class _Undef:
    def __repr__(self) -> str:
        return "undefined"


UNDEF = _Undef()


@dataclass(frozen=True)
class Ref:
    """Symbolic reference: `path` from `this` / global scope, or a call result."""

    path: tuple[str, ...]

    def __repr__(self) -> str:
        return ".".join(self.path)


class Unknown:
    def __init__(self, why: str) -> None:
        self.why = why

    def __repr__(self) -> str:
        return f"<unknown:{self.why}>"


class Unfoldable(Exception):
    pass


_GLOBAL_FUNCS = {"Boolean", "Number", "int", "uint", "String", "isNaN"}


def _to_num(v: object) -> float:
    if isinstance(v, bool):
        return 1.0 if v else 0.0
    if isinstance(v, (int, float)):
        return float(v)
    if v is None:
        return 0.0
    if v is UNDEF:
        return math.nan
    if isinstance(v, str):
        s = v.strip()
        if s == "":
            return 0.0
        try:
            return float(int(s, 16)) if s.lower().startswith("0x") else float(s)
        except ValueError:
            return math.nan
    if v is THIS or isinstance(v, (Ref, dict, list)):
        if isinstance(v, Ref) and v.path and v.path[0] == "class":
            return math.nan
        if v is THIS or isinstance(v, (dict, list)):
            return math.nan
    raise Unfoldable(repr(v))


def _to_bool(v: object) -> bool:
    if isinstance(v, bool):
        return v
    if isinstance(v, (int, float)):
        return not (v == 0 or (isinstance(v, float) and math.isnan(v)))
    if isinstance(v, str):
        return v != ""
    if v is None or v is UNDEF:
        return False
    if v is THIS or isinstance(v, (dict, list)):
        return True
    if isinstance(v, Ref) and v.path and v.path[0] == "class":
        return True
    raise Unfoldable(repr(v))


def _to_i32(v: object) -> int:
    n = _to_num(v)
    if math.isnan(n) or math.isinf(n):
        return 0
    i = int(n) & 0xFFFFFFFF
    return i - (1 << 32) if i & 0x80000000 else i


def _norm_num(n: float) -> int | float:
    if not math.isnan(n) and not math.isinf(n) and n == int(n) and abs(n) < 2**53:
        return int(n)
    return n


def _typeof(v: object) -> str:
    if isinstance(v, bool):
        return "boolean"
    if isinstance(v, (int, float)):
        return "number"
    if isinstance(v, str):
        return "string"
    if v is UNDEF:
        return "undefined"
    if v is None or v is THIS or isinstance(v, (dict, list)):
        return "object"
    if isinstance(v, Ref) and v.path and v.path[0] == "class":
        return "object"
    raise Unfoldable(repr(v))


def _loose_eq(a: object, b: object) -> bool:
    if a is None or a is UNDEF:
        return b is None or b is UNDEF
    if b is None or b is UNDEF:
        return False
    if isinstance(a, str) and isinstance(b, str):
        return a == b
    if (a is THIS or isinstance(a, (Ref, dict, list))) or (
        b is THIS or isinstance(b, (Ref, dict, list))
    ):
        if a is b:
            return True
        if isinstance(a, (int, float, bool, str)) or isinstance(b, (int, float, bool, str)):
            return False
        raise Unfoldable("object eq")
    return _to_num(a) == _to_num(b)


def _strict_eq(a: object, b: object) -> bool:
    num = (int, float)
    if isinstance(a, bool) or isinstance(b, bool):
        return type(a) is type(b) and a == b
    if isinstance(a, num) and isinstance(b, num):
        return float(a) == float(b)
    if isinstance(a, str) or isinstance(b, str):
        return isinstance(a, str) and isinstance(b, str) and a == b
    if a is None or a is UNDEF or b is None or b is UNDEF:
        return a is b
    if a is b:
        return True
    if isinstance(a, (Ref, Unknown)) or isinstance(b, (Ref, Unknown)):
        raise Unfoldable("ref strict eq")
    return False


def _less(a: object, b: object) -> bool | None:
    if isinstance(a, str) and isinstance(b, str):
        return a < b
    x, y = _to_num(a), _to_num(b)
    if math.isnan(x) or math.isnan(y):
        return None
    return x < y


def _plain(v: object) -> object:
    """JSON-ready plain value for an argument."""
    if isinstance(v, float):
        return _norm_num(v)
    if isinstance(v, (int, str, bool)) or v is None:
        return v
    if v is UNDEF:
        return None
    if isinstance(v, dict):
        return {k: _plain(x) for k, x in v.items()}
    if isinstance(v, list):
        return [_plain(x) for x in v]
    if v is THIS:
        return {"$ref": "this"}
    if isinstance(v, Ref):
        return {"$ref": ".".join(v.path)}
    return {"$unknown": getattr(v, "why", repr(v))}


# --------------------------------------------------------------------------- interpreter

_COND_OPS = {
    0x0C: "nlt",
    0x0D: "nle",
    0x0E: "ngt",
    0x0F: "nge",
    0x13: "eq",
    0x14: "ne",
    0x15: "lt",
    0x16: "le",
    0x17: "gt",
    0x18: "ge",
    0x19: "stricteq",
    0x1A: "strictne",
}


def _eval_cond(kind: str, a: object, b: object) -> bool:
    if kind in ("eq", "ne"):
        r = _loose_eq(a, b)
        return r if kind == "eq" else not r
    if kind in ("stricteq", "strictne"):
        r = _strict_eq(a, b)
        return r if kind == "stricteq" else not r
    if kind in ("lt", "nlt"):
        r = _less(a, b)
    elif kind in ("le", "nle"):
        r2 = _less(b, a)
        r = None if r2 is None else not r2
    elif kind in ("gt", "ngt"):
        r = _less(b, a)
    else:  # ge, nge
        r2 = _less(a, b)
        r = None if r2 is None else not r2
    if kind.startswith("n"):
        return not bool(r)  # NaN -> "not less" is true
    return bool(r)


@dataclass
class MethodTrace:
    calls: list[dict] = field(default_factory=list)
    unsupported: list[dict] = field(default_factory=list)
    steps: int = 0


def _binop(op: int, a: object, b: object) -> object:
    if op in (0xA0, 0xC5):  # add
        if op == 0xA0 and (isinstance(a, str) or isinstance(b, str)):
            if isinstance(a, (Ref, Unknown)) or isinstance(b, (Ref, Unknown)):
                raise Unfoldable("str concat ref")
            return f"{_str(a)}{_str(b)}"
        r = _to_num(a) + _to_num(b)
        return _to_i32(r) if op == 0xC5 else _norm_num(r)
    if op in (0xA1, 0xC6):
        r = _to_num(a) - _to_num(b)
        return _to_i32(r) if op == 0xC6 else _norm_num(r)
    if op in (0xA2, 0xC7):
        r = _to_num(a) * _to_num(b)
        return _to_i32(r) if op == 0xC7 else _norm_num(r)
    if op == 0xA3:
        x, y = _to_num(a), _to_num(b)
        if y == 0:
            return math.nan if x == 0 or math.isnan(x) else math.copysign(math.inf, x)
        return _norm_num(x / y)
    if op == 0xA4:
        x, y = _to_num(a), _to_num(b)
        if y == 0 or math.isnan(x) or math.isnan(y) or math.isinf(x):
            return math.nan
        return _norm_num(math.fmod(x, y))
    ia, ib = _to_i32(a), _to_i32(b)
    if op == 0xA5:
        return _to_i32(ia << (ib & 31))
    if op == 0xA6:
        return ia >> (ib & 31)
    if op == 0xA7:
        return (ia & 0xFFFFFFFF) >> (ib & 31)
    if op == 0xA8:
        return _to_i32(ia & ib)
    if op == 0xA9:
        return _to_i32(ia | ib)
    if op == 0xAA:
        return _to_i32(ia ^ ib)
    raise Unfoldable(f"binop {op:#x}")


def _str(v: object) -> str:
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, float):
        n = _norm_num(v)
        return "NaN" if isinstance(n, float) and math.isnan(n) else str(n)
    if v is None:
        return "null"
    if v is UNDEF:
        return "undefined"
    return str(v)


def run_method(abc: AbcFile, midx: int, consts: dict[str, object] | None = None) -> MethodTrace:
    """Symbolically walk one method body; return recorded calls/unsupported branches."""
    code = abc.bodies.get(midx, b"")
    tr = MethodTrace()
    stack: list[object] = []
    scope: list[object] = []
    locals_: dict[int, object] = {0: THIS}
    p = 0
    mn = abc.multinames

    def pop() -> object:
        return stack.pop() if stack else Unknown("underflow")

    def pop_mn(idx: int) -> str | None:
        m = mn[idx] if idx < len(mn) else Multiname(0, None)
        name = m.name
        if m.rt_name:
            nv = pop()
            name = nv if isinstance(nv, str) else None
        if m.rt_ns:
            pop()
        return name

    def prop(obj: object, name: str | None) -> object:
        if name is None:
            return Unknown("rt-name")
        if obj is THIS:
            if consts and name in consts:
                return consts[name]
            return Ref(("this", name))
        if isinstance(obj, Ref):
            if obj.path == ("global",):
                return Ref(("class", name)) if name[:1].isupper() else Ref(("this", name))
            return Ref((*obj.path, name))
        if isinstance(obj, dict):
            return obj.get(name, UNDEF)
        return Unknown(f"prop:{name}")

    def record_call(recv: object, name: str | None, args: list[object]) -> object:
        nm = name or "?"
        if isinstance(recv, Ref) and recv.path == ("global",) and nm in _GLOBAL_FUNCS:
            a0 = args[0] if args else UNDEF
            if nm == "Boolean":
                return _to_bool(a0)
            if nm in ("Number",):
                return _norm_num(_to_num(a0))
            if nm in ("int", "uint"):
                return _to_i32(a0)
            if nm == "isNaN":
                return math.isnan(_to_num(a0))
            return _str(a0)
        if recv is THIS or (isinstance(recv, Ref) and recv.path == ("global",)):
            path: tuple[str, ...] = ("this",)
        elif isinstance(recv, Ref):
            path = recv.path
        else:
            path = ("?",)
        tr.calls.append(
            {"receiver": ".".join(path), "method": nm, "args": [_plain(a) for a in args]}
        )
        return Ref((*path, f"{nm}()"))

    while p < len(code):
        tr.steps += 1
        if tr.steps > MAX_STEPS:
            tr.unsupported.append({"kind": "step_limit", "pc": p})
            break
        if len(stack) > MAX_STACK:
            tr.unsupported.append({"kind": "stack_limit", "pc": p})
            break
        pc0 = p
        op = code[p]
        p += 1
        try:
            if op in (0x02, 0x09, 0x82, 0x78, 0xF3):  # nop/label/coerce_a/checkfilter/timestamp
                pass
            elif op == 0x03:  # throw
                break
            elif op == 0x08:  # kill
                r, p = _u30(code, p)
                locals_.pop(r, None)
            elif op == 0x10:  # jump
                off = _s24(code, p)
                p += 3 + off
            elif op in (0x11, 0x12):  # iftrue / iffalse
                off = _s24(code, p)
                p += 3
                v = pop()
                b = _to_bool(v)
                if (op == 0x11 and b) or (op == 0x12 and not b):
                    p += off
            elif op in _COND_OPS:
                off = _s24(code, p)
                p += 3
                b2 = pop()
                a2 = pop()
                if _eval_cond(_COND_OPS[op], a2, b2):
                    p += off
            elif op == 0x1B:  # lookupswitch
                base = pc0
                default = _s24(code, p)
                p += 3
                cnt, p = _u30(code, p)
                offs = [_s24(code, p + 3 * i) for i in range(cnt + 1)]
                idx = pop()
                i = _to_i32(idx)
                if isinstance(idx, (Ref, Unknown)):
                    raise Unfoldable("switch")
                p = base + (offs[i] if 0 <= i <= cnt else default)
            elif op == 0x1C or op == 0x30:  # pushwith / pushscope
                scope.append(pop())
            elif op == 0x1D:
                if scope:
                    scope.pop()
            elif op == 0x20:
                stack.append(None)
            elif op == 0x21:
                stack.append(UNDEF)
            elif op == 0x24:
                v = code[p]
                p += 1
                stack.append(v - 256 if v >= 128 else v)
            elif op == 0x25:
                v, p = _u30(code, p)
                v &= 0xFFFF  # avmplus: (int16_t)U30
                stack.append(v - 0x10000 if v & 0x8000 else v)
            elif op == 0x26:
                stack.append(True)
            elif op == 0x27:
                stack.append(False)
            elif op == 0x28:
                stack.append(math.nan)
            elif op == 0x29:
                pop()
            elif op == 0x2A:
                stack.append(stack[-1] if stack else Unknown("dup"))
            elif op == 0x2B:
                b, a = pop(), pop()
                stack.extend([b, a])
            elif op == 0x2C:
                i, p = _u30(code, p)
                stack.append(abc.strings[i])
            elif op == 0x2D:
                i, p = _u30(code, p)
                stack.append(abc.ints[i])
            elif op == 0x2E:
                i, p = _u30(code, p)
                stack.append(abc.uints[i])
            elif op == 0x2F:
                i, p = _u30(code, p)
                stack.append(_norm_num(abc.doubles[i]))
            elif op == 0x31:
                _, p = _u30(code, p)
                stack.append(Unknown("ns"))
            elif op == 0x40:
                _, p = _u30(code, p)
                stack.append(Unknown("function"))
            elif op in (0x41, 0x42):  # call / construct
                argc, p = _u30(code, p)
                for _ in range(argc):
                    pop()
                pop()
                if op == 0x41:
                    pop()
                stack.append(Unknown("call"))
            elif op in (0x43, 0x44):
                _, p = _u30(code, p)
                argc, p = _u30(code, p)
                for _ in range(argc):
                    pop()
                pop()
                stack.append(Unknown("callmethod"))
            elif op in (0x45, 0x46, 0x4C, 0x4E, 0x4F, 0x4A):
                mi, p = _u30(code, p)
                argc, p = _u30(code, p)
                args = [pop() for _ in range(argc)][::-1]
                name = pop_mn(mi)
                recv = pop()
                if op == 0x4A:
                    stack.append(Unknown(f"new:{name}"))
                elif op in (0x45, 0x4E):
                    if op == 0x45:
                        stack.append(Unknown("super"))
                else:
                    res = record_call(recv, name, args)
                    if op != 0x4F:
                        stack.append(res)
            elif op in (0x47, 0x48):  # return
                break
            elif op == 0x49:  # constructsuper
                argc, p = _u30(code, p)
                for _ in range(argc + 1):
                    pop()
            elif op == 0x55:  # newobject
                argc, p = _u30(code, p)
                pairs = [(pop(), pop()) for _ in range(argc)][::-1]
                obj: dict[str, object] = {}
                for v, k in pairs:
                    obj[_str(k)] = v
                stack.append(obj)
            elif op == 0x56:
                argc, p = _u30(code, p)
                stack.append([pop() for _ in range(argc)][::-1])
            elif op in (0x57, 0x58):
                if op == 0x58:
                    _, p = _u30(code, p)
                    pop()
                stack.append(Unknown("activation/class"))
            elif op in (0x5D, 0x5E):  # findpropstrict / findproperty
                mi, p = _u30(code, p)
                name = pop_mn(mi)
                if name and name.startswith("$"):
                    stack.append(THIS)
                else:
                    stack.append(Ref(("global",)))
            elif op == 0x60:  # getlex
                mi, p = _u30(code, p)
                name = mn[mi].name or "?"
                stack.append(Ref(("class", name)))
            elif op in (0x61, 0x68):  # setproperty / initproperty
                mi, p = _u30(code, p)
                val = pop()
                name = pop_mn(mi)
                obj = pop()
                if isinstance(obj, dict) and name is not None:
                    obj[name] = val
                else:
                    path = obj.path if isinstance(obj, Ref) else ("this",) if obj is THIS else ("?",)
                    tr.calls.append(
                        {
                            "receiver": ".".join(path),
                            "method": f"set:{name}",
                            "args": [_plain(val)],
                        }
                    )
            elif op == 0x62:
                r, p = _u30(code, p)
                stack.append(locals_.get(r, UNDEF))
            elif op == 0x63:
                r, p = _u30(code, p)
                locals_[r] = pop()
            elif op == 0x64:
                stack.append(Ref(("global",)))
            elif op == 0x65:
                i = code[p]
                p += 1
                stack.append(scope[i] if i < len(scope) else THIS)
            elif op == 0x66:  # getproperty
                mi, p = _u30(code, p)
                name = pop_mn(mi)
                obj = pop()
                stack.append(prop(obj, name))
            elif op == 0x6A:
                mi, p = _u30(code, p)
                pop_mn(mi)
                pop()
                stack.append(True)
            elif op in (0x6C, 0x6D):
                _, p = _u30(code, p)
                if op == 0x6D:
                    pop()
                pop()
                if op == 0x6C:
                    stack.append(Unknown("slot"))
            elif op in (0x70, 0x85):
                stack.append(_str(pop()) if not isinstance(stack[-1], (Ref, Unknown)) else pop())
            elif op in (0x73, 0x74):
                v = pop()
                stack.append(v if isinstance(v, (Ref, Unknown)) else _to_i32(v))
            elif op == 0x75:
                v = pop()
                stack.append(v if isinstance(v, (Ref, Unknown)) else _norm_num(_to_num(v)))
            elif op in (0x83, 0x88):  # coerce_i / coerce_u
                v = pop()
                stack.append(v if isinstance(v, (Ref, Unknown)) else _to_i32(v))
            elif op == 0x84:  # coerce_d
                v = pop()
                stack.append(v if isinstance(v, (Ref, Unknown)) else _norm_num(_to_num(v)))
            elif op == 0x89:  # coerce_o
                pass
            elif op in (0x76, 0x81):  # convert_b / coerce_b
                v = pop()
                stack.append(v if isinstance(v, (Ref, Unknown)) else _to_bool(v))
            elif op in (0x80, 0x86):  # coerce / astype
                _, p = _u30(code, p)
            elif op == 0x87:
                pop()
            elif op in (0x90, 0xC4):
                v = pop()
                stack.append(_norm_num(-_to_num(v)) if op == 0x90 else _to_i32(-_to_num(v)))
            elif op in (0x91, 0x93, 0xC0, 0xC1):
                v = _to_num(pop())
                d = 1 if op in (0x91, 0xC0) else -1
                stack.append(_to_i32(v + d) if op in (0xC0, 0xC1) else _norm_num(v + d))
            elif op in (0x92, 0x94, 0xC2, 0xC3):  # inclocal / declocal
                r, p = _u30(code, p)
                d = 1 if op in (0x92, 0xC2) else -1
                locals_[r] = _norm_num(_to_num(locals_.get(r, UNDEF)) + d)
            elif op == 0x95:
                stack.append(_typeof(pop()))
            elif op == 0x96:
                stack.append(not _to_bool(pop()))
            elif op == 0x97:
                stack.append(_to_i32(~_to_i32(pop())))
            elif 0xA0 <= op <= 0xAA or op in (0xC5, 0xC6, 0xC7):
                b, a = pop(), pop()
                stack.append(_binop(op, a, b))
            elif op == 0xAB:
                b, a = pop(), pop()
                stack.append(_loose_eq(a, b))
            elif op == 0xAC:
                b, a = pop(), pop()
                stack.append(_strict_eq(a, b))
            elif op in (0xAD, 0xAE, 0xAF, 0xB0):
                b, a = pop(), pop()
                kind = {0xAD: "lt", 0xAE: "le", 0xAF: "gt", 0xB0: "ge"}[op]
                stack.append(_eval_cond(kind, a, b))
            elif op in (0xB1, 0xB3, 0xB4):
                pop()
                pop()
                stack.append(Unknown("instanceof"))
            elif op == 0xB2:
                _, p = _u30(code, p)
                pop()
                stack.append(Unknown("istype"))
            elif 0xD0 <= op <= 0xD3:
                stack.append(locals_.get(op - 0xD0, UNDEF))
            elif 0xD4 <= op <= 0xD7:
                locals_[op - 0xD4] = pop()
            elif op == 0xEF:
                p += 1
                _, p = _u30(code, p)
                p += 1
                _, p = _u30(code, p)
            elif op in (0xF0, 0xF1):
                _, p = _u30(code, p)
            else:
                tr.unsupported.append({"kind": "opcode", "op": op, "pc": pc0})
                break
        except Unfoldable as e:
            tr.unsupported.append({"kind": "unsupported_conditional", "pc": pc0, "detail": str(e)})
            break
        except (IndexError, ValueError) as e:
            tr.unsupported.append({"kind": "decode_error", "pc": pc0, "detail": str(e)})
            break
    return tr


# --------------------------------------------------------------------------- assist-level API


def load_classes(swf_path: pathlib.Path) -> dict[str, tuple[AbcFile, AbcClass]]:
    out: dict[str, tuple[AbcFile, AbcClass]] = {}
    for blk in iter_doabc(swf_path):
        abc = parse_abc(blk)
        for c in abc.classes:
            out[c.name] = (abc, c)
    return out


def frame_script_methods(abc: AbcFile, cls: AbcClass) -> dict[int, str]:
    """Return 1-based frame -> method name from the constructor's `addFrameScript` call."""
    tr = run_method(abc, cls.iinit)
    frames: dict[int, str] = {}
    for c in tr.calls:
        if c["method"] != "addFrameScript":
            continue
        args = c["args"]
        for i in range(0, len(args) - 1, 2):
            f0, fn = args[i], args[i + 1]
            if isinstance(f0, int) and isinstance(fn, dict) and "$ref" in fn:
                frames[f0 + 1] = fn["$ref"].split(".")[-1]
    return frames


def analyze_main_class(swf_path: pathlib.Path, class_name: str) -> dict:
    """Decode an assist root class: frame scripts, defineAction calls and per-frame calls."""
    classes = load_classes(swf_path)
    if class_name not in classes:
        raise KeyError(f"{swf_path}: class {class_name} not found")
    abc, cls = classes[class_name]
    fmap = frame_script_methods(abc, cls)
    frames: dict[int, dict] = {}
    for f1, mname in sorted(fmap.items()):
        midx = cls.methods.get(mname)
        if midx is None:
            frames[f1] = {"method": mname, "calls": [], "unsupported": [{"kind": "missing_method"}]}
            continue
        tr = run_method(abc, midx, cls.consts)
        frames[f1] = {"method": mname, "calls": tr.calls, "unsupported": tr.unsupported}
    helpers: dict[str, dict] = {}
    for mname, midx in sorted(cls.methods.items()):
        if mname in fmap.values():
            continue
        tr = run_method(abc, midx, cls.consts)
        helpers[mname] = {"calls": tr.calls, "unsupported": tr.unsupported}
    return {"class": class_name, "frames": frames, "helpers": helpers}


if __name__ == "__main__":
    import json

    res = analyze_main_class(pathlib.Path(sys.argv[1]), sys.argv[2] if len(sys.argv) > 2 else "main_mc")
    print(json.dumps(res, ensure_ascii=False, indent=1))
