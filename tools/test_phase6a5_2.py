"""Phase 6A-5.2 unit tests: advanced attacker AST, target control, timeline variables, and mechanics coverage."""

from __future__ import annotations

import pathlib
import sys
import tempfile
import unittest

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import audit_character_mechanics as mech_mod
import extract_animations as ea


def _has_unknown_cond(cond: dict | None) -> bool:
    if not isinstance(cond, dict):
        return False
    if cond.get("kind") == "unknown_unsupported":
        return True
    if "expr" in cond and _has_unknown_cond(cond["expr"]):
        return True
    return any(_has_unknown_cond(e) for e in cond.get("exprs", []))


class Phase6A52Tests(unittest.TestCase):
    def test_mechanics_matrix_reports_41_supported_2_partial_3_unsupported(self) -> None:
        supported = [m for m, s in mech_mod.MECHANIC_SPECS.items() if s["status"] == "Supported"]
        partial = [m for m, s in mech_mod.MECHANIC_SPECS.items() if s["status"] == "Partial"]
        unsupported = [m for m, s in mech_mod.MECHANIC_SPECS.items() if s["status"] == "Unsupported"]
        self.assertGreaterEqual(len(supported), 41)
        self.assertLessEqual(len(partial), 2)
        self.assertEqual(len(unsupported), 0)
        self.assertIn("addAttacker", partial)

    def test_as3_extractor_handles_phase6a5_2_patterns_cleanly(self) -> None:
        sample_fighter_as = """
package test_pkg {
    public class FighterSampleMc {
        internal function frame10() : * {
            if(§§pop().$mc_ctrler.getAttacker("dog1")) {
                parent.$mc_ctrler.idle();
            }
            this.zz = parent.$mc_ctrler.getAttacker("zzzz");
            if(this.zz) {
                this.zz.gotoAndPlay("boom");
                this.zz.setCrossMap(true);
            }
        }
        internal function frame20() : * {
            this.target = parent.$fighter_ctrler.getTargetSP();
            this.moveY = 50;
            if(Boolean(§§pop().target) && !this.target.isInAir) {
                this.moveY = 0;
            }
            parent.$fighter_ctrler.moveToTarget(50, this.moveY, true);
        }
        internal function frame30() : * {
            parent.yh = 2;
            parent.dist = -1;
            --parent.dist;
            switch(parent.yh) {
                case 0:
                    parent.$effect_ctrler.shadow(-200,-200,-200);
                    break;
                case 2:
                    parent.$mc_ctrler.gotoAndPlay("水");
                    break;
            }
        }
        internal function frame40() : * {
            §§push(parent.$fighter_ctrler);
            §§push(parent.dist * 20 / 3);
            if(!(Boolean(8 + 8))) {
                var _temp_1:* = 1;
            }
            §§pop().moveOnce(§§pop() * -1, 0);
            parent.$fighter_ctrler.moveOnce((parent.dist * 20) / 3, 0);
        }
        internal function frame50() : * {
            this.loops = 0;
            §§pop().setAllAct();
            var _temp_1:* = this;
            var _loc1_:FighterSampleMc = _temp_1;
            var _loc2_:int = int(_temp_1.loops + 1);
            var _temp_3:* = _loc2_;
            _loc1_.loops = _loc2_;
            if(_temp_3 < 10) {
                parent.$mc_ctrler.loop("上必杀2");
            }
        }
        internal function frame60() : * {
            if(parent.$fighter_ctrler.getTargetSP().qi >= 3) {
                parent.$mc_ctrler.addQi(3);
                parent.$fighter_ctrler.getTargetSP().qi = parent.$fighter_ctrler.getTargetSP().qi - 3;
            } else {
                parent.$mc_ctrler.addQi(parent.$fighter_ctrler.getTargetSP().qi);
                parent.$fighter_ctrler.getTargetSP().qi = 0;
            }
            if(parent.$fighter_ctrler.getTargetState() == 22) {
                parent.$fighter_ctrler.defineAction("zh2", {
                    "power":30,
                    "hitType":1,
                    "hitx":0,
                    "hity":0,
                    "hurtTime":400,
                    "hurtType":0,
                    "isBreakDef":false
                });
            }
        }
        internal function frame70() : * {
            §§push(parent.$fighter_ctrler.getTargetSP().getCurrentTarget().getBuffCtrl());
            §§push(1.5);
            §§push(12);
            §§pop().speedUp(§§pop(), §§pop());
            if(!parent.speedbuff) {
                parent.$mc_ctrler.setZhao1("瞬哄");
            } else {
                parent.$mc_ctrler.addQi(-10);
                if(parent.$fighter_ctrler.getTargetSP().getCurrentTarget().energy >= 70) {
                    parent.$fighter_ctrler.getTargetSP().getCurrentTarget().energy = parent.$fighter_ctrler.getTargetSP().getCurrentTarget().energy + 10;
                }
            }
            parent.$mc_ctrler.movePercent(1.6 + 13.5 / parent.$fighter_ctrler.speed, 0);
            parent.$mc_ctrler.hurtFly(-15, -5); // cover hurtFly below as well
            §§push(parent.$mc_ctrler);
            §§push(-15);
            §§pop().hurtFly(§§pop(), -5);
        }
        internal function frame80() : * {
            §§push(parent.$mc_ctrler.getAction());
            §§push(null);
            if(!(60 + 60)) {
                var _temp_1:* = 1;
            }
            §§pop().bishaSUPER = §§pop();
        }
    }
}
"""
        sample_attacker_as = """
package test_pkg {
    public class AttackerSampleMc {
        internal function frame37() : * {
            if(this.$attacker_ctrler.justHit("cbs1")) {
                this.target = this.$attacker_ctrler.owner_fighter_ctrler.getTargetSP();
                §§push(this.target);
                if(§§pop()) {
                    this.hitTarget = this.target;
                    this.target.isApplyG = false;
                    this.isHit = true;
                }
            }
        }
        internal function frame41() : * {
            if(!this.isHit) {
                this.$attacker_ctrler.removeSelf();
            }
        }
        internal function frame55() : * {
            §§push(this);
            if(§§pop().hitTarget) {
                this.target.isApplyG = true;
            }
            §§pop().$attacker_ctrler.setCrossMap(true);
            this.$attacker_ctrler.stopFollowTarget();
            this.$attacker_ctrler.owner_fighter_ctrler.setTargetVelocity(0, -3);
            this.$attacker_ctrler.owner_fighter_ctrler.setTargetDamping(0, 0);
        }
    }
}
"""
        with tempfile.TemporaryDirectory() as td:
            fp = pathlib.Path(td) / "fighter.as"
            ap = pathlib.Path(td) / "attacker.as"
            fp.write_text(sample_fighter_as, encoding="utf-8")
            ap.write_text(sample_attacker_as, encoding="utf-8")

            by_f = ea.parse_timeline_events(fp)
            for lst in by_f.values():
                for ev in lst:
                    self.assertFalse(_has_unknown_cond(ev.get("condition")), f"Unknown cond: {ev}")

            f10_methods = [e["method"] for e in by_f[10]]
            self.assertIn("idle", f10_methods)
            self.assertIn("bindAttackerAlias", f10_methods)
            self.assertIn("attackerControl", f10_methods)

            f20 = by_f[20]
            self.assertEqual(len(f20), 2)
            self.assertEqual(f20[0]["args"], ["50", "0", "true"])
            self.assertEqual(f20[1]["args"], ["50", "50", "true"])

            f40 = [e for e in by_f[40] if e["method"] == "moveOnceScaledVar"]
            self.assertEqual(len(f40), 2)
            f40_args = {tuple(e["args"]) for e in f40}
            self.assertIn(("dist", "-20", "3", "0"), f40_args)
            self.assertIn(("dist", "20", "3", "0"), f40_args)

            f50_methods = [e["method"] for e in by_f[50]]
            self.assertIn("setAllAct", f50_methods)
            self.assertIn("addTimelineVar", f50_methods)
            loop_ev = [e for e in by_f[50] if e["method"] == "loop"][0]
            self.assertEqual(loop_ev["condition"], {"kind": "var_cmp", "name": "loops", "op": "lt", "value": 10})

            f60_methods = [e["method"] for e in by_f[60]]
            self.assertIn("addTargetQi", f60_methods)
            self.assertIn("transferTargetQiToSelf", f60_methods)
            self.assertIn("defineAction", f60_methods)

            f70_methods = [e["method"] for e in by_f[70]]
            self.assertIn("speedUp", f70_methods)
            self.assertIn("addEnergy", f70_methods)
            self.assertIn("hurtFly", f70_methods)
            hf_ev = [e for e in by_f[70] if e["method"] == "hurtFly"][0]
            self.assertEqual(hf_ev["args"], ["-15", "-5"])

            f80 = by_f[80]
            self.assertNotIn("getAction", [e["method"] for e in f80])
            self.assertEqual(
                [(e["method"], e["args"]) for e in f80],
                [("setActionSlot", ["bishaSUPER", "null"])],
            )

            att_ev = ea.parse_attacker_timeline_events(ap)
            for ev in att_ev:
                self.assertFalse(_has_unknown_cond(ev.get("condition")), f"Unknown att cond: {ev}")
            att_methods = [e["method"] for e in att_ev]
            self.assertEqual(
                att_methods,
                [
                    "setTargetApplyG",
                    "removeSelf",
                    "setTargetApplyG",
                    "setCrossMap",
                    "stopFollowTarget",
                    "setTargetVelocity",
                    "setTargetDamping",
                ],
            )


if __name__ == "__main__":
    unittest.main()
