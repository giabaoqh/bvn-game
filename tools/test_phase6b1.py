"""Unit and integration tests for Phase 6B-1 Stage Catalog, Conversion Pipeline, and Parity."""

from __future__ import annotations

import hashlib
import json
import pathlib
import shutil
import sys
import tempfile
import unittest

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import audit_stage_catalog
import extract_stages
import validate_native_assets
import verify_stage_parity

REPO_ROOT = TOOLS_DIR.parent
MAP_XML = REPO_ROOT / "imported" / "assets" / "config" / "map.xml"
GENERATED_STAGES = REPO_ROOT / "generated" / "stages"


class Phase6B1StageTests(unittest.TestCase):
    def test_stage_catalog_resolves_19_playable_plus_1_random(self) -> None:
        doc = audit_stage_catalog.build_stage_catalog(
            MAP_XML, GENERATED_STAGES, REPO_ROOT / "generated" / "audio" / "manifest.json"
        )
        rec = doc["reconciliation_summary"]
        self.assertEqual(rec["map_xml_total_entries"], 20)
        self.assertEqual(rec["playable_stages"], 19)
        self.assertEqual(rec["random_selectors"], 1)
        self.assertEqual(rec["native_playable_stages"], 19)
        self.assertEqual(rec["pending_playable_stages"], 0)
        self.assertEqual(rec["unlinked_map_swfs"], [])
        playable = [s for s in doc["stages"] if s["kind"] == "playable_stage"]
        self.assertEqual(len(playable), 19)
        self.assertTrue(all(s["thumbnail_exists"] and s["bgm_exists"] for s in playable))

    def test_all_19_native_stages_validate_and_match_manifest_order(self) -> None:
        manifest = json.loads((GENERATED_STAGES / "manifest.json").read_text(encoding="utf-8"))
        entries = manifest["stages"]
        self.assertEqual(len(entries), 20)
        self.assertEqual(entries[0]["id"], "random")
        self.assertFalse(entries[0]["has_swf_geometry"])
        playable = [e for e in entries if e["id"] != "random"]
        self.assertEqual(len(playable), 19)
        self.assertTrue(all(e["has_swf_geometry"] for e in playable))
        for e in playable:
            errs = validate_native_assets.validate_stage_dir(GENERATED_STAGES / e["id"])
            self.assertEqual(errs, [], f"{e['id']} validation failed: {errs}")

    def test_staging_failure_preserves_existing_valid_bundle_and_reproduces_bit_identical(self) -> None:
        entries = extract_stages.parse_map_xml(MAP_XML)
        senlin_entry = next(e for e in entries if e["id"] == "senlin")
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            out1 = root / "run1" / "senlin"
            out2 = root / "run2" / "senlin"
            swf = REPO_ROOT / "imported" / "assets" / "map" / "senlin.swf"
            sprites = REPO_ROOT / "exported" / "map" / "senlin" / "sprites"

            extract_stages.extract_single_stage("senlin", senlin_entry, swf, sprites, out1)
            extract_stages.extract_single_stage("senlin", senlin_entry, swf, sprites, out2)

            h1 = {
                p.name: hashlib.sha256(p.read_bytes()).hexdigest()
                for p in sorted(out1.iterdir())
                if p.is_file()
            }
            h2 = {
                p.name: hashlib.sha256(p.read_bytes()).hexdigest()
                for p in sorted(out2.iterdir())
                if p.is_file()
            }
            self.assertEqual(h1, h2)
            self.assertEqual(validate_native_assets.validate_stage_dir(out1), [])

            # Inject missing-sprites failure and confirm existing bundle `out1` stays intact
            empty_sprites = root / "empty_sprites"
            empty_sprites.mkdir()
            with self.assertRaises(ValueError):
                extract_stages.extract_single_stage("senlin", senlin_entry, swf, empty_sprites, out1)
            h1_after = {
                p.name: hashlib.sha256(p.read_bytes()).hexdigest()
                for p in sorted(out1.iterdir())
                if p.is_file()
            }
            self.assertEqual(h1, h1_after)

    def test_validator_rejects_bad_geometry_and_abs_paths_cleanly(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            bad = pathlib.Path(tmp) / "senlin"
            shutil.copytree(GENERATED_STAGES / "senlin", bad)
            st = json.loads((bad / "stage.json").read_text(encoding="utf-8"))
            st["right"] = -10.0
            st["bgm"] = "/abs/path/bad.mp3"
            (bad / "stage.json").write_text(json.dumps(st), encoding="utf-8")
            errs = validate_native_assets.validate_stage_dir(bad)
            self.assertTrue(any("invalid left/right" in e for e in errs))
            self.assertTrue(any("absolute path" in e for e in errs))

    def test_verify_stage_parity_generates_19_clean_reports(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            rep_dir = pathlib.Path(tmp) / "reports"
            summary = verify_stage_parity.generate_stage_reports(
                REPO_ROOT / "generated" / "catalog" / "stage_catalog.json",
                GENERATED_STAGES,
                rep_dir,
            )
            self.assertEqual(summary["reports_written"], 19)
            self.assertEqual(summary["missing_stages"], [])
            for sid in summary["stage_ids"]:
                r = json.loads((rep_dir / f"stage_{sid}_parity_report.json").read_text(encoding="utf-8"))
                self.assertEqual(r["stage_id"], sid)
                self.assertEqual(r["unsupported_events_count"], 0)
                self.assertEqual(r["entries"][0]["result"], "PASS")


if __name__ == "__main__":
    unittest.main()
