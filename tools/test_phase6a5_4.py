"""Regression coverage for placed attackers and Gaara's airborne timeline flag."""
import pathlib
import tempfile
import unittest

import extract_animations as ea
from swf_timeline import SwfDocument


class GaaraExtractionTests(unittest.TestCase):
    def test_fly_mode_keeps_branch_and_stack_predicate(self):
        source = """
        internal function frame1() : * { flyMode = false; }
        internal function frame56() : * {
            if(flyMode) { parent.$mc_ctrler.addAttacker("sandMc",{"applyG":false}); }
        }
        internal function frame100() : * { this.flyMode = true; }
        internal function frame273() : * {
            §§push(flyMode);
            if(!§§pop()) { parent.$mc_ctrler.setAttack(); }
        }
        """
        with tempfile.TemporaryDirectory() as temp:
            path = pathlib.Path(temp) / "action.as"
            path.write_text(source)
            events = ea.parse_timeline_events(path)
        flag = {"kind": "var_cmp", "name": "flyMode", "op": "eq", "value": 1}
        self.assertEqual(events[1][0]["args"], ["flyMode", "0"])
        self.assertEqual(events[100][0]["args"], ["flyMode", "1"])
        self.assertEqual(events[56], [{"method": "addAttacker", "controller": "mc_ctrler",
                                      "args": ["sandMc", '{"applyG":false}'], "condition": flag}])
        self.assertEqual(events[273][0]["condition"], {"kind": "not", "expr": flag})

    def test_same_instance_name_resolves_at_original_parent_frame(self):
        path = pathlib.Path("imported/assets/fighter/gaara.swf")
        if not path.is_file():
            self.skipTest("original gaara.swf unavailable")
        doc = SwfDocument.from_file(path)
        metadata = ea.extract_projectiles_metadata(doc, "gaara", 524, (), {"sand": {}, "sandMc": {}})
        placements = metadata["attacker_placements"]
        for frame, symbol in [(25, 890), (250, 102), (275, 895), (509, 698),
                              (574, 676), (661, 590), (728, 142)]:
            self.assertEqual(placements["sand"][frame]["sprite_id"], symbol)
        self.assertEqual(placements["sandMc"][56]["sprite_id"], 155)
        defs = {a["sprite_id"]: a for a in metadata["attackers"]}
        self.assertEqual(defs[142]["labels"], {"hit": 38, "boom": 95})
        self.assertNotIn("hit", defs[890]["labels"])
        self.assertFalse(defs[155]["hitboxes_by_frame"])
