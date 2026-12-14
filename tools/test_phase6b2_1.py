"""Phase 6B-2.1 golden tests: bounded AVM2 assist reader, catalog audit, reproducible bundles.

Non-mutating: production `generated/` is only read; rebuilds go to a temporary directory.
"""

from __future__ import annotations

import hashlib
import json
import math
import pathlib
import sys
import tempfile
import unittest

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS_DIR))

import assist_abc  # noqa: E402
import extract_assists  # noqa: E402

FZ = pathlib.Path("imported/assets/fighter/fz")
ASSIST_XML = pathlib.Path("imported/assets/config/assist.xml")
GENERATED = pathlib.Path("generated/assists")


def _have_assets() -> bool:
    return FZ.is_dir() and ASSIST_XML.is_file()


class ConstantFoldingTests(unittest.TestCase):
    def test_js_semantics_used_by_obfuscated_decoys(self) -> None:
        self.assertFalse(assist_abc._to_bool(0))
        self.assertFalse(assist_abc._to_bool(math.nan))
        self.assertTrue(assist_abc._to_bool("number"))  # `typeof x` is always truthy
        self.assertTrue(assist_abc._to_bool(assist_abc.THIS))
        # `"str" <= 212` -> NaN comparison is false; `!(a < b)` branches use "not less" = true.
        self.assertFalse(assist_abc._eval_cond("le", "garbage", 212))
        self.assertTrue(assist_abc._eval_cond("nlt", "garbage", 212))
        self.assertEqual(assist_abc._binop(0xAA, -71, 0x27), -71 ^ 0x27)
        self.assertEqual(assist_abc._binop(0xA7, -1, 0), 0xFFFFFFFF)
        self.assertTrue(assist_abc._loose_eq(-70, -70.0))
        self.assertFalse(assist_abc._loose_eq(-70, True))

    def test_runtime_refs_are_unfoldable(self) -> None:
        ref = assist_abc.Ref(("this", "$assisterCtrler", "checkHitOwner()"))
        with self.assertRaises(assist_abc.Unfoldable):
            assist_abc._to_bool(ref)


@unittest.skipUnless(_have_assets(), "requires locally imported assets")
class AssistBytecodeGoldenTests(unittest.TestCase):
    def test_gin_define_action_and_frames(self) -> None:
        gp = extract_assists.analyze_assist_gameplay(FZ / "gin.swf")
        self.assertEqual(
            gp["skills"],
            [{"id": "atm1", "power": 150, "hitType": 5, "hitx": 10, "hity": 0,
              "hurtTime": 0, "hurtType": 1, "isBreakDef": True}],
        )
        self.assertEqual(gp["unsupported"], [])
        frames = [(e["frame"], e["method"]) for e in gp["timeline_events"]]
        self.assertEqual(
            frames,
            [(13, "bisha"), (40, "endBisha"), (43, "shine"), (55, "endAct"), (70, "finish")],
        )

    def test_pushshort_is_sign_extended_int16(self) -> None:
        gp = extract_assists.analyze_assist_gameplay(FZ / "uryuu.swf")
        mtt = [e for e in gp["timeline_events"] if e["method"] == "moveToTarget"]
        self.assertEqual(mtt[0]["args"], ["0.01", "-150"])

    def test_ffdec_undecompilable_swf_is_read_from_bytecode(self) -> None:
        gp = extract_assists.analyze_assist_gameplay(FZ / "obito_trueColors.swf")
        self.assertEqual(gp["unsupported"], [])
        self.assertEqual(gp["skills"][0]["power"], 100)
        self.assertIn(("moveToTarget", ["30", "-20", "true"]),
                      [(e["method"], e["args"]) for e in gp["timeline_events"]])

    def test_runtime_conditionals_are_reported_not_flattened(self) -> None:
        gp = extract_assists.analyze_assist_gameplay(FZ / "orihime.swf")
        kinds = {u["kind"] for u in gp["unsupported"]}
        self.assertIn("unsupported_conditional", kinds)
        self.assertIn("conditional_runtime_branch", extract_assists.classify_blockers(gp["unsupported"]))

    def test_child_attacker_assist_is_blocked(self) -> None:
        gp = extract_assists.analyze_assist_gameplay(FZ / "soifon.swf")
        self.assertIn("api:addAttacker", extract_assists.classify_blockers(gp["unsupported"]))


@unittest.skipUnless(_have_assets(), "requires locally imported assets")
class AssistCatalogTests(unittest.TestCase):
    def test_catalog_counts_and_separation(self) -> None:
        cat = extract_assists.build_catalog(ASSIST_XML, generated_root=GENERATED)
        self.assertEqual(cat["playable_count"], 37)
        self.assertEqual(cat["random_selector_count"], 3)
        self.assertEqual(
            cat["unlinked_swfs"],
            ["aizen.swf", "harribel.swf", "obito.swf", "soifong.swf", "stake.swf", "yin.swf"],
        )
        ids = [r["id"] for r in cat["playable"]]
        self.assertFalse(any(i.startswith("random") for i in ids))
        self.assertEqual(len(ids), len(set(ids)))
        orders = [r["selection_order"] for r in cat["playable"]]
        self.assertEqual(orders, sorted(orders))
        for r in cat["playable"]:
            if r["native_status"] == "native":
                self.assertEqual(r["blockers"], [], r["id"])


@unittest.skipUnless(_have_assets() and (GENERATED / "kon" / "assist.json").is_file(),
                     "requires generated bundles")
class ReproducibilityTests(unittest.TestCase):
    def test_rebuild_is_bit_identical_to_production(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            out = pathlib.Path(tmp)
            res = extract_assists.extract_all_assists(ASSIST_XML, out, assists=["kon", "gin"])
            self.assertEqual(res["failures"], {})
            for aid in ("kon", "gin"):
                for f in sorted((GENERATED / aid).iterdir()):
                    a = hashlib.sha256(f.read_bytes()).hexdigest()
                    b = hashlib.sha256((out / aid / f.name).read_bytes()).hexdigest()
                    self.assertEqual(a, b, f"{aid}/{f.name}")
            self.assertFalse(any(p.name.startswith(".staging_") for p in out.iterdir()))

    def test_failed_staging_never_clobbers_existing_bundle(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            out = pathlib.Path(tmp)
            (out / "orihime").mkdir()
            sentinel = out / "orihime" / "assist.json"
            sentinel.write_text("{}", encoding="utf-8")
            res = extract_assists.extract_all_assists(ASSIST_XML, out, assists=["orihime"])
            self.assertIn("orihime", res["failures"])
            self.assertEqual(sentinel.read_text(encoding="utf-8"), "{}")
            self.assertFalse((out / ".staging_orihime").exists())


if __name__ == "__main__":
    unittest.main()
