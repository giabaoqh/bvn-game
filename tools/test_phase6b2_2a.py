"""Phase 6B-2.2a golden parser, asset validator, and catalog tests.

Non-mutating: reads workspace `imported/` & `generated/assists/`, writes only to temp dirs.
"""

from __future__ import annotations

import hashlib
import json
import pathlib
import sys
import tempfile
import unittest

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS_DIR))

import extract_assists  # noqa: E402
import validate_native_assets  # noqa: E402

FZ = pathlib.Path("imported/assets/fighter/fz")
ASSIST_XML = pathlib.Path("imported/assets/config/assist.xml")
GENERATED = pathlib.Path("generated/assists")

BATCH_2A = [
    "ichigo_hollow",
    "yachiru",
    "nemu",
    "ikkaku",
    "tsunate",
    "tsuchikage",
    "minato",
    "kimimaro",
    "sakura",
    "shishio",
]


def _have_assets() -> bool:
    return FZ.is_dir() and ASSIST_XML.is_file()


@unittest.skipUnless(_have_assets(), "requires locally imported assets")
class Batch2aBytecodeGoldenTests(unittest.TestCase):
    def test_ichigo_hollow_goto_and_play_and_labels(self) -> None:
        doc = extract_assists.swf_timeline.SwfDocument.from_file(FZ / "ichigo_hollow.swf")
        sid = extract_assists.resolve_assist_source(
            {"id": "ichigo_hollow", "source_swf": "fighter/fz/ichigo_hollow.swf"},
            pathlib.Path("imported/assets"),
            pathlib.Path("exported/assist"),
        )["sprite_id"]
        self.assertEqual(doc.sprites[sid].labels, {56: "act0_UNUSE", 69: "act1"})
        gp = extract_assists.analyze_assist_gameplay(FZ / "ichigo_hollow.swf")
        self.assertEqual(gp["unsupported"], [])
        self.assertIn({"frame": 47, "method": "gotoAndPlay", "args": ["act1"]}, gp["timeline_events"])

    def test_tsunate_resolves_const_add_hp(self) -> None:
        gp = extract_assists.analyze_assist_gameplay(FZ / "tsunate.swf")
        self.assertEqual(gp["unsupported"], [])
        add_hps = [e for e in gp["timeline_events"] if e["method"] == "addHp"]
        self.assertEqual(len(add_hps), 8)
        self.assertEqual([e["frame"] for e in add_hps], [7, 10, 13, 16, 19, 22, 25, 28])
        for ev in add_hps:
            self.assertEqual(ev["args"], ["7.5"])

    def test_defense_up_and_direct_calls(self) -> None:
        gp_y = extract_assists.analyze_assist_gameplay(FZ / "yachiru.swf")
        gp_t = extract_assists.analyze_assist_gameplay(FZ / "tsuchikage.swf")
        self.assertEqual(gp_y["unsupported"], [])
        self.assertEqual(gp_t["unsupported"], [])
        self.assertIn(
            {"frame": 60, "method": "defenseUp", "args": ["0.3", "4"]}, gp_y["timeline_events"]
        )
        self.assertIn(
            {"frame": 63, "method": "setDirectToTarget", "args": []}, gp_y["timeline_events"]
        )
        self.assertIn(
            {"frame": 38, "method": "setHitTarget", "args": ["atm0", "攻击2"]},
            gp_y["timeline_events"],
        )
        self.assertIn(
            {"frame": 33, "method": "defenseUp", "args": ["0.3", "5"]}, gp_t["timeline_events"]
        )

    def test_just_hit_extraction_ikkaku_and_minato(self) -> None:
        gp_i = extract_assists.analyze_assist_gameplay(FZ / "ikkaku.swf")
        gp_m = extract_assists.analyze_assist_gameplay(FZ / "minato.swf")
        self.assertEqual(gp_i["unsupported"], [])
        self.assertEqual(gp_m["unsupported"], [])
        self.assertIn(
            {"frame": 43, "method": "justHit", "args": ["atm2", "攻击2", "false"]},
            gp_i["timeline_events"],
        )
        self.assertIn(
            {"frame": 50, "method": "justHit", "args": ["atm2", "attack2", "false"]},
            gp_m["timeline_events"],
        )
        self.assertIn(
            {"frame": 60, "method": "gotoAndPlay", "args": ["atm"]},
            gp_m["timeline_events"],
        )

    def test_batch_2b_2c_remaining_13_stay_blocked(self) -> None:
        cat = extract_assists.build_catalog(ASSIST_XML, generated_root=GENERATED)
        self.assertEqual(cat["playable_count"], 37)
        self.assertEqual(cat["native_count"], 24)
        self.assertEqual(cat["convertible_count"], 0)
        self.assertEqual(cat["blocked_count"], 13)
        for aid in BATCH_2A:
            row = next(r for r in cat["playable"] if r["id"] == aid)
            self.assertEqual(row["native_status"], "native")
            self.assertEqual(row["blockers"], [])


@unittest.skipUnless(_have_assets() and (GENERATED / "yachiru" / "assist.json").is_file(),
                     "requires generated 6B-2.2a bundles")
class Batch2aValidationAndReproTests(unittest.TestCase):
    def test_validator_rejects_unresolved_goto_and_set_hit_target(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            dst = pathlib.Path(tmp) / "yachiru"
            dst.mkdir()
            for f in (GENERATED / "yachiru").iterdir():
                if f.is_file():
                    dst.joinpath(f.name).write_bytes(f.read_bytes())
            data = json.loads((dst / "assist.json").read_text(encoding="utf-8"))
            data["timeline_events"].append({"frame": 10, "method": "gotoAndPlay", "args": ["missing_lbl"]})
            (dst / "assist.json").write_text(json.dumps(data), encoding="utf-8")
            errs = validate_native_assets.validate_assist_dir(dst)
            self.assertTrue(any("gotoAndPlay unresolved" in e for e in errs), errs)

    def test_batch_2a_rebuild_is_bit_identical(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            out = pathlib.Path(tmp)
            res = extract_assists.extract_all_assists(ASSIST_XML, out, assists=BATCH_2A)
            self.assertEqual(res["failures"], {})
            for aid in BATCH_2A:
                for p in sorted((GENERATED / aid).iterdir()):
                    if p.is_file():
                        ha = hashlib.sha256(p.read_bytes()).hexdigest()
                        hb = hashlib.sha256((out / aid / p.name).read_bytes()).hexdigest()
                        self.assertEqual(ha, hb, f"{aid}/{p.name}")


if __name__ == "__main__":
    unittest.main()
