"""Check that release coverage cannot be inferred from valid preview bundles."""

import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path

from validate_native_assets import check_release_completeness


class ReleaseCompletenessTests(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.bundles = {
            "characters": {f"fighter_{index}" for index in range(65)},
            "stages": {f"stage_{index}" for index in range(19)},
            "assists": {f"assist_{index}" for index in range(37)},
        }
        self.write_json(
            "catalog/character_catalog.json",
            {
                "playable_fighters": self.rows(self.bundles["characters"]),
                "assists": self.rows(self.bundles["assists"]),
            },
        )
        self.write_json(
            "stages/manifest.json",
            {"stages": self.rows(self.bundles["stages"] | {"random"})},
        )
        for fighter in self.bundles["characters"]:
            self.write_report(fighter)

    @staticmethod
    def rows(ids):
        return [{"id": item} for item in sorted(ids)]

    def write_json(self, relative, data):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(data), encoding="utf-8")

    def write_report(self, fighter, *, unsupported=0, static_result="PASS"):
        self.write_json(
            f"reports/{fighter}_parity_report.json",
            {
                "character_id": fighter,
                "unsupported_events_count": unsupported,
                "entries": [
                    {"evidence_type": "static_as3_analysis", "test_case": "skill_events", "result": static_result},
                    {"evidence_type": "native_automated_test", "result": "PASS"},
                    {"evidence_type": "original_runtime_comparison", "result": "PENDING"},
                ],
            },
        )

    def run_check(self):
        with contextlib.redirect_stdout(io.StringIO()) as output:
            errors = check_release_completeness(self.root, self.bundles)
        return errors, output.getvalue()

    def test_complete_inventory_excludes_random_selector_and_reports_runtime_separately(self):
        errors, output = self.run_check()
        self.assertEqual(errors, [])
        self.assertIn("[release:stages] 19/19 validated", output)
        self.assertIn("65 reports without a passing runtime comparison", output)

    def test_equal_bundle_count_cannot_hide_a_missing_fighter(self):
        self.bundles["characters"].remove("fighter_0")
        self.bundles["characters"].add("unrelated")
        errors, output = self.run_check()
        self.assertEqual(errors, ["release:characters: missing valid bundles: fighter_0"])
        self.assertIn("[release:characters] 64/65 validated", output)

    def test_missing_reports_and_unresolved_skill_events_are_listed(self):
        (self.root / "reports/fighter_0_parity_report.json").unlink()
        self.write_report("fighter_1", unsupported=2, static_result="PARTIAL")
        errors, _ = self.run_check()
        self.assertIn("release:skills: missing reports: fighter_0", errors)
        self.assertTrue(any("fighter_1: 2 unsupported events" in error for error in errors))

    def test_incomplete_target_manifest_cannot_reduce_release_scope(self):
        stages = self.bundles["stages"] - {"stage_0"}
        self.write_json("stages/manifest.json", {"stages": self.rows(stages | {"random"})})
        errors, _ = self.run_check()
        self.assertTrue(any("must contain 19 unique IDs" in error for error in errors))


if __name__ == "__main__":
    unittest.main()
