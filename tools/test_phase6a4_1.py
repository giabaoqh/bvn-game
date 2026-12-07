"""Phase 6A-4.1 unit tests: conditional AST extraction, Tier 3 dependency plan, and pilot batch."""

from __future__ import annotations

import json
import pathlib
import sys
import tempfile
import unittest

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import extract_animations as ea
import generate_tier3_plan as plan_mod
import verify_character_parity as parity_mod


class Phase6A41Tests(unittest.TestCase):
    def test_as3_conditional_extractor_handles_obfuscation_nesting_and_else(self) -> None:
        sample_as = """
package test_pkg {
    public class SampleMc {
        internal function frame10() : * {
            if(parent.$fighter_ctrler.targetInRange([-20,300])) {
                parent.$fighter_ctrler.moveToTarget(-30,0,false);
            } else {
                parent.$fighter_ctrler.moveOnce(245,0);
            }
        }
        internal function frame20() : * {
            §§push(parent.$fighter_ctrler.justHit("sbs"));
            if(!(40 + 40)) {
                var _temp_1:* = -76 + -76;
                return _temp_1;
            }
            if(§§pop()) {
                parent.$mc_ctrler.addQi(-320);
            }
        }
        internal function frame30() : * {
            if(parent.$fighter_ctrler.getTargetState() == 21 || parent.$fighter_ctrler.getTargetState() == 22) {
                parent.$fighter_ctrler.hitModel.getHitVO("zh21").hurtType = 1;
            } else if(20 == parent.$fighter_ctrler.getTargetState()) {
                parent.$fighter_ctrler.hitModel.getHitVO("zh21").isBreakDef = true;
            } else {
                parent.$fighter_ctrler.hitModel.getHitVO("zh21").hurtType = 0;
            }
        }
        internal function frame40() : * {
            if(parent.$fighter_ctrler.CDOK("cd1") && !parent.$fighter_ctrler.justHit("k1")) {
                parent.$mc_ctrler.dash(2.0);
            }
        }
        internal function frame50() : * {
            this.justHit = parent.$fighter_ctrler.justHit("zh1");
            if(this.justHit) {
                parent.$mc_ctrler.setBishaUP();
            }
            §§push(parent.$fighter_ctrler.getTargetState());
            §§push(21);
            if(!(38 + 38)) {
            }
            if(§§pop() == §§pop()) {
                parent.$mc_ctrler.setBishaAIR("空中必杀");
            } else {
                parent.$mc_ctrler.gotoAndPlay("招33");
            }
            §§push(parent);
            if(§§pop().$fighter_ctrler.getTargetState() == 21) {
                parent.$mc_ctrler.gotoAndPlay("招31");
            }
        }
    }
}
"""
        with tempfile.TemporaryDirectory() as td:
            p = pathlib.Path(td) / "sample.as"
            p.write_text(sample_as, encoding="utf-8")
            evs = ea.parse_timeline_events(p)

        f10 = evs[10]
        self.assertEqual(len(f10), 2)
        self.assertEqual(f10[0]["method"], "moveToTarget")
        self.assertEqual(
            f10[0]["condition"],
            {
                "kind": "target_in_range",
                "x_min_fp": -20 * 256,
                "x_max_fp": 300 * 256,
                "y_min_fp": None,
                "y_max_fp": None,
            },
        )
        self.assertEqual(f10[1]["method"], "moveOnce")
        self.assertEqual(f10[1]["condition"]["kind"], "not")

        f20 = evs[20]
        self.assertEqual(len(f20), 1)
        self.assertEqual(f20[0]["method"], "addQi")
        self.assertEqual(f20[0]["args"], ["-320"])
        self.assertEqual(
            f20[0]["condition"],
            {"kind": "just_hit", "hit_id": "sbs", "include_defense": False},
        )

        f30 = evs[30]
        self.assertEqual(len(f30), 3)
        self.assertEqual(f30[0]["method"], "setHitVoField")
        self.assertEqual(f30[0]["args"], ["zh21", "hurtType", "1"])
        self.assertEqual(f30[0]["condition"]["kind"], "or")
        self.assertEqual(f30[1]["args"], ["zh21", "isBreakDef", "true"])
        self.assertEqual(f30[1]["condition"]["kind"], "and")
        self.assertEqual(f30[2]["args"], ["zh21", "hurtType", "0"])

        f40 = evs[40]
        self.assertEqual(len(f40), 1)
        self.assertEqual(f40[0]["condition"]["kind"], "and")
        self.assertEqual(f40[0]["condition"]["exprs"][0]["kind"], "unknown_unsupported")
        self.assertEqual(f40[0]["condition"]["exprs"][1]["kind"], "not")

        f50 = evs[50]
        self.assertEqual(f50[1]["method"], "setBishaUP")
        self.assertEqual(f50[1]["condition"], {"kind": "just_hit", "hit_id": "zh1", "include_defense": False})
        self.assertEqual(f50[2]["method"], "setBishaAIR")
        self.assertEqual(f50[2]["condition"], {"kind": "target_state_cmp", "op": "eq", "value": 21})
        self.assertEqual(f50[3]["method"], "gotoAndPlay")
        self.assertEqual(f50[3]["condition"]["kind"], "not")
        self.assertEqual(f50[4]["method"], "gotoAndPlay")
        self.assertEqual(f50[4]["condition"], {"kind": "target_state_cmp", "op": "eq", "value": 21})

    def test_attacker_conditional_just_hit_extracted(self) -> None:
        sample_atk = """
package a {
    public class Atk {
        internal function frame5() : * {
            if(parent.$attacker_ctrler.justHit("zh1")) {
                $attacker_ctrler.move(10, 0);
            }
        }
    }
}
"""
        with tempfile.TemporaryDirectory() as td:
            p = pathlib.Path(td) / "atk.as"
            p.write_text(sample_atk, encoding="utf-8")
            evs = ea.parse_attacker_timeline_events(p)
        self.assertEqual(len(evs), 1)
        self.assertEqual(evs[0]["method"], "move")
        self.assertEqual(
            evs[0]["condition"],
            {"kind": "just_hit", "hit_id": "zh1", "include_defense": False},
        )

    def test_tier3_dependency_plan_covers_35_forms_and_excludes_internal(self) -> None:
        plan = plan_mod.build_tier3_dependency_plan()
        s = plan["summary"]
        self.assertEqual(s["tier3_total_forms"], 35)
        self.assertEqual(sum(s["recommended_batch_counts"].values()), 35)
        ids = {f["id"] for f in plan["forms"]}
        self.assertEqual(len(ids), 35)
        self.assertNotIn("minato", ids)
        self.assertNotIn("sasuke_susanoo::form_susanoo", ids)

    def test_parity_checker_flags_unknown_unsupported_condition(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            cdir = pathlib.Path(td) / "dummy"
            cdir.mkdir()
            (cdir / "character.json").write_text(
                json.dumps(
                    {
                        "id": "dummy",
                        "defense_type": 0,
                        "source_swf": "fighter/ichigo.swf",
                        "sprite_id": 1,
                        "timeline_frames": 1,
                        "labels_count": 1,
                        "gameplay_fingerprint_sha256": "0" * 64,
                        "movement": {"speed": 8, "jump_power": 15, "heavy": 3, "jump_times": 2, "air_hit_times": 1},
                        "skills": [],
                        "transformations": [],
                    }
                ),
                encoding="utf-8",
            )
            (cdir / "animations.json").write_text(
                json.dumps(
                    {
                        "character_id": "dummy",
                        "fps": 30,
                        "clips": [
                            {
                                "label": "站立",
                                "start_frame": 1,
                                "end_frame": 1,
                                "frames": [1],
                                "loop_behavior": "stop_at_end",
                                "events": [
                                    {
                                        "frame": 1,
                                        "controller": "mc_ctrler",
                                        "method": "dash",
                                        "args": ["2"],
                                        "condition": {"kind": "unknown_unsupported", "raw": "CDOK(\"x\")"},
                                    }
                                ],
                            }
                        ],
                    }
                ),
                encoding="utf-8",
            )
            (cdir / "atlas.json").write_text(
                json.dumps({"character_id": "dummy", "pages": [], "frames": {"1": {"empty": True}}}),
                encoding="utf-8",
            )
            (cdir / "collision.json").write_text(
                json.dumps({"character_id": "dummy", "frames": {}}),
                encoding="utf-8",
            )
            (cdir / "conversion_report.json").write_text(
                json.dumps({"character_id": "dummy", "missing_frames": []}),
                encoding="utf-8",
            )
            (cdir / "projectiles.json").write_text(
                json.dumps({"character_id": "dummy", "projectiles": [], "attackers": []}),
                encoding="utf-8",
            )
            (cdir / "projectile_atlas.json").write_text(
                json.dumps({"character_id": "dummy", "pages": [], "sprites": {}, "missing_frames": []}),
                encoding="utf-8",
            )
            (cdir / "nested_animations.json").write_text(
                json.dumps({"character_id": "dummy", "children": []}),
                encoding="utf-8",
            )
            (cdir / "nested_atlas.json").write_text(
                json.dumps({"character_id": "dummy", "pages": [], "sprites": {}, "missing_frames": []}),
                encoding="utf-8",
            )
            (cdir / "sound_cues.json").write_text(
                json.dumps({"character_id": "dummy", "timeline_cues": [], "voices": {}}),
                encoding="utf-8",
            )
            rep = parity_mod.build_parity_report("dummy", cdir)
            self.assertEqual(rep["unsupported_events_count"], 1)
