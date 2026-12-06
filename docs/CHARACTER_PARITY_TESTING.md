# BVN Native Online — Character Parity Testing & Verification Framework

Systematic verification workflow bridging static ActionScript 3 evidence, deterministic Rust simulation tests, and honest Flash runtime status ([tools/generate_character_test_cases.py](file:///home/giabaoqh/Projects/bvn-native/tools/generate_character_test_cases.py), [tools/verify_character_parity.py](file:///home/giabaoqh/Projects/bvn-native/tools/verify_character_parity.py)).

---

## 1. Evidence & Honest Classification Policy

`verify_character_parity.py` emits structured JSON reports under `generated/reports/<cid>_parity_report.json` with strict `evidence_type` labels:
- `original_timeline_config`: verified directly against extracted SWF frame labels, `main_mc.as` movement stats, and `SkillDef` hit parameters.
- `static_as3_analysis`: verified by matching `animations.json` events (`setSkill1`, `setSkill2`, `slowDown`, `endAct`, `moveOnce`, `justHitToPlay`, `setSteelBody`, etc.) to `FighterMcCtrler.as` / `EffectCtrl.as` semantics.
- `native_automated_test`: runtime execution checks in `tests/phase6a2_*.rs` verifying combos, cancels, time dilation, GGRS `SyncTestSession`, and dual-process UDP synchronization.
- `original_runtime_comparison`: **always reported honestly as `"PENDING"`** (`"Original Runtime Comparison Pending"`) on Linux native builds where running Flash/Ruffle runtime is prohibited by [AGENTS.md](../AGENTS.md).

---

## 2. Usage

```sh
# Generate data-driven parity test cases from a converted character bundle
.venv/bin/python tools/generate_character_test_cases.py generated/characters/ikkaku --out generated/reports/ikkaku_test_cases.json

# Run parity report verification against native suite results
.venv/bin/python tools/verify_character_parity.py ikkaku --native-suite "tests/phase6a2_ikkaku.rs" --out generated/reports/ikkaku_parity_report.json
```

Both scripts exit non-zero if `validate_character_dir(..., require_phase4c=True)` fails or if any clip contains unmapped `EventCategory::Unsupported` / `_unsupported` events.
