"""Unit tests for Phase 4C Python extraction, atlases, nested timelines, and audio manifest."""

import json
import pathlib
import sys
import unittest

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import extract_animations
import extract_audio_manifest
import validate_native_assets

GENERATED_CHARS = pathlib.Path("generated/characters")
AUDIO_MANIFEST = pathlib.Path("generated/audio/manifest.json")


class Phase4CPythonTests(unittest.TestCase):
    def test_parse_fire_call_preserves_nested_json_args(self) -> None:
        args = extract_animations._parse_args_list(
            '"tzatm", {\n"x": {"start": 5, "add": 1, "max": 15},\n"hold": 60,\n"hits": 1\n}'
        )
        self.assertEqual(len(args), 2)
        self.assertEqual(args[0], "tzatm")
        parsed = json.loads(args[1])
        self.assertEqual(parsed["x"]["start"], 5)
        self.assertEqual(parsed["hold"], 60)
        self.assertEqual(parsed["hits"], 1)

    def test_ichigo_projectiles_and_bankai_melee_separation(self) -> None:
        ichigo_proj = json.loads((GENERATED_CHARS / "ichigo" / "projectiles.json").read_text())
        bankai_proj = json.loads((GENERATED_CHARS / "ichigo_bankai" / "projectiles.json").read_text())

        ids = [p["id"] for p in ichigo_proj["projectiles"]]
        self.assertEqual(ids, ["tzatm", "zh1atm", "bs1atm", "bsatm"])
        by_id = {p["id"]: p for p in ichigo_proj["projectiles"]}
        tz = by_id["tzatm"]
        bs = by_id["bsatm"]
        self.assertEqual(tz["sprite_id"], 1232)
        self.assertEqual(tz["total_frames"], 9)
        self.assertEqual(bs["sprite_id"], 1858)
        self.assertEqual(bs["total_frames"], 47)
        self.assertIsNotNone(tz["default_hit_area"])
        self.assertIsNotNone(bs["default_hit_area"])
        # Bankai uses 1-frame melee markers, not fire() projectiles
        self.assertEqual(bankai_proj["projectiles"], [])

    def test_nested_animations_and_atlases_exist(self) -> None:
        ichigo_nested = json.loads(
            (GENERATED_CHARS / "ichigo" / "nested_animations.json").read_text()
        )
        bankai_nested = json.loads(
            (GENERATED_CHARS / "ichigo_bankai" / "nested_animations.json").read_text()
        )
        self.assertEqual(len(ichigo_nested["children"]), 6)
        self.assertEqual(len(bankai_nested["children"]), 9)
        child77 = next(c for c in ichigo_nested["children"] if c["sprite_id"] == 77)
        self.assertEqual(child77["total_frames"], 12)
        self.assertTrue(child77["loop"])

    def test_audio_manifest_reports_present_and_missing_bgm(self) -> None:
        manifest = json.loads(AUDIO_MANIFEST.read_text())
        bgm_by_url = {b["url"]: b for b in manifest["bgm"]}
        self.assertIn("bgm/character/ichigo.mp3", bgm_by_url)
        self.assertTrue(bgm_by_url["bgm/character/ichigo.mp3"]["exists"])
        # Missing asset must remain flagged rather than silently omitted
        self.assertIn("bgm/naruto.mp3", manifest["missing_assets"]["bgm"])
        self.assertFalse(bgm_by_url["bgm/naruto.mp3"]["exists"])
        self.assertGreaterEqual(len(manifest["sfx"]), 3)
        self.assertIn("ichigo", manifest["characters"])
        self.assertIn("ichigo_bankai", manifest["characters"])

    def test_validate_all_native_assets_and_audio(self) -> None:
        for cid in ("ichigo", "ichigo_bankai"):
            errs = validate_native_assets.validate_character_dir(
                GENERATED_CHARS / cid, require_phase4c=True
            )
            self.assertEqual(errs, [], f"{cid} errors: {errs}")
        self.assertEqual(validate_native_assets.validate_audio_manifest(AUDIO_MANIFEST), [])


if __name__ == "__main__":
    unittest.main()
