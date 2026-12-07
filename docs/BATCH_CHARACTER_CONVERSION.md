# BVN Native Online — Batch Character Conversion & Tier-2 Execution Report

Operational procedure and verified Phase 6A-3 batch conversion results across all **5** Tier-2 additions (`chad`, `deidara_old`, `killerbee`, `naruto_fourTail`, `orochimaru`).

---

## 1. Incremental Pipeline Dry-Run & Dependency Gates

Running:
```sh
.venv/bin/python tools/build_pipeline.py --characters chad,deidara_old,killerbee,naruto_fourTail,orochimaru --dry-run
```
exercises `discover_conversion_specs()` + `analyze_character_dependencies()` without altering live bundles:

| Tier-2 Target | Status (`Phase 6A-3`) | Blocking Mechanics | Partial Mechanics | Conversion Outcome | Notes |
| --- | --- | --- | --- | --- | --- |
| `naruto_fourTail` | **implemented** | `[]` | `["addAttacker", "moveToTarget"]` | **`SUCCESS` (Promoted)** | Completes `naruto -> naruto_oneTail -> naruto_fourTail` chain; `AttackerSpawnParams` offset overrides verified. |
| `chad` | **implemented** | `[]` | `["setHitTarget"]` | **`SUCCESS` (Promoted)** | Exported `fighter/chad.swf` (`sprite 111`); `kj10atm -> 砍技11`, `cbs0atm -> 超必杀1`, `bsatm` verified. |
| `deidara_old` | **implemented** | `[]` | `[]` | **`SUCCESS` (Promoted)** | Exported `fighter/deidara_old.swf` (`sprite 14`); `LegacyOldVariant` preserved cleanly. |
| `killerbee` | **implemented** | `[]` | `["moveToTarget", "setHitTarget"]` | **`SUCCESS` (Promoted)** | Exported `fighter/killerbee.swf` (`sprite 543`); `zh3atm`, `zh20atm`, `moveToTarget(50,0,true)`, `0` transforms verified. |
| `orochimaru` | **implemented** | `[]` | `["addAttacker", "setHitTarget"]` | **`SUCCESS` (Promoted)** | Exported `fighter/orochimaru.swf` (`sprite 463`); `zh1atm` visual bounds & `zzz1`/`snake` empty SWF hitboxes disclosed cleanly. |

> [!NOTE]
> Phase 6A-2 unlocked **all 5** Tier-2 candidates mechanically (`blocking_mechanics = []`) once `setSkill1`, `setSkill2`, `slowDown`, and `moveOnce` landed natively. Note that `ichigo_vizored` (the 6th Tier-2 form) is already ported natively with partial fidelity noted on `moveToTarget` & `setHitTarget`.

---

## 2. Phase 6A-4.1 Tier-3 Pilot Batch Execution (`11 -> 16` Variants)

See [TIER3_PILOT_BATCH.md](./TIER3_PILOT_BATCH.md) and [TIER3_DEPENDENCY_PLAN.md](./TIER3_DEPENDENCY_PLAN.md):
- Converted and promoted **5 unblocked Tier-3 pilots**: `deidara` (`7,202,416` B), `grimmjow` (`3,476,843` B), `naruto_hermit` (`9,271,451` B), `naruto_kurama` (`10,761,455` B), and `renji` (`3,185,035` B).
- `gin` was excluded honestly after script audit detected `moveTarget` (continuous tracking controller queued for Phase 6A-4.2).
- Incremental caching (`PIPELINE_VERSION = "6A-4.1"`) verified bit-identical SHA-256 across 2x `--force` builds, clean incremental skips (`"built": []`), `validate_native_assets.py` (**22/22 OK**), and `0` unsupported events.

## 3. Safeguards Against Broken Batch Runs

- `--tier N` targets all catalog characters of a single complexity tier atomically, gating every entry through `analyze_character_dependencies()` first.
- Failed or blocked entries remain excluded from `generated/characters/` and never leak into `CharacterRegistry`, `MenuSelectionSession`, Random select pools, or peer handshakes.
- Whenever a character uses Partial APIs (`addAttacker`, `moveToTarget`, `setHitTarget`), manual gameplay/AS3 inspection and targeted Rust tests remain mandatory in Phase 6A-4.2 / 6B before promoting it as parity-complete.
