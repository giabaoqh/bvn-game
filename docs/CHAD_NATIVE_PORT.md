# BVN Native Online — Character Port: Yasutora Sado (`chad`)

Documentation for Tier-2 heavy striker `chad` ([tests/phase6a3_tier2_mechanics.rs](../tests/phase6a3_tier2_mechanics.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/chad/`)

- **Catalog Entry**: `id = "chad"`, `name = "茶渡·泰虎"`, `comic_type = 0` (Bleach), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/chad.swf"`, `action_sprite_id = 111`, `transformations = []`.
- **Movement & Defense Stats**:
  - `speed = 6` (`1536` Q24.8), `jump_power = 15`, `heavy = 6`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`
- **Converted Bundle (`4,137,156` bytes, `14` files)**:
  - `42` animation clips (`1183` timeline frames, `0` unsupported events)
  - `23` skills (`bsatm` projectile with `hp = 500`, `hold = 3`, `x = {start: 30, add: -0.3, min: 15}`)
  - `0` attackers; SHA-256 bit-identical across `--force` rebuilds; `validate_native_assets.py` PASS.

---

## 2. Verified Mechanics & Combat Notes

- **`setHitTarget` Chains & `FighterMcCtrler::doAction` Velocity Stop**:
  - `砍技1` (`S+J`): activates `setHitTarget("kj10atm", "砍技11")` at frame `247`, transitioning into `"砍技11"` (`setZhao1`, `setSkill2`, `setBisha`, `setBishaSUPER` cancel windows).
  - `超必杀` (`S+I`, `Qi = 300`): activates `setSteelBody(true, true)` and `setHitTarget("cbs0atm", "超必杀1")` at frame `742`; on whiff advances cleanly to `"超必杀0"` recovery; on connect stops velocity via `doAction` so `cbsatm` (`frame 772`) and `cbs1atm` (`frame 782`) connect reliably.
- **Armored Specials & Projectile**:
  - `招1` enables `setSteelBody(true)` armor frames (`frame 321`).
  - `招3` frame `441` resolves obfuscated `_temp_94` -> `damping(1, 1)`.
  - `必杀` (`bsatm`) spawns high-HP (`500`) energy blast projectile cleanly.
- **Verification**:
  - [tests/phase6a3_tier2_mechanics.rs](../tests/phase6a3_tier2_mechanics.rs): `2/2 PASS`.
  - [tests/phase6a3_tier2_rollback.rs](../tests/phase6a3_tier2_rollback.rs): GGRS `SyncTestSession` (`chad vs ikkaku`, `chad vs chad`) `dist = 2, 4, 7` zero desyncs.
  - Dual-process 3600f UDP LAN (`naruto_fourTail vs chad`, `desert`): `hash = 0x816a9ff5dc93f4a0`, `confirmed = 3601`, `desyncs = 0`.
  - Parity report: [generated/reports/chad_parity_report.json](../generated/reports/chad_parity_report.json) (`52` static checks PASS, Flash runtime comparison `PENDING`).
