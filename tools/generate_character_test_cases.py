"""Generate deterministic machine-readable character parity test specs from original & native metadata."""

from __future__ import annotations

import argparse
import json
import pathlib
import sys

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))


def build_character_test_cases(char_dir: pathlib.Path) -> dict:
    """Derive deterministic parity test cases from converted character.json and animations.json."""
    ch = json.loads((char_dir / "character.json").read_text(encoding="utf-8"))
    an = json.loads((char_dir / "animations.json").read_text(encoding="utf-8"))
    cid = ch["id"]
    clips_by_label = {c["label"]: c for c in an.get("clips", [])}
    skills_by_id = {s["id"]: s for s in ch.get("skills", [])}

    cases: list[dict] = [
        {
            "test_case": f"{cid}_movement_stats",
            "mechanic": "initialization_and_movement_stats",
            "evidence_type": "original_timeline_config",
            "original_evidence": f"{ch.get('source_swf')} main_mc.as frame{ch.get('root_frame')}",
            "expected": {
                "speed": ch["movement"]["speed"],
                "jump_power": ch["movement"]["jump_power"],
                "heavy": ch["movement"]["heavy"],
                "defense_type": ch["defense_type"],
            },
        }
    ]

    for lbl in ("站立", "走", "起跳", "跳", "落地", "瞬步", "防御"):
        if lbl in clips_by_label:
            cl = clips_by_label[lbl]
            cases.append(
                {
                    "test_case": f"{cid}_clip_{lbl}",
                    "mechanic": f"core_state_clip:{lbl}",
                    "evidence_type": "original_timeline_config",
                    "original_evidence": f"sprite {ch['sprite_id']} frames {cl['start_frame']}..{cl['end_frame']}",
                    "expected": {
                        "start_frame": cl["start_frame"],
                        "end_frame": cl["end_frame"],
                        "loop_behavior": cl["loop_behavior"],
                    },
                }
            )

    # Cancel window & combo chain cases
    for cl in an.get("clips", []):
        for ev in cl.get("events", []):
            m = ev.get("method")
            if m in (
                "setAttack", "setSkill1", "setSkill2", "setZhao1", "setZhao2", "setZhao3",
                "setBisha", "setBishaUP", "setBishaSUPER", "setBishaAIR", "setSteelBody",
                "setCatch1", "setCatch2", "setHurtAction", "addHpPercent", "loseHp", "loseEnergy",
                "endAct", "setTouchFloor", "setHitVoField", "moveTarget", "setActionSlot", "setTargetApplyG",
            ) or ev.get("condition") is not None:
                expected_obj = {
                    "clip_label": cl["label"],
                    "frame": ev["frame"],
                    "args": ev.get("args", []),
                }
                if ev.get("condition") is not None:
                    expected_obj["condition"] = ev["condition"]
                cases.append(
                    {
                        "test_case": f"{cid}_ev_{cl['label']}_{ev['frame']}_{m}",
                        "mechanic": m if ev.get("condition") is None else f"conditional:{m}",
                        "evidence_type": "static_as3_analysis",
                        "original_evidence": f"clip '{cl['label']}' frame {ev['frame']}: ${ev['controller']}.{m}({ev.get('args', [])})",
                        "expected": expected_obj,
                    }
                )

    # SlowDown & HitVO properties on skills
    for sid, sk in sorted(skills_by_id.items()):
        if sk.get("slowDown", 0):
            cases.append(
                {
                    "test_case": f"{cid}_slowdown_{sid}",
                    "mechanic": "slowDown",
                    "evidence_type": "static_as3_analysis",
                    "original_evidence": f"defineAction('{sid}').slowDown={sk['slowDown']} -> EffectCtrl.slowDown(1.5, {int(round(float(sk['slowDown']) * 1000))}ms)",
                    "expected": {
                        "skill_id": sid,
                        "slow_down_ms": int(round(float(sk["slowDown"]) * 1000)),
                        "rate": 1.5,
                    },
                }
            )

    return {
        "schema_version": 1,
        "character_id": cid,
        "test_cases": cases,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate character parity test cases from converted bundle.")
    parser.add_argument("char_dir", type=pathlib.Path, help="Converted character bundle directory.")
    parser.add_argument("--out", type=pathlib.Path, default=None, help="Output JSON path.")
    args = parser.parse_args()
    doc = build_character_test_cases(args.char_dir)
    if args.out is not None:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(doc, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    else:
        print(json.dumps(doc, ensure_ascii=False, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
