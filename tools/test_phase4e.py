"""Phase 4E Python asset pipeline tests: extracted UI bitmaps, fonts, and menu/announcer SFX."""

from __future__ import annotations

import json
import pathlib
import sys
import unittest

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import build_pipeline
import validate_native_assets


class Phase4EPythonTests(unittest.TestCase):
    def test_ui_manifest_textures_font_and_mp3_sfx(self) -> None:
        ui_dir = pathlib.Path("generated/ui")
        manifest_path = ui_dir / "manifest.json"
        self.assertTrue(manifest_path.is_file(), "generated/ui/manifest.json missing")
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        self.assertEqual(manifest.get("version"), 1)

        errors = validate_native_assets.validate_ui_dir(ui_dir)
        self.assertEqual(errors, [], f"UI asset validation errors: {errors}")

        textures = manifest.get("textures", {})
        for expected in (
            "title_bg",
            "title_logo_gold",
            "select_bg",
            "select_cursor_p1",
            "select_cursor_p2",
            "loading_bg",
            "loading_bar",
            "hud_hp_frame",
            "hud_hp_fill_green",
        ):
            self.assertIn(expected, textures)
            self.assertTrue(pathlib.Path(textures[expected]["path"]).is_file())

        sounds = manifest.get("sounds", {})
        for sym in ("snd_menu1", "snd_menu2", "snd_menu5", "snd_ko", "snd_gameover"):
            self.assertIn(sym, sounds)
            p = pathlib.Path(sounds[sym])
            self.assertTrue(p.is_file())
            raw = p.read_bytes()
            self.assertGreater(len(raw), 500)
            # SWF MP3 frames start with MPEG sync 0xFF 0xE0..0xFF
            self.assertEqual(raw[0], 0xFF)
            self.assertGreaterEqual(raw[1] & 0xE0, 0xE0)

        font_meta = json.loads(pathlib.Path(manifest["font_json"]).read_text(encoding="utf-8"))
        self.assertGreaterEqual(font_meta.get("glyph_count", 0), 80)

    def test_incremental_pipeline_skips_ui_when_unchanged(self) -> None:
        summary = build_pipeline.run_pipeline(workers=2, force=False)
        self.assertEqual(summary["failures"], [])
        self.assertIn("ui:assets", summary["skipped"])


if __name__ == "__main__":
    unittest.main()
