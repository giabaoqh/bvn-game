"""Phase 6A-2 unit tests for catalog-driven pipeline, dependency analyzer, and Ikkaku parity."""

from __future__ import annotations

import json
import pathlib
import sys
import unittest

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import build_pipeline
import extract_animations
import generate_character_test_cases
import verify_character_parity


class Phase6A2PipelineAndParityTests(unittest.TestCase):
    def test_dependency_analysis_classifies_success_blocked_dependency_mechanics_and_invalid(self) -> None:
        specs = extract_animations.discover_conversion_specs()
        fighter_by_id, _ = extract_animations.parse_fighter_xml_index(
            pathlib.Path("imported/assets/config/fighter.xml")
        )
        self.assertGreaterEqual(len(specs), 65)

        res_ikkaku = extract_animations.analyze_character_dependencies("ikkaku", specs, fighter_by_id)
        self.assertEqual(res_ikkaku["status"], "SUCCESS")
        self.assertEqual(res_ikkaku["blocking_mechanics"], [])
        self.assertTrue(res_ikkaku["convertible_assets"])

        res_naruto4 = extract_animations.analyze_character_dependencies(
            "naruto_fourTail", specs, fighter_by_id
        )
        self.assertEqual(res_naruto4["status"], "SUCCESS")
        self.assertEqual(res_naruto4["blocking_mechanics"], [])
        self.assertEqual(res_naruto4["partial_mechanics"], ["addAttacker"])

        res_chad = extract_animations.analyze_character_dependencies("chad", specs, fighter_by_id)
        self.assertEqual(res_chad["status"], "SUCCESS")

        res_susanoo = extract_animations.analyze_character_dependencies(
            "sasuke_susanoo", specs, fighter_by_id
        )
        self.assertEqual(res_susanoo["status"], "SUCCESS")
        self.assertEqual(res_susanoo["blocking_mechanics"], [])

        res_gaara = extract_animations.analyze_character_dependencies("gaara", specs, fighter_by_id)
        self.assertEqual(res_gaara["status"], "SUCCESS")
        self.assertEqual(res_gaara["blocking_mechanics"], [])

        res_bad = extract_animations.analyze_character_dependencies(
            "does_not_exist_char", specs, fighter_by_id
        )
        self.assertEqual(res_bad["status"], "INVALID_SOURCE")

    def test_dry_run_tier2_produces_structured_report(self) -> None:
        summary = build_pipeline.run_pipeline(
            characters=["chad", "deidara_old", "killerbee", "naruto_fourTail", "orochimaru", "gaara"],
            stages=[],
            assists=[],
            dry_run=True,
        )
        self.assertTrue(summary["dry_run"])
        self.assertEqual(len(summary["character_results"]), 6)
        by_id = {c["id"]: c for c in summary["character_results"]}
        for cid in ("chad", "deidara_old", "killerbee", "naruto_fourTail", "orochimaru", "gaara"):
            self.assertEqual(by_id[cid]["status"], "SUCCESS")

    def test_ikkaku_test_cases_and_parity_report_schema(self) -> None:
        ikkaku_dir = pathlib.Path("generated/characters/ikkaku")
        if not (ikkaku_dir / "character.json").is_file():
            self.skipTest("ikkaku bundle not generated")

        tc1 = generate_character_test_cases.build_character_test_cases(ikkaku_dir)
        tc2 = generate_character_test_cases.build_character_test_cases(ikkaku_dir)
        self.assertEqual(json.dumps(tc1, sort_keys=True), json.dumps(tc2, sort_keys=True))
        self.assertGreaterEqual(len(tc1["test_cases"]), 40)

        rep = verify_character_parity.build_parity_report(
            "ikkaku", ikkaku_dir, native_test_suite="tests/phase6a2_ikkaku.rs"
        )
        self.assertEqual(rep["unsupported_events_count"], 0)
        self.assertEqual(rep["runtime_comparison_status"], "Original Runtime Comparison Pending")
        statuses = {e["test_case"]: e["result"] for e in rep["entries"]}
        self.assertEqual(statuses["validate_character_dir"], "PASS")
        self.assertEqual(statuses["original_runtime_trace"], "PENDING")
        self.assertEqual(statuses["tests/phase6a2_ikkaku.rs"], "PASS")
