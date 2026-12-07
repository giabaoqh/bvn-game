# BVN Native Online — Character Port: Ichigo Kurosaki [Zero] (`ichigo_zero`)

Documentation for Tier-3 base fighter `ichigo_zero` ([tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs), [tests/phase6a4_3_transformations.rs](../tests/phase6a4_3_transformations.rs), [tests/phase6a4_3_rollback.rs](../tests/phase6a4_3_rollback.rs)), completing the full 3-stage `ichigo_zero -> ogihci -> ogihci_bankai` chain.

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/ichigo_zero/`)

- **Catalog Entry**: `id = "ichigo_zero"`, `name = "黑崎·一护 零段"`, `comic_type = 0` (Bleach), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/ichigo_zero.swf"`, `start_frame = 1`, `action_sprite_id = 197`, `transformations = ["ogihci"]`.
- **Movement & Defense Stats**: `speed = 7` (`1792` Q24.8), `jump_power = 15`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 0`.
- **Converted Bundle (`1,934,836` bytes, `13` files, gameplay fingerprint `d996c9b495a49f7b`)**:
  - `39` animation clips (`878` timeline frames, `0` unsupported events, `42` static test cases).
  - `1` projectile (`zh1atm`).
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[ichigo_zero] OK`).

---

## 2. Verified Phase 6A-4.3 Mechanics & Transformation Chain

- **Full 3-Stage Chain**: In-match `doWanKai(0)` transitions `ichigo_zero -> ogihci` (`Variant("ogihci")` already converted in Phase 6A-4.2) and `ogihci -> ogihci_bankai` cleanly, verified with both eager and lazy closure loading ([tests/phase6a4_3_transformations.rs](../tests/phase6a4_3_transformations.rs)).
- Verified in 3600f GGRS rollback & Release dual-process LAN (`ichigo_zero vs byakuya @ desert`, `hash = 0x284616ff1cfb141c`).
- Parity report: [generated/reports/ichigo_zero_parity_report.json](../generated/reports/ichigo_zero_parity_report.json) (`45/46 PASS`, `1 PENDING` `original_runtime_trace`).
