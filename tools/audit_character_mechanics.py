"""Deterministic per-variant combat mechanics & porting tier matrix generator."""

from __future__ import annotations

import argparse
import json
import pathlib
import sys

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import audit_character_roster as roster_mod
import swf_abc
import swf_timeline

REPO_ROOT = TOOLS_DIR.parent
DEFAULT_IMPORTED = REPO_ROOT / "imported" / "assets"
DEFAULT_EXPORTED = REPO_ROOT / "exported"
DEFAULT_GENERATED = REPO_ROOT / "generated"

# Canonical mapping from AS3 combat/controller APIs -> Native simulation status
MECHANIC_SPECS: dict[str, dict] = {
    "setAttack": {"subsystem": "CancelWindows::attack", "status": "Supported", "tier_weight": 1},
    "setZhao1": {"subsystem": "CancelWindows::zhao1", "status": "Supported", "tier_weight": 1},
    "setZhao2": {"subsystem": "CancelWindows::zhao2", "status": "Supported", "tier_weight": 1},
    "setZhao3": {"subsystem": "CancelWindows::zhao3", "status": "Supported", "tier_weight": 1},
    "setBisha": {"subsystem": "CancelWindows::bisha", "status": "Supported", "tier_weight": 1},
    "setBishaUP": {"subsystem": "CancelWindows::bisha_up", "status": "Supported", "tier_weight": 1},
    "setBishaSUPER": {"subsystem": "CancelWindows::bisha_super", "status": "Supported", "tier_weight": 1},
    "setAttackAIR": {"subsystem": "CancelWindows::attack_air", "status": "Supported", "tier_weight": 1},
    "setSkillAIR": {"subsystem": "CancelWindows::skill_air", "status": "Supported", "tier_weight": 1},
    "setDash": {"subsystem": "CancelWindows::dash", "status": "Supported", "tier_weight": 1},
    "setJump": {"subsystem": "CancelWindows::jump", "status": "Supported", "tier_weight": 1},
    "setAirMove": {"subsystem": "CancelWindows::air_move", "status": "Supported", "tier_weight": 1},
    "setSteelBody": {"subsystem": "FighterSimState::is_steel_body", "status": "Supported", "tier_weight": 1},
    "setTouchFloor": {"subsystem": "FighterSimState::touch_floor_action", "status": "Supported", "tier_weight": 1},
    "setCross": {"subsystem": "FighterSimState::is_cross", "status": "Supported", "tier_weight": 1},
    "setDirectToTarget": {"subsystem": "FighterSimState::facing_right", "status": "Supported", "tier_weight": 1},
    "moveToTarget": {"subsystem": "TypedAnimationEvent::MoveToTarget + AttackerCommandAction::MoveToTarget", "status": "Supported", "tier_weight": 1},
    "fire": {"subsystem": "Projectiles (SkillEntityKind::Projectile)", "status": "Supported", "tier_weight": 2},
    "addAttacker": {"subsystem": "Attackers (SkillEntityKind::Attacker)", "status": "Partial", "tier_weight": 2},
    "setHitTarget": {"subsystem": "FighterSimState::hit_target_action + SkillEntityState::hit_target_checker (*ckm / *atm)", "status": "Supported", "tier_weight": 2},
    "slowDown": {"subsystem": "MatchSimState::trigger_slow_down (GameCtrl::slow)", "status": "Supported", "tier_weight": 2},
    "setSkill1": {"subsystem": "CancelWindows::skill1", "status": "Supported", "tier_weight": 1},
    "setSkill2": {"subsystem": "CancelWindows::skill2", "status": "Supported", "tier_weight": 1},
    "moveOnce": {"subsystem": "TypedAnimationEvent::MoveOnce", "status": "Supported", "tier_weight": 2},
    "moveTarget": {"subsystem": "TypedAnimationEvent::MoveTarget + MoveTargetState", "status": "Supported", "tier_weight": 3},
    "doWanKai": {"subsystem": "Transformation (DoWanKai)", "status": "Supported", "tier_weight": 3},
    "justHit": {"subsystem": "ConditionExpr::JustHit (fighter + attacker + defense guard)", "status": "Supported", "tier_weight": 3},
    "justHitToPlay": {"subsystem": "TypedAnimationEvent::JustHitToPlay", "status": "Supported", "tier_weight": 3},
    "getTargetState": {"subsystem": "ConditionExpr::TargetStateCmp + FighterActionState + HitVoOverride", "status": "Supported", "tier_weight": 3},
    "targetInRange": {"subsystem": "ConditionExpr::TargetInRange + Q24.8 range check", "status": "Supported", "tier_weight": 3},
    "setBishaAIR": {"subsystem": "CancelWindows::bisha_air + air super input", "status": "Supported", "tier_weight": 3},
    "getAttacker": {"subsystem": "ConditionExpr::HasAttacker + BindAttackerAlias + AttackerControl", "status": "Supported", "tier_weight": 4},
    "setHurtAction": {"subsystem": "Counter / hurtAction intercept (`FighterActionState=16`)", "status": "Supported", "tier_weight": 4},
    "addHpPercent": {"subsystem": "Healing / fractional HP restoration (`TypedAnimationEvent::AddHpPercent`)", "status": "Supported", "tier_weight": 4},
    "loseHp": {"subsystem": "Self-damage / gate HP drain (`TypedAnimationEvent::LoseHp` + `FighterHpCmp`)", "status": "Supported", "tier_weight": 4},
    "loseEnergy": {"subsystem": "Energy drain (`TypedAnimationEvent::LoseEnergy` -> `use_energy`)", "status": "Supported", "tier_weight": 4},
    "getEnergy": {"subsystem": "ConditionExpr::FighterEnergyCmp (getEnergy() query)", "status": "Supported", "tier_weight": 4},
    "getEnergyOverload": {"subsystem": "ConditionExpr::FighterEnergyOverload (getEnergyOverload())", "status": "Supported", "tier_weight": 4},
    "setTargetVelocity": {"subsystem": "TypedAnimationEvent::SetTargetVelocity + AttackerCommandAction", "status": "Supported", "tier_weight": 4},
    "setTargetDamping": {"subsystem": "TypedAnimationEvent::SetTargetDamping + AttackerCommandAction", "status": "Supported", "tier_weight": 4},
    "stopFollowTarget": {"subsystem": "AttackerCommandAction::StopFollowTarget (detach follow_target)", "status": "Supported", "tier_weight": 4},
    "setAllAct": {"subsystem": "TypedAnimationEvent::SetAllAct (bulk cancel-window unlock)", "status": "Supported", "tier_weight": 4},
    "setCrossMap": {"subsystem": "SkillEntityState::allow_cross_x / allow_cross_bottom", "status": "Supported", "tier_weight": 4},
    "hurtFly": {"subsystem": "TypedAnimationEvent::HurtFly -> FighterActionState::HurtFly", "status": "Supported", "tier_weight": 4},
    "speedUp": {"subsystem": "TypedAnimationEvent::SpeedUp + FighterSimState::speed_buff_*", "status": "Supported", "tier_weight": 4},
    "main_mc_gotoAndStop": {"subsystem": "InternalStanceDef + TypedAnimationEvent::SwitchInternalStance (sasuke_susanoo)", "status": "Supported", "tier_weight": 4},
}


def _exported_dir_for_character(exported_root: pathlib.Path, fid: str, url: str) -> pathlib.Path | None:
    stem = pathlib.Path(url).stem
    for cand in (fid, stem):
        d = exported_root / cand / "scripts"
        if d.is_dir():
            return d
    return None


def _collect_nested_sprite_symbols(
    doc: swf_timeline.SwfDocument,
    root_cid: int,
    visited: set[int] | None = None,
) -> set[str]:
    """Collect symbol short-names of child sprites reachable from `root_cid`."""
    if visited is None:
        visited = set()
    if root_cid in visited or root_cid not in doc.sprites:
        return set()
    visited.add(root_cid)
    names: set[str] = set()
    sym = doc.symbols.get(root_cid, "")
    if sym:
        names.add(sym.split(".")[-1])
    for fr in doc.sprites[root_cid].frames:
        for e in fr.values():
            if e.character_id in doc.sprites and e.character_id not in visited:
                names |= _collect_nested_sprite_symbols(doc, e.character_id, visited)
    return names


def build_mechanics_audit(
    imported_root: pathlib.Path = DEFAULT_IMPORTED,
    exported_root: pathlib.Path = DEFAULT_EXPORTED,
    generated_root: pathlib.Path = DEFAULT_GENERATED,
) -> dict:
    catalog, _ = roster_mod.build_roster_audit(imported_root, generated_root)

    swf_docs: dict[str, swf_timeline.SwfDocument] = {}
    swf_abcs: dict[str, dict[str, swf_abc.ClassAbcSummary]] = {}

    def get_swf(url: str) -> tuple[swf_timeline.SwfDocument, dict[str, swf_abc.ClassAbcSummary]]:
        if url not in swf_docs:
            p = imported_root / url
            swf_docs[url] = swf_timeline.SwfDocument.from_file(p)
            swf_abcs[url] = swf_abc.parse_swf_abc(p)
        return swf_docs[url], swf_abcs[url]

    targets: list[dict] = list(catalog["playable_fighters"])
    for u in catalog["unlinked_fighter_swfs"]:
        targets.append(
            {
                "id": u["id"],
                "name": f"{u['id']} (Unused SWF)",
                "comic_type": -1,
                "url": u["url"],
                "action_sprite_id": u["action_sprite_id"],
                "action_sprite_symbol": u["action_sprite_symbol"],
                "category": "unused_unlinked_swf",
                "native_status": "not_ported",
                "transformation_targets": [],
            }
        )
    # Include sasuke_susanoo internal Susanoo form (main_mc frame 3)
    if "fighter/sasuke_susanoo.swf" in [t["url"] for t in targets]:
        sdoc, _ = get_swf("fighter/sasuke_susanoo.swf")
        holder_cid, fmap = roster_mod._map_main_mc_frames(sdoc, roster_mod._find_action_sprites(sdoc))
        if 3 in fmap:
            s3 = fmap[3]
            targets.append(
                {
                    "id": "sasuke_susanoo::form_susanoo",
                    "name": "Susanoo Stance (Internal Form)",
                    "comic_type": 1,
                    "url": "fighter/sasuke_susanoo.swf",
                    "action_sprite_id": s3,
                    "action_sprite_symbol": sdoc.symbols.get(s3, ""),
                    "category": "in_match_internal_form",
                    "native_status": "not_ported",
                    "transformation_targets": ["sasuke_susanoo"],
                }
            )

    audited_chars: list[dict] = []
    mechanic_frequency: dict[str, int] = {k: 0 for k in MECHANIC_SPECS}

    for item in sorted(targets, key=lambda x: x["id"]):
        fid = item["id"]
        url = item["url"]
        doc, abcs = get_swf(url)
        sym = item.get("action_sprite_symbol") or ""
        cls_short = sym.split(".")[-1] if sym else ""
        cls_summary = abcs.get(cls_short)
        main_mc_summary = abcs.get("main_mc")

        action_cid = item.get("action_sprite_id")
        sp = doc.sprites.get(action_cid) if action_cid is not None else None
        labels = sorted(set(sp.labels.values())) if sp else []

        called: set[str] = set()
        if cls_summary:
            called |= cls_summary.called_methods
        if action_cid is not None:
            # Include child projectile/attacker/effect sprite classes referenced in this form's tree,
            # excluding AI decision scripts (`AI面*`) and sibling form action sprites.
            nested_names = _collect_nested_sprite_symbols(doc, action_cid)
            for cname in nested_names:
                if cname != cls_short and not cname.startswith("AI"):
                    csum = abcs.get(cname)
                    if csum:
                        called |= csum.called_methods
            # Also scan non-action, non-AI attacker/projectile classes in single-form SWFs (spawned dynamically via addAttacker/fire)
            sibling_forms = {
                (doc.symbols.get(cid, "").split(".")[-1])
                for cid in roster_mod._find_action_sprites(doc)
            }
            if len(sibling_forms) <= 1:
                for cname, csum in abcs.items():
                    if cname not in sibling_forms and not cname.startswith(("AI", "bsface", "main_mc")):
                        called |= csum.called_methods
        # Check exported .as file if present on disk for higher confidence
        exp_dir = _exported_dir_for_character(exported_root, fid, url)
        evidence_source = "swf_class_abc"
        confidence = "medium"
        review_required = False
        if cls_summary is None:
            evidence_source = "swf_level_abc_fallback"
            confidence = "low"
            review_required = True
            for v in abcs.values():
                called |= v.called_methods
        elif exp_dir is not None:
            # Verify specific sprite script if decompiled
            cand = list(exp_dir.rglob(f"{cls_short}.as"))
            if cand:
                evidence_source = "decompiled_as3+abc"
                confidence = "high"
                txt = cand[0].read_text(encoding="utf-8", errors="replace")
                for key in MECHANIC_SPECS:
                    if f".{key}(" in txt or f"{key}(" in txt:
                        called.add(key)
        if cls_summary and cls_summary.decode_errors > 0 and evidence_source == "swf_class_abc":
            # Dead-code obfuscation existed in some frames of this class; flag for manual verify during porting
            review_required = True

        # Detect reversible main_mc gotoAndStop (sasuke_susanoo internal stance swap)
        if fid in ("sasuke_susanoo", "sasuke_susanoo::form_susanoo"):
            called.add("main_mc_gotoAndStop")

        detected_mechanics = sorted(k for k in MECHANIC_SPECS if k in called)
        # Note: catch labels indicate throw support (`摔1`/`摔2`)
        has_catch = ("摔1" in labels) or ("摔2" in labels)
        has_air_bisha = ("setBishaAIR" in called) or ("空中必杀" in labels) or ("跳必杀" in labels)
        if "空中必杀" in labels or "跳必杀" in labels:
            if "setBishaAIR" not in detected_mechanics and "setBishaAIR" in (main_mc_summary.called_methods if main_mc_summary else set()):
                detected_mechanics = sorted(set(detected_mechanics) | {"setBishaAIR"})

        for m in detected_mechanics:
            mechanic_frequency[m] = mechanic_frequency.get(m, 0) + 1

        # Classify unsupported & partial items cleanly
        unsupported = [m for m in detected_mechanics if MECHANIC_SPECS[m]["status"] == "Unsupported"]
        partial = [m for m in detected_mechanics if MECHANIC_SPECS[m]["status"] == "Partial"]

        # Tier assignment based on highest structural dependency weight (excluding universal setSkill1/2/slowDown minor parity)
        structural_weights = [
            MECHANIC_SPECS[m]["tier_weight"]
            for m in detected_mechanics
            if m not in ("setSkill1", "setSkill2", "slowDown")
        ]
        max_w = max(structural_weights) if structural_weights else 1
        # Promote multi-stage / transformation targets if character has transformation_targets
        if item.get("transformation_targets") and max_w < 3:
            max_w = 3
        tier_names = {
            1: "Tier 1 — Core Melee / Standard Clips",
            2: "Tier 2 — Projectiles, Attackers & Hit-Branches",
            3: "Tier 3 — Transformations, Aerial Bisha & State Queries",
            4: "Tier 4 — Custom State Machines, Counters & Resources",
        }

        audited_chars.append(
            {
                "id": fid,
                "name": item["name"],
                "comic_type": item["comic_type"],
                "category": item["category"],
                "native_status": item["native_status"],
                "action_sprite_symbol": sym or None,
                "label_count": len(labels),
                "has_catch": has_catch,
                "has_air_bisha": has_air_bisha,
                "has_transformation": bool(item.get("transformation_targets")),
                "transformation_targets": item.get("transformation_targets", []),
                "detected_mechanics": detected_mechanics,
                "partial_mechanics": partial,
                "unsupported_mechanics": unsupported,
                "porting_tier": max_w,
                "porting_tier_label": tier_names[max_w],
                "evidence_source": evidence_source,
                "confidence": confidence,
                "review_required": review_required,
            }
        )

    tier_counts = {
        f"tier_{t}": sum(1 for c in audited_chars if c["porting_tier"] == t)
        for t in (1, 2, 3, 4)
    }
    mechanic_summary = [
        {
            "mechanic": m,
            "native_subsystem": spec["subsystem"],
            "status": spec["status"],
            "tier_weight": spec["tier_weight"],
            "variant_count": mechanic_frequency[m],
        }
        for m, spec in sorted(MECHANIC_SPECS.items(), key=lambda kv: (-mechanic_frequency[kv[0]], kv[0]))
    ]

    return {
        "schema_version": 1,
        "summary": {
            "audited_forms_total": len(audited_chars),
            "tier_counts": tier_counts,
            "supported_mechanics_count": sum(1 for v in MECHANIC_SPECS.values() if v["status"] == "Supported"),
            "partial_mechanics_count": sum(1 for v in MECHANIC_SPECS.values() if v["status"] == "Partial"),
            "unsupported_mechanics_count": sum(1 for v in MECHANIC_SPECS.values() if v["status"] == "Unsupported"),
        },
        "mechanic_coverage": mechanic_summary,
        "characters": audited_chars,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Audit mechanics coverage & porting tiers across all BVN 3.5 characters.")
    parser.add_argument("--imported", type=pathlib.Path, default=DEFAULT_IMPORTED)
    parser.add_argument("--exported", type=pathlib.Path, default=DEFAULT_EXPORTED)
    parser.add_argument("--generated", type=pathlib.Path, default=DEFAULT_GENERATED)
    parser.add_argument("--out-dir", type=pathlib.Path, default=DEFAULT_GENERATED / "catalog")
    args = parser.parse_args()

    report = build_mechanics_audit(args.imported, args.exported, args.generated)
    args.out_dir.mkdir(parents=True, exist_ok=True)
    out_path = args.out_dir / "mechanics_matrix.json"
    out_path.write_text(json.dumps(report, indent=2, ensure_ascii=False, sort_keys=True) + "\n", encoding="utf-8")

    s = report["summary"]
    print(f"Mechanics audit OK: {s['audited_forms_total']} forms audited, tiers={s['tier_counts']}")


if __name__ == "__main__":
    main()
