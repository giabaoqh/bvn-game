"""SWF binary timeline, display list, matrix, and bounds decoder."""

from __future__ import annotations

import dataclasses
import pathlib
import struct
import zlib
from typing import Iterable

TWIPS_PER_PIXEL = 20.0


class BitReader:
    """MSB-first bit reader for SWF RECT, MATRIX, and CXFORM records."""

    def __init__(self, data: bytes, offset: int = 0) -> None:
        self.data = data
        self.byte_pos = offset
        self.bit_pos = 0

    def align(self) -> None:
        if self.bit_pos != 0:
            self.byte_pos += 1
            self.bit_pos = 0

    def read_bits(self, n: int) -> int:
        if n == 0:
            return 0
        val = 0
        for _ in range(n):
            if self.byte_pos >= len(self.data):
                raise EOFError("Unexpected end of SWF bitstream")
            bit = (self.data[self.byte_pos] >> (7 - self.bit_pos)) & 1
            val = (val << 1) | bit
            self.bit_pos += 1
            if self.bit_pos == 8:
                self.bit_pos = 0
                self.byte_pos += 1
        return val

    def read_sb(self, n: int) -> int:
        if n == 0:
            return 0
        val = self.read_bits(n)
        if val & (1 << (n - 1)):
            val -= 1 << n
        return val

    def read_fb(self, n: int) -> float:
        return self.read_sb(n) / 65536.0


@dataclasses.dataclass(frozen=True)
class Rect:
    """Axis-aligned rectangle in pixels."""

    xmin: float
    ymin: float
    xmax: float
    ymax: float

    @property
    def width(self) -> float:
        return max(0.0, self.xmax - self.xmin)

    @property
    def height(self) -> float:
        return max(0.0, self.ymax - self.ymin)

    def union(self, other: Rect) -> Rect:
        return Rect(
            min(self.xmin, other.xmin),
            min(self.ymin, other.ymin),
            max(self.xmax, other.xmax),
            max(self.ymax, other.ymax),
        )

    def to_int_bounds(self) -> dict[str, int]:
        return {
            "x": round(self.xmin),
            "y": round(self.ymin),
            "w": round(self.xmax) - round(self.xmin),
            "h": round(self.ymax) - round(self.ymin),
        }


@dataclasses.dataclass(frozen=True)
class Matrix2D:
    """2D affine transformation matrix in pixel coordinates.

    Maps (x, y) -> (a*x + c*y + tx, b*x + d*y + ty).
    """

    a: float = 1.0
    b: float = 0.0
    c: float = 0.0
    d: float = 1.0
    tx: float = 0.0
    ty: float = 0.0

    @staticmethod
    def identity() -> Matrix2D:
        return Matrix2D()

    def compose(self, child: Matrix2D) -> Matrix2D:
        return Matrix2D(
            a=self.a * child.a + self.c * child.b,
            b=self.b * child.a + self.d * child.b,
            c=self.a * child.c + self.c * child.d,
            d=self.b * child.c + self.d * child.d,
            tx=self.a * child.tx + self.c * child.ty + self.tx,
            ty=self.b * child.tx + self.d * child.ty + self.ty,
        )

    def transform_point(self, x: float, y: float) -> tuple[float, float]:
        return (self.a * x + self.c * y + self.tx, self.b * x + self.d * y + self.ty)

    def transform_rect(self, rect: Rect) -> Rect:
        pts = [
            self.transform_point(rect.xmin, rect.ymin),
            self.transform_point(rect.xmax, rect.ymin),
            self.transform_point(rect.xmin, rect.ymax),
            self.transform_point(rect.xmax, rect.ymax),
        ]
        xs = [p[0] for p in pts]
        ys = [p[1] for p in pts]
        return Rect(min(xs), min(ys), max(xs), max(ys))


@dataclasses.dataclass(frozen=True)
class ColorTransform:
    """SWF CXFORM / CXFORMWITHALPHA multipliers and offsets."""

    r_mult: float = 1.0
    g_mult: float = 1.0
    b_mult: float = 1.0
    a_mult: float = 1.0
    r_add: int = 0
    g_add: int = 0
    b_add: int = 0
    a_add: int = 0

    def is_invisible(self) -> bool:
        return self.a_mult <= 0.0 and self.a_add <= 0


@dataclasses.dataclass(frozen=True)
class DisplayEntry:
    """Single entry on a frame's display list."""

    depth: int
    character_id: int
    matrix: Matrix2D = dataclasses.field(default_factory=Matrix2D.identity)
    color_transform: ColorTransform = dataclasses.field(default_factory=ColorTransform)
    name: str | None = None
    visible: bool = True
    clip_depth: int = 0


@dataclasses.dataclass
class SpriteTimeline:
    """Decoded DefineSprite timeline with inherited frame display lists."""

    sprite_id: int
    frame_count: int
    frames: list[dict[int, DisplayEntry]]
    labels: dict[int, str]  # 1-based frame -> label


def read_rect(reader: BitReader) -> Rect:
    reader.align()
    nbits = reader.read_bits(5)
    xmin = reader.read_sb(nbits) / TWIPS_PER_PIXEL
    xmax = reader.read_sb(nbits) / TWIPS_PER_PIXEL
    ymin = reader.read_sb(nbits) / TWIPS_PER_PIXEL
    ymax = reader.read_sb(nbits) / TWIPS_PER_PIXEL
    reader.align()
    return Rect(xmin, ymin, xmax, ymax)


def read_matrix(reader: BitReader) -> Matrix2D:
    reader.align()
    a = 1.0
    d = 1.0
    b = 0.0
    c = 0.0
    if reader.read_bits(1):  # HasScale
        nbits = reader.read_bits(5)
        a = reader.read_fb(nbits)
        d = reader.read_fb(nbits)
    if reader.read_bits(1):  # HasRotate
        nbits = reader.read_bits(5)
        b = reader.read_fb(nbits)
        c = reader.read_fb(nbits)
    nbits = reader.read_bits(5)
    tx = reader.read_sb(nbits) / TWIPS_PER_PIXEL
    ty = reader.read_sb(nbits) / TWIPS_PER_PIXEL
    reader.align()
    return Matrix2D(a=a, b=b, c=c, d=d, tx=tx, ty=ty)


def read_cxform(reader: BitReader, with_alpha: bool = True) -> ColorTransform:
    reader.align()
    has_add = bool(reader.read_bits(1))
    has_mult = bool(reader.read_bits(1))
    nbits = reader.read_bits(4)
    r_m = g_m = b_m = a_m = 1.0
    r_a = g_a = b_a = a_a = 0
    if has_mult:
        r_m = reader.read_sb(nbits) / 256.0
        g_m = reader.read_sb(nbits) / 256.0
        b_m = reader.read_sb(nbits) / 256.0
        if with_alpha:
            a_m = reader.read_sb(nbits) / 256.0
    if has_add:
        r_a = reader.read_sb(nbits)
        g_a = reader.read_sb(nbits)
        b_a = reader.read_sb(nbits)
        if with_alpha:
            a_a = reader.read_sb(nbits)
    reader.align()
    return ColorTransform(r_m, g_m, b_m, a_m, r_a, g_a, b_a, a_a)


def read_cstr(data: bytes, pos: int) -> tuple[str, int]:
    end = data.find(b"\x00", pos)
    if end == -1:
        return data[pos:].decode("utf-8", "replace"), len(data)
    return data[pos:end].decode("utf-8", "replace"), end + 1


def iter_tags(body: bytes, start: int = 0) -> Iterable[tuple[int, bytes]]:
    pos = start
    while pos + 2 <= len(body):
        header = struct.unpack_from("<H", body, pos)[0]
        pos += 2
        tag_type = header >> 6
        length = header & 63
        if length == 63:
            if pos + 4 > len(body):
                break
            length = struct.unpack_from("<I", body, pos)[0]
            pos += 4
        if pos + length > len(body):
            break
        yield tag_type, body[pos : pos + length]
        pos += length
        if tag_type == 0:
            break


def _parse_place_object2_or_3(
    tag_type: int, data: bytes, display_list: dict[int, DisplayEntry]
) -> None:
    flags1 = data[0]
    pos = 1
    flags2 = 0
    if tag_type == 70:  # PlaceObject3
        flags2 = data[1]
        pos = 2

    depth = struct.unpack_from("<H", data, pos)[0]
    pos += 2

    has_move = bool(flags1 & 0x01)
    has_char = bool(flags1 & 0x02)
    has_matrix = bool(flags1 & 0x04)
    has_cxform = bool(flags1 & 0x08)
    has_ratio = bool(flags1 & 0x10)
    has_name = bool(flags1 & 0x20)
    has_clip_depth = bool(flags1 & 0x40)
    # PlaceObject3 flags2
    has_class_name = bool(flags2 & 0x08) or (bool(flags2 & 0x10) and has_char)
    has_filter_list = bool(flags2 & 0x01)
    has_blend_mode = bool(flags2 & 0x02)
    has_cache_as_bitmap = bool(flags2 & 0x04)
    has_visible = bool(flags2 & 0x20)

    if tag_type == 70 and has_class_name:
        _, pos = read_cstr(data, pos)

    prev = display_list.get(depth)
    if has_char:
        char_id = struct.unpack_from("<H", data, pos)[0]
        pos += 2
    elif has_move and prev is not None:
        char_id = prev.character_id
    else:
        return

    matrix = prev.matrix if (has_move and prev is not None) else Matrix2D.identity()
    if has_matrix:
        reader = BitReader(data, pos)
        matrix = read_matrix(reader)
        pos = reader.byte_pos

    cxform = (
        prev.color_transform if (has_move and prev is not None) else ColorTransform()
    )
    if has_cxform:
        reader = BitReader(data, pos)
        cxform = read_cxform(reader, with_alpha=True)
        pos = reader.byte_pos

    if has_ratio:
        pos += 2

    name = prev.name if (has_move and prev is not None) else None
    if has_name:
        name, pos = read_cstr(data, pos)

    clip_depth = prev.clip_depth if (has_move and prev is not None) else 0
    if has_clip_depth:
        clip_depth = struct.unpack_from("<H", data, pos)[0]
        pos += 2

    # Skip optional PlaceObject3 fields up to Visible
    if tag_type == 70:
        if has_filter_list and pos < len(data):
            # Best-effort skip: if visible flag isn't set we don't even need the tail.
            # If visible is set, we'd need exact filter byte lengths; handle common case safely.
            pass
        if has_blend_mode and not has_filter_list and pos < len(data):
            pos += 1
        if has_cache_as_bitmap and not has_filter_list and pos < len(data):
            pos += 1

    visible = prev.visible if (has_move and prev is not None) else True
    if tag_type == 70 and has_visible and not has_filter_list and pos < len(data):
        visible = bool(data[pos])

    display_list[depth] = DisplayEntry(
        depth=depth,
        character_id=char_id,
        matrix=matrix,
        color_transform=cxform,
        name=name,
        visible=visible,
        clip_depth=clip_depth,
    )


def _decode_timeline(
    tags: Iterable[tuple[int, bytes]],
    sprite_id: int,
    declared_frame_count: int,
) -> SpriteTimeline:
    display_list: dict[int, DisplayEntry] = {}
    frames: list[dict[int, DisplayEntry]] = []
    labels: dict[int, str] = {}
    cur_frame = 1

    for tag_type, data in tags:
        if tag_type == 4:  # PlaceObject
            char_id, depth = struct.unpack_from("<HH", data, 0)
            reader = BitReader(data, 4)
            matrix = read_matrix(reader)
            display_list[depth] = DisplayEntry(
                depth=depth, character_id=char_id, matrix=matrix
            )
        elif tag_type in (26, 70):  # PlaceObject2 / PlaceObject3
            _parse_place_object2_or_3(tag_type, data, display_list)
        elif tag_type == 5:  # RemoveObject
            _, depth = struct.unpack_from("<HH", data, 0)
            display_list.pop(depth, None)
        elif tag_type == 28:  # RemoveObject2
            depth = struct.unpack_from("<H", data, 0)[0]
            display_list.pop(depth, None)
        elif tag_type == 43:  # FrameLabel
            lbl, _ = read_cstr(data, 0)
            labels[cur_frame] = lbl
        elif tag_type == 1:  # ShowFrame
            frames.append(dict(display_list))
            cur_frame += 1
        elif tag_type == 0:
            break

    return SpriteTimeline(
        sprite_id=sprite_id,
        frame_count=max(declared_frame_count, len(frames)),
        frames=frames,
        labels=labels,
    )


@dataclasses.dataclass
class SwfDocument:
    """Decoded SWF document containing shapes, sprites, symbols, and root timeline."""

    fps: float
    stage_bounds: Rect
    shape_bounds: dict[int, Rect]
    sprites: dict[int, SpriteTimeline]
    symbols: dict[int, str]
    root: SpriteTimeline

    @classmethod
    def from_bytes(cls, raw: bytes) -> SwfDocument:
        sig = raw[:3]
        if sig not in (b"FWS", b"CWS"):
            raise ValueError(f"Unsupported SWF signature: {sig!r}")
        body = zlib.decompress(raw[8:]) if sig == b"CWS" else raw[8:]
        reader = BitReader(body, 0)
        stage_bounds = read_rect(reader)
        pos = reader.byte_pos
        fr_raw, frame_count = struct.unpack_from("<HH", body, pos)
        fps = fr_raw / 256.0
        pos += 4

        shape_bounds: dict[int, Rect] = {}
        sprites: dict[int, SpriteTimeline] = {}
        symbols: dict[int, str] = {}
        root_tags: list[tuple[int, bytes]] = []

        for tag_type, data in iter_tags(body, pos):
            if tag_type in (2, 22, 32, 83, 11, 33, 37, 46, 84):
                # DefineShape1-4, DefineText1-2, DefineEditText, DefineMorphShape1-2
                if len(data) >= 3:
                    cid = struct.unpack_from("<H", data, 0)[0]
                    shape_bounds[cid] = read_rect(BitReader(data, 2))
            elif tag_type == 39:  # DefineSprite
                sp_id, sp_fc = struct.unpack_from("<HH", data, 0)
                sprites[sp_id] = _decode_timeline(iter_tags(data, 4), sp_id, sp_fc)
            elif tag_type == 76:  # SymbolClass
                cnt = struct.unpack_from("<H", data, 0)[0]
                q = 2
                for _ in range(cnt):
                    if q + 2 > len(data):
                        break
                    cid = struct.unpack_from("<H", data, q)[0]
                    q += 2
                    sym, q = read_cstr(data, q)
                    symbols[cid] = sym
            elif tag_type in (1, 4, 5, 26, 28, 43, 70, 0):
                root_tags.append((tag_type, data))

        root = _decode_timeline(root_tags, 0, frame_count)
        return cls(
            fps=fps,
            stage_bounds=stage_bounds,
            shape_bounds=shape_bounds,
            sprites=sprites,
            symbols=symbols,
            root=root,
        )

    @classmethod
    def from_file(cls, path: pathlib.Path) -> SwfDocument:
        return cls.from_bytes(path.read_bytes())

    def collect_frame_instances(
        self,
        sprite_id: int,
        frame_index_0: int,
        parent_matrix: Matrix2D | None = None,
        parent_visible: bool = True,
        path_prefix: str = "",
    ) -> list[dict]:
        """Recursively flatten display list instances for a sprite frame."""
        mat = parent_matrix or Matrix2D.identity()
        sprite = self.root if sprite_id == 0 else self.sprites.get(sprite_id)
        if sprite is None or not sprite.frames:
            return []
        f_idx = frame_index_0 % len(sprite.frames)
        frame = sprite.frames[f_idx]
        results: list[dict] = []

        for depth in sorted(frame):
            entry = frame[depth]
            world_mat = mat.compose(entry.matrix)
            is_vis = (
                parent_visible
                and entry.visible
                and not entry.color_transform.is_invisible()
            )
            inst_path = (
                f"{path_prefix}.{entry.name}"
                if (path_prefix and entry.name)
                else (entry.name or path_prefix)
            )

            if entry.character_id in self.shape_bounds:
                bounds = world_mat.transform_rect(self.shape_bounds[entry.character_id])
                results.append(
                    {
                        "character_id": entry.character_id,
                        "depth": depth,
                        "name": entry.name,
                        "path": inst_path,
                        "visible": is_vis,
                        "bounds": bounds,
                        "matrix": world_mat,
                    }
                )
            elif entry.character_id in self.sprites:
                child_sprite = self.sprites[entry.character_id]
                # Nested sprite starts at frame 0 unless advanced; compute local bounds
                child_items = self.collect_frame_instances(
                    entry.character_id,
                    0,
                    parent_matrix=world_mat,
                    parent_visible=is_vis,
                    path_prefix=inst_path,
                )
                if entry.name:
                    # Also record named MovieClip aggregate bounds (for bdmn, *atm, AImain)
                    vis_rects = [c["bounds"] for c in child_items]
                    if vis_rects:
                        agg = vis_rects[0]
                        for r in vis_rects[1:]:
                            agg = agg.union(r)
                        results.append(
                            {
                                "character_id": entry.character_id,
                                "depth": depth,
                                "name": entry.name,
                                "path": inst_path,
                                "visible": is_vis,
                                "is_named_clip": True,
                                "sprite_frames": child_sprite.frame_count,
                                "bounds": agg,
                                "matrix": world_mat,
                            }
                        )
                results.extend(child_items)
        return results
