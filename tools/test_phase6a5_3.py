"""Phase 6A-5.3 unit tests: getEnergy, getEnergyOverload, internal stance AST, and mechanics matrix."""

from __future__ import annotations

import json
import pathlib
import sys
import tempfile
import unittest

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import audit_character_mechanics as mech_mod
import extract_animations as ea
import validate_native_assets


class Phase6A53Tests(unittest.TestCase):
    def test_mechanics_matrix_covers_energy_overload_and_internal_stance(self) -> None:
        supported = [m for m, s in mech_mod.MECHANIC_SPECS.items() if s["status"] == "Supported"]
        partial = [m for m, s in mech_mod.MECHANIC_SPECS.items() if s["status"] == "Partial"]
        unsupported = [m for m, s in mech_mod.MECHANIC_SPECS.items() if s["status"] == "Unsupported"]
        self.assertEqual(len(mech_mod.MECHANIC_SPECS), 46)
        self.assertEqual(len(supported), 45)
        self.assertEqual(sorted(partial), ["addAttacker"])
        self.assertEqual(unsupported, [])
        for key in ("getEnergy", "getEnergyOverload", "main_mc_gotoAndStop", "moveToTarget"):
            self.assertEqual(mech_mod.MECHANIC_SPECS[key]["status"], "Supported")

    def test_golden_as3_extractor_energy_overload_stance_and_obfuscated_stacks(self) -> None:
        sample_as = """
package test_pkg {
    public class SusanooSampleMc {
        internal function frame1() : * {
            if(this.beHit) {
                parent.gotoAndStop(2);
                this.beHit = false;
            } else if(parent.$fighter_ctrler.getEnergy() < 20 || Boolean(parent.$fighter_ctrler.getEnergyOverload())) {
                parent.$mc_ctrler.addAttacker("xiaoshi",{"applyG":false});
                parent.gotoAndStop(2);
            } else {
                parent.$mc_ctrler.setSteelBody(true);
            }
        }
        internal function frame21() : * {
            if(parent.$fighter_ctrler.getTargetSP().getCurrentTarget().isInAir) {
                parent.$mc_ctrler.gotoAndPlay("瞬步2");
            }
        }
        internal function frame22() : * {
            parent.$fighter_ctrler.getTargetSP().getCurrentTarget().energy = parent.$fighter_ctrler.getTargetSP().getCurrentTarget().energy - 20;
        }
        internal function frame270() : * {
            parent.$mc_ctrler; //unpopped
            "zzz1"; //unpopped
            if(!(10 + 10)) {
                var _temp_1:* = 5;
                throw _temp_1 * _temp_1;
            }
            "x".addAttacker("followTarget",{(true):null});
        }
        internal function frame598() : * {
            §§push(parent);
            §§push(3);
            if(!(Boolean(73 + 73))) {
                var _temp_1:* = 1;
            }
            §§pop().gotoAndStop(§§pop());
        }
        internal function frame628() : * {
            if(parent.$mc_ctrler.getAttacker("xiaoshi")) {
                parent.$mc_ctrler.setDefense();
            }
        }
        internal function frame693() : * {
            this.justHit = parent.$fighter_ctrler.justHit("sbs3");
        }
        internal function frame709() : * {
            §§push(this);
            if(!§§pop().justHit) {
                parent.$mc_ctrler.gotoAndPlay("上必杀2");
            }
        }
        internal function frame715() : * {
            if(parent.$fighter_ctrler.speed == 6) {
                parent.$mc_ctrler.gotoAndPlay("招2须佐");
            }
        }
        internal function frame754() : * {
            var _temp_2:* = parent.$mc_ctrler;
            var _temp_1:* = {"applyG":false};
            _temp_2.addAttacker("huo",_temp_1);
        }
        internal function frame861() : * {
            §§push(parent.$mc_ctrler);
            §§push("tianzhao");
            §§push("x");
            §§push("moveToTarget");
            §§push(true);
            §§push("offset");
            §§push(0);
            §§push("range");
            §§push(0);
            if(!(-111 << 2)) {
                switch(80) {}
            }
            §§pop().addAttacker(§§pop(),{(§§pop()):null,"applyG":false});
        }
    }
}
"""
        with tempfile.TemporaryDirectory() as td:
            p = pathlib.Path(td) / "sample.as"
            p.write_text(sample_as, encoding="utf-8")
            ev_map = ea.parse_timeline_events(p)

        # Frame 1: beHit, energy < 20 || overload, setSteelBody
        f1 = ev_map[1]
        self.assertTrue(any(e["controller"] == "main_mc" and e["method"] == "gotoAndStop" and e["args"] == ["2"] and e["condition"] == {"kind": "fighter_be_hit"} for e in f1))
        self.assertTrue(any(e["controller"] == "mc_ctrler" and e["method"] == "setBeHit" and e["args"] == ["false"] for e in f1))
        self.assertTrue(any(e["controller"] == "mc_ctrler" and e["method"] == "addAttacker" and e["args"][0] == "xiaoshi" for e in f1))
        # Frame 21: getTargetSP().getCurrentTarget().isInAir == SELF fighter_is_in_air (never target_is_in_air!)
        self.assertEqual(ev_map[21][0]["condition"], {"kind": "fighter_is_in_air"})
        # Frame 22: energy - 20
        self.assertEqual(ev_map[22][0]["method"], "addEnergy")
        self.assertEqual(ev_map[22][0]["args"], ["-20"])
        # Frame 270: obfuscated unpopped addAttacker
        self.assertEqual(ev_map[270][0]["method"], "addAttacker")
        self.assertEqual(ev_map[270][0]["args"][0], "zzz1")
        # Frame 598: obfuscated main_mc gotoAndStop(3)
        self.assertEqual(ev_map[598][0]["controller"], "main_mc")
        self.assertEqual(ev_map[598][0]["args"], ["3"])
        # Frame 628: HasAttacker("xiaoshi") -> setDefense
        self.assertEqual(ev_map[628][0]["method"], "setDefense")
        # Frame 709: persistent this.justHit -> !justHit("sbs3")
        self.assertEqual(ev_map[709][0]["condition"], {"kind": "not", "expr": {"kind": "just_hit", "hit_id": "sbs3", "include_defense": False}})
        # Frame 715: fighter speed cmp
        self.assertEqual(ev_map[715][0]["condition"], {"kind": "fighter_speed_cmp", "op": "eq", "value_fp": 6 * 256})
        # Frame 754: _temp_N resolution on addAttacker
        self.assertEqual(ev_map[754][0]["args"][0], "huo")
        self.assertIn("applyG", ev_map[754][0]["args"][1])
        # Frame 861: nested {(§§pop()):null} reconstruction on addAttacker
        self.assertEqual(ev_map[861][0]["args"][0], "tianzhao")
        parsed_861 = json.loads(ev_map[861][0]["args"][1])
        self.assertEqual(parsed_861["applyG"], False)
        self.assertTrue(parsed_861["x"]["moveToTarget"])

    def test_validate_condition_node_accepts_new_phase6a5_3_kinds(self) -> None:
        for cond in (
            {"kind": "fighter_energy_overload"},
            {"kind": "fighter_is_in_air"},
            {"kind": "fighter_be_hit"},
            {"kind": "fighter_speed_cmp", "op": "eq", "value_fp": 1536},
            {"kind": "owner_action_state_cmp", "op": "ne", "value": 20},
        ):
            errs: list[str] = []
            validate_native_assets._validate_condition_node(cond, "test", errs)
            self.assertEqual(errs, [], f"unexpected error for {cond}: {errs}")


if __name__ == "__main__":
    unittest.main()
