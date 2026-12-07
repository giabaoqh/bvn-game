# BVN Native Online — Character Port: Uryuu Ishida (`uryuu`)

Documentation for Tier-3 base fighter `uryuu` ([tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs), [tests/phase6a4_3_transformations.rs](../tests/phase6a4_3_transformations.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/uryuu/`)

- **Catalog Entry**: `id = "uryuu"`, `name = "石田·雨龙"`, `comic_type = 0` (Bleach), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/uryuu.swf"`, `start_frame = 1`, `action_sprite_id = 294`, `transformations = ["uryuu_ginreigojiaku"]`.
- **Movement & Defense Stats**: `speed = 10` (`2560` Q24.8), `jump_power = 15`, `heavy = 2`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`.
- **Converted Bundle (`5,573,157` bytes, `15` files, gameplay fingerprint `102c59108dbb7279`)**:
  - `37` animation clips (`1073` timeline frames, `0` unsupported events, `35` static test cases).
  - `8` projectiles (`tkatm`, `tzatm`, `k1atm`, `k2atm`, `k3atm`, `k32atm`, `k31atm`, `zh1atm`), `1` attacker (`jian`).
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[uryuu] OK`).

---

## 2. Verified Phase 6A-4.3 Mechanics & Tier-4 Boundary

- Extracts all `8` bow projectile variants and `jian` attacker cleanly (`unsupported = 0`).
- Awakening target `uryuu_ginreigojiaku` (`stopFollowTarget`, Tier-4) remains unloaded by scope; startup logs an honest non-fatal warning (`[asset-warning]`).
- Parity report: [generated/reports/uryuu_parity_report.json](../generated/reports/uryuu_parity_report.json) (`38/39 PASS`, `1 PENDING` `original_runtime_trace`).
