"""Comprehensive unit tests for Phase 2 SWF timeline, atlas, and validation tools."""

import json
import pathlib
import struct
import sys
import tempfile
import unittest
from PIL import Image

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import build_atlas
import extract_animations
import swf_timeline
import validate_native_assets


def _make_rect_bits(xmin_tw: int, xmax_tw: int, ymin_tw: int, ymax_tw: int) -> bytes:
    nbits = 15
    vals = [xmin_tw, xmax_tw, ymin_tw, ymax_tw]
    bits = f"{nbits:05b}"
    for v in vals:
        if v < 0:
            v = (1 << nbits) + v
        bits += f"{v:0{nbits}b}"
    while len(bits) % 8 != 0:
        bits += "0"
    return bytes(int(bits[i : i + 8], 2) for i in range(0, len(bits), 8))


def _make_matrix_translate(tx_tw: int, ty_tw: int) -> bytes:
    nbits = 15
    bits = "00" + f"{nbits:05b}"  # HasScale=0, HasRotate=0
    for v in (tx_tw, ty_tw):
        if v < 0:
            v = (1 << nbits) + v
        bits += f"{v:0{nbits}b}"
    while len(bits) % 8 != 0:
        bits += "0"
    return bytes(int(bits[i : i + 8], 2) for i in range(0, len(bits), 8))


def _swf_tag(tag_type: int, payload: bytes) -> bytes:
    if len(payload) < 63:
        return struct.pack("<H", (tag_type << 6) | len(payload)) + payload
    return struct.pack("<HI", (tag_type << 6) | 63, len(payload)) + payload


class Phase2Tests(unittest.TestCase):
    def test_transformation_matrix_composition(self) -> None:
        parent = swf_timeline.Matrix2D(a=2.0, d=2.0, tx=10.0, ty=20.0)
        child = swf_timeline.Matrix2D(a=1.0, d=1.0, tx=5.0, ty=-3.0)
        composed = parent.compose(child)
        pt = composed.transform_point(1.0, 2.0)
        self.assertEqual(pt, (22.0, 18.0))

    def test_display_list_inheritance_and_nested_timeline(self) -> None:
        # Build a minimal valid FWS SWF with:
        # - DefineShape (id=1, 0..20px x 0..20px)
        # - DefineSprite (id=2, 1 frame) placing shape 1 at (10, 0)
        # - DefineSprite (id=3, 2 frames) placing sprite 2 at depth 1 on frame 1,
        #   moving it on frame 2 without re-specifying character_id (display list inheritance!)
        shape_payload = struct.pack("<H", 1) + _make_rect_bits(0, 400, 0, 400) + b"\x00"
        child_place = struct.pack("<BHH", 0x06, 1, 1) + _make_matrix_translate(200, 0)
        child_sprite = (
            struct.pack("<HH", 2, 1)
            + _swf_tag(26, child_place)
            + _swf_tag(1, b"")
            + _swf_tag(0, b"")
        )
        parent_p1 = struct.pack("<BHH", 0x06, 1, 2) + _make_matrix_translate(100, 40)
        parent_p2 = struct.pack("<BH", 0x05, 1) + _make_matrix_translate(300, 40)  # HasMove, no HasChar
        parent_sprite = (
            struct.pack("<HH", 3, 2)
            + _swf_tag(43, b"idle\x00")
            + _swf_tag(26, parent_p1)
            + _swf_tag(1, b"")
            + _swf_tag(26, parent_p2)
            + _swf_tag(1, b"")
            + _swf_tag(0, b"")
        )
        body = (
            _make_rect_bits(0, 1000, 0, 1000)
            + struct.pack("<HH", 30 << 8, 1)
            + _swf_tag(2, shape_payload)
            + _swf_tag(39, child_sprite)
            + _swf_tag(39, parent_sprite)
            + _swf_tag(1, b"")
            + _swf_tag(0, b"")
        )
        raw_swf = b"FWS\x0a" + struct.pack("<I", 8 + len(body)) + body
        doc = swf_timeline.SwfDocument.from_bytes(raw_swf)

        self.assertEqual(doc.sprites[3].labels, {1: "idle"})
        f1 = doc.collect_frame_instances(3, 0)
        f2 = doc.collect_frame_instances(3, 1)
        # Frame 1: parent tx=5, child tx=10 -> shape xmin = 15
        self.assertEqual(f1[0]["bounds"].xmin, 15.0)
        # Frame 2: inherited character_id=2, parent tx=15, child tx=10 -> shape xmin = 25
        self.assertEqual(f2[0]["bounds"].xmin, 25.0)

    def test_frame_label_mapping_and_loop_behavior(self) -> None:
        sp = swf_timeline.SpriteTimeline(
            sprite_id=99,
            frame_count=10,
            frames=[{} for _ in range(10)],
            labels={1: "站立", 6: "砍1"},
        )
        events = {
            5: [{"controller": "mc_ctrler", "method": "loop", "args": ["站立"]}],
            10: [{"controller": "mc_ctrler", "method": "idle", "args": []}],
        }
        clips = extract_animations.build_animation_clips(sp, events)
        self.assertEqual(clips[0]["loop_behavior"], "loop")
        self.assertEqual(clips[0]["loop_target"], "站立")
        self.assertEqual(clips[1]["loop_behavior"], "end_to_idle")

    def test_pivot_preservation_dedup_bounds_determinism(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = pathlib.Path(tmp)
            raw_dir = tmp_path / "raw"
            char_dir = tmp_path / "char"
            raw_dir.mkdir()
            char_dir.mkdir()

            # Create 2 identical 100x100 canvases with a 10x12 red block at (30, 40)
            for idx in (1, 2):
                im = Image.new("RGBA", (100, 100), (0, 0, 0, 0))
                for x in range(30, 40):
                    for y in range(40, 52):
                        im.putpixel((x, y), (255, 0, 0, 255))
                im.save(raw_dir / f"{idx}.png")

            (char_dir / "character.json").write_text(
                json.dumps({"id": "test_char", "timeline_frames": 2}), encoding="utf-8"
            )
            (char_dir / "animations.json").write_text(
                json.dumps(
                    {
                        "character_id": "test_char",
                        "frame_visual_bounds": {
                            "1": {"x": -5, "y": -10, "w": 10, "h": 12},
                            "2": {"x": -5, "y": -10, "w": 10, "h": 12},
                        },
                        "clips": [{"label": "idle", "frames": [1, 2]}],
                    }
                ),
                encoding="utf-8",
            )
            (char_dir / "collision.json").write_text(
                json.dumps({"character_id": "test_char", "frames": {}}), encoding="utf-8"
            )

            r1 = build_atlas.build_character_atlas(char_dir, raw_dir, max_size=64, padding=2)
            atlas1 = (char_dir / "atlas.json").read_text(encoding="utf-8")
            r2 = build_atlas.build_character_atlas(char_dir, raw_dir, max_size=64, padding=2)
            atlas2 = (char_dir / "atlas.json").read_text(encoding="utf-8")

            self.assertEqual(r1["unique_sprites"], 1)
            self.assertEqual(r1["deduplicated_frames"], 1)
            self.assertEqual(r1, r2)
            self.assertEqual(atlas1, atlas2)

            atlas_obj = json.loads(atlas1)
            self.assertEqual(atlas_obj["frames"]["1"]["pivot_x"], 5)
            self.assertEqual(atlas_obj["frames"]["1"]["pivot_y"], 10)
            self.assertEqual(validate_native_assets.validate_character_dir(char_dir), [])

    def test_missing_resources_and_unsupported_swf(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            errs = validate_native_assets.validate_character_dir(pathlib.Path(tmp))
            self.assertTrue(len(errs) > 0)
        with self.assertRaises(ValueError):
            swf_timeline.SwfDocument.from_bytes(b"BAD\x00\x00\x00\x00\x00")


if __name__ == "__main__":
    unittest.main()
