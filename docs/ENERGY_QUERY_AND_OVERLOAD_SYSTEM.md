# BVN Native Online — Energy Query & Energy Overload System

Deterministic implementation of ActionScript 3 `getEnergy()`, `getEnergyOverload()`, `energy_overload` recovery (`30 * FP_SCALE` boundary), and fractional energy regeneration in [src/simulation/mod.rs](../src/simulation/mod.rs), [src/assets.rs](../src/assets.rs), and [tools/extract_animations.py](../tools/extract_animations.py).

---

## 1. Original AS3 Semantics (`FighterMain.as` & `FighterCtrler.as`)

- **`getEnergy()` (`FighterCtrler.as`)**: Returns current fighter energy (`energy_fp / FP_SCALE`, Q24.8 `FP_SCALE = 256`). Extracted into `ConditionExpr::FighterEnergyCmp { op, value_fp }` supporting both `$fighter_ctrler.energy` property reads and `$fighter_ctrler.getEnergy()` calls, including `§§push` / `_temp_N` stack expressions and negative `addEnergy(-N)` costs (`sasuke_susanoo` stance transitions).
- **`getEnergyOverload()` & `FighterMain.as` Recovery Rule**:
  - `energy_overload` activates when `energy_fp` drains below threshold during high-cost energy actions (`loseEnergy`, `addEnergy(-N)`) and stays `true` until natural energy regeneration (`energy_add_gap`) recovers **strictly above** `30 * FP_SCALE` (`7680` raw Q24.8 units).
  - Extracted as `ConditionExpr::FighterEnergyOverload` (zero arbitrary scripts), evaluated identically during live play and GGRS rollbacks (`state_hash()` includes `energy_fp`, `energy_overload`, and `energy_add_gap`).
- **Stance & Guard Interactions**:
  - Entering `sasuke_susanoo` stance `3` checks `!FighterEnergyOverload` / `energy > 30 * FP_SCALE`; if exhausted mid-fight (`energy < 20 * FP_SCALE` or `energy_overload`), stance `3` `站立` and `enter_events` automatically return `main_mc` to base frame `2`.
  - Under overload or guard break, steel-body hyper-armor cleanly yields without softlock.

---

## 2. Extraction & Rollback Verification

- `tools/extract_animations.py` parses `getEnergy()`, `!getEnergyOverload()`, `getEnergyOverload()`, and `addEnergy(-N)` (`sasuke_susanoo` and all Batch-3 scripts, `unknown_conds = 0`).
- Integration suites [tests/phase6a5_3_energy.rs](../tests/phase6a5_3_energy.rs) (`energy_cmp_boundaries_and_conditional_drain_match_as3`, `energy_drain_does_not_double_execute_under_ggrs_rollback`) and [tests/phase6a5_3_energy_overload.rs](../tests/phase6a5_3_energy_overload.rs) (`overload_activation_threshold_recovery_at_30_and_hash_sensitivity`, `rollback_converges_through_overload_activation_and_recovery` at `check_distance = 8`) verify zero double-drain across resimulation.
