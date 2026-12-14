"""Phase 6A-1 unit & determinism tests for full roster, transformation, mechanics, and animation audits."""

from __future__ import annotations

import json
import pathlib
import shutil
import sys
import tempfile
import unittest

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import audit_animation_coverage
import audit_character_mechanics
import audit_character_roster

GENERATED_CATALOG = pathlib.Path("generated/catalog")


class Phase6A1AuditTests(unittest.TestCase):
    def test_generated_catalog_outputs_exist_and_are_deterministic(self) -> None:
        cat1, gr1 = audit_character_roster.build_roster_audit()
        cat2, gr2 = audit_character_roster.build_roster_audit()
        self.assertEqual(
            json.dumps(cat1, sort_keys=True),
            json.dumps(cat2, sort_keys=True),
        )
        self.assertEqual(
            json.dumps(gr1, sort_keys=True),
            json.dumps(gr2, sort_keys=True),
        )

        # Verify generated files on disk match fresh deterministic output
        if (GENERATED_CATALOG / "character_catalog.json").is_file():
            disk_cat = json.loads((GENERATED_CATALOG / "character_catalog.json").read_text(encoding="utf-8"))
            self.assertEqual(disk_cat["summary"], cat1["summary"])
        if (GENERATED_CATALOG / "transformation_graph.json").is_file():
            disk_gr = json.loads((GENERATED_CATALOG / "transformation_graph.json").read_text(encoding="utf-8"))
            self.assertEqual(disk_gr["summary"], gr1["summary"])

    def test_roster_summary_and_validation_checks(self) -> None:
        cat, gr = audit_character_roster.build_roster_audit()
        s = cat["summary"]
        self.assertEqual(s["total_fighter_xml_entries"], 79)
        self.assertEqual(s["playable_fighter_entries"], 65)
        self.assertEqual(s["playable_root_grid"], 42)
        self.assertEqual(s["playable_dual_listed"], 7)
        self.assertEqual(s["playable_sub_menu_transformations"], 11)
        self.assertEqual(s["playable_legacy_old_variants"], 5)
        self.assertEqual(s["meta_random_entries"], 3)
        self.assertEqual(s["mosou_enemy_npc_entries"], 11)
        self.assertEqual(s["playable_assist_entries"], 37)
        self.assertEqual(s["unused_fighter_swfs_count"], 1)
        self.assertEqual(s["unused_assist_swfs_count"], 6)
        self.assertEqual(s["unused_face_pngs_count"], 2)
        self.assertEqual(s["native_implemented_variants"], 65)
        self.assertTrue(cat["validation_checks"]["passed"])
        self.assertEqual(cat["validation_checks"]["duplicate_fighter_ids"], [])
        self.assertEqual(cat["validation_checks"]["missing_swfs"], [])
        self.assertEqual(cat["validation_checks"]["missing_faces"], [])
        self.assertTrue(gr["summary"]["wankai_dag_is_acyclic"])
        self.assertEqual(gr["summary"]["wankai_dag_edges"], 19)
        self.assertEqual(gr["summary"]["internal_reversible_edges"], 2)
        self.assertEqual(
            gr["summary"]["missing_target_bundles_for_native_chars"],
            [],
        )

    def test_roster_audit_flags_missing_files_duplicates_and_broken_refs(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_imp = pathlib.Path(tmp) / "assets"
            shutil.copytree("imported/assets/config", tmp_imp / "config")
            (tmp_imp / "fighter" / "fz").mkdir(parents=True)
            (tmp_imp / "face").mkdir(parents=True)
            # Mutate fighter.xml with a duplicate id + broken select ref check
            fxml = tmp_imp / "config" / "fighter.xml"
            txt = fxml.read_text(encoding="utf-8")
            txt = txt.replace(
                '</fighter_config>',
                '  <fighter id="ichigo" name="dup" comic_type="0"><file url="fighter/missing.swf" startFrame="1"/><face url="face/missing.png"/></fighter>\n</fighter_config>',
            )
            fxml.write_text(txt, encoding="utf-8")
            cat, _ = audit_character_roster.build_roster_audit(imported_root=tmp_imp)
            vc = cat["validation_checks"]
            self.assertFalse(vc["passed"])
            self.assertIn("ichigo", vc["duplicate_fighter_ids"])
            self.assertIn("fighter/missing.swf", vc["missing_swfs"])
            self.assertTrue(any(m["path"] == "face/missing.png" for m in vc["missing_faces"]))

    def test_mechanics_matrix_and_unsupported_classifications(self) -> None:
        mech1 = audit_character_mechanics.build_mechanics_audit()
        mech2 = audit_character_mechanics.build_mechanics_audit()
        self.assertEqual(json.dumps(mech1, sort_keys=True), json.dumps(mech2, sort_keys=True))
        self.assertEqual(mech1["summary"]["audited_forms_total"], 67)
        tiers = mech1["summary"]["tier_counts"]
        self.assertEqual(sum(tiers.values()), 67)
        self.assertEqual(tiers, {"tier_1": 1, "tier_2": 6, "tier_3": 35, "tier_4": 25})
        by_id = {c["id"]: c for c in mech1["characters"]}
        self.assertEqual(by_id["ikkaku"]["unsupported_mechanics"], [])
        self.assertIn("setSkill1", by_id["ikkaku"]["detected_mechanics"])
        self.assertEqual(mech1["summary"]["supported_mechanics_count"], 45)
        self.assertEqual(mech1["summary"]["partial_mechanics_count"], 1)
        self.assertEqual(mech1["summary"]["unsupported_mechanics_count"], 0)
        self.assertEqual(by_id["yoruichi"]["unsupported_mechanics"], [])
        self.assertEqual(by_id["kakashi"]["unsupported_mechanics"], [])
        self.assertEqual(by_id["sasuke_susanoo"]["unsupported_mechanics"], [])
        self.assertEqual(by_id["sasuke_susanoo::form_susanoo"]["unsupported_mechanics"], [])

    def test_animation_coverage_checks(self) -> None:
        cov1 = audit_animation_coverage.build_animation_coverage()
        cov2 = audit_animation_coverage.build_animation_coverage()
        self.assertEqual(json.dumps(cov1, sort_keys=True), json.dumps(cov2, sort_keys=True))
        s = cov1["summary"]
        self.assertEqual(s["audited_forms"], 67)
        self.assertEqual(s["forms_with_bdmn_hurtbox"], 67)
        self.assertEqual(s["forms_with_missing_core_labels"], 0)
        self.assertEqual(s["forms_with_clip_depth_masks"], 16)
        self.assertEqual(s["forms_with_ckm_probes"], 3)
        self.assertEqual(s["forms_ready_for_direct_ffdec_pipeline"], 63)


if __name__ == "__main__":
    unittest.main()
