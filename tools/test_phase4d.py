"""Unit and integration tests for Phase 4D character expansion, stages, assists, and batch pipeline."""

import json
import pathlib
import sys
import tempfile
import unittest

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import build_pipeline
import validate_native_assets

GENERATED = pathlib.Path("generated")


class Phase4DPythonTests(unittest.TestCase):
    def test_five_character_bundles_and_transformation_links(self) -> None:
        chars = GENERATED / "characters"
        expected = {
            "ichigo": (1541, 1172, 38, 0, "ichigo_bankai"),
            "ichigo_bankai": (499, 1112, 44, 0, "ichigo_vizored"),
            "ichigo_vizored": (993, 1129, 40, 0, None),
            "naruto": (1732, 1444, 46, 1, "naruto_oneTail"),
            "naruto_oneTail": (1065, 1165, 43, 1, "naruto_fourTail"),
        }
        for cid, (sid, frames, clips_cnt, def_type, next_tid) in expected.items():
            cdir = chars / cid
            self.assertEqual(
                validate_native_assets.validate_character_dir(cdir, require_phase4c=True),
                [],
                f"{cid} validation failed",
            )
            ch = json.loads((cdir / "character.json").read_text(encoding="utf-8"))
            an = json.loads((cdir / "animations.json").read_text(encoding="utf-8"))
            self.assertEqual(ch["sprite_id"], sid)
            self.assertEqual(ch["timeline_frames"], frames)
            self.assertEqual(len(an["clips"]), clips_cnt)
            self.assertEqual(ch["defense_type"], def_type)
            self.assertEqual(len(ch["gameplay_fingerprint_sha256"]), 64)
            targets = [t.get("target_character_id") for t in ch.get("transformations", [])]
            if next_tid is None:
                self.assertEqual(targets, [])
            else:
                self.assertIn(next_tid, targets)

    def test_naruto_projectiles_timeout_and_attackers(self) -> None:
        pr = json.loads(
            (GENERATED / "characters" / "naruto" / "projectiles.json").read_text(encoding="utf-8")
        )
        by_proj = {p["id"]: p for p in pr["projectiles"]}
        self.assertEqual(sorted(by_proj.keys()), ["zh1atm", "zh2atm"])
        self.assertEqual(by_proj["zh2atm"]["timeout_label_frame"], 9)

        by_att = {a["id"]: a for a in pr["attackers"]}
        self.assertEqual(sorted(by_att.keys()), ["fenshen", "fenshen2", "fensheng", "lxw"])
        self.assertTrue(by_att["fensheng"]["spawn_params"]["move_to_target_x"])
        self.assertFalse(by_att["lxw"]["spawn_params"]["apply_g"])

    def test_stages_manifest_and_shuangji_floors(self) -> None:
        manifest = json.loads((GENERATED / "stages" / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(len(manifest["stages"]), 20)
        geom_ids = [s["id"] for s in manifest["stages"] if s["has_swf_geometry"]]
        self.assertIn("desert", geom_ids)
        self.assertIn("shuangji", geom_ids)

        desert = json.loads((GENERATED / "stages" / "desert" / "stage.json").read_text(encoding="utf-8"))
        desert_fl = json.loads((GENERATED / "stages" / "desert" / "floors.json").read_text(encoding="utf-8"))
        self.assertEqual(desert["left"], 0.0)
        self.assertEqual(desert["right"], 2000.0)
        self.assertEqual(desert_fl["floors"], [])

        sj = json.loads((GENERATED / "stages" / "shuangji" / "stage.json").read_text(encoding="utf-8"))
        sj_fl = json.loads((GENERATED / "stages" / "shuangji" / "floors.json").read_text(encoding="utf-8"))
        self.assertEqual(sj["left"], 0.0)
        self.assertEqual(sj["right"], 1000.0)
        self.assertEqual(len(sj_fl["floors"]), 3)
        self.assertEqual(
            validate_native_assets.validate_stage_dir(GENERATED / "stages" / "desert"), []
        )
        self.assertEqual(
            validate_native_assets.validate_stage_dir(GENERATED / "stages" / "shuangji"), []
        )

    def test_assists_kon_and_uryuu(self) -> None:
        manifest = json.loads((GENERATED / "assists" / "manifest.json").read_text(encoding="utf-8"))
        self.assertGreaterEqual(len(manifest["assists"]), 20)
        kon = json.loads((GENERATED / "assists" / "kon" / "assist.json").read_text(encoding="utf-8"))
        uryuu = json.loads((GENERATED / "assists" / "uryuu" / "assist.json").read_text(encoding="utf-8"))
        self.assertEqual(kon["total_frames"], 102)
        self.assertEqual(kon["skills"][0]["power"], 10)
        self.assertEqual(uryuu["total_frames"], 63)
        self.assertEqual(uryuu["skills"][0]["power"], 80)
        self.assertTrue(any(e["method"] == "moveToTarget" for e in uryuu["timeline_events"]))
        self.assertEqual(validate_native_assets.validate_assist_dir(GENERATED / "assists" / "kon"), [])
        self.assertEqual(validate_native_assets.validate_assist_dir(GENERATED / "assists" / "uryuu"), [])

    def test_incremental_pipeline_skips_unchanged_targets(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            cache_file = pathlib.Path(tmp) / "hashes.json"
            # Populate cache with current digests, then verify no-op skips cleanly
            first = build_pipeline.run_pipeline(
                characters=["ichigo_vizored"],
                stages=["desert"],
                assists=["kon"],
                workers=1,
                force=True,
                cache_path=cache_file,
                generated_root=GENERATED,
            )
            self.assertEqual(first["failures"], [])
            second = build_pipeline.run_pipeline(
                characters=["ichigo_vizored"],
                stages=["desert"],
                assists=["kon"],
                workers=1,
                force=False,
                cache_path=cache_file,
                generated_root=GENERATED,
            )
            self.assertEqual(second["failures"], [])
            self.assertEqual(second["built"], [])
            self.assertEqual(
                set(second["skipped"]),
                {
                    "char:ichigo_vizored",
                    "stage:desert",
                    "assist:kon",
                    "audio:manifest",
                    "ui:assets",
                },
            )


if __name__ == "__main__":
    unittest.main()
