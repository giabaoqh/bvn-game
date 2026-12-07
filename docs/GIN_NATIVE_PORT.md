# BVN Native Online — Character Port: Gin Ichimaru (`gin`)

Documentation for Tier-3 fighter `gin` ([tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs), [tests/phase6a4_3_advanced_mechanics.rs](../tests/phase6a4_3_advanced_mechanics.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/gin/`)

- **Catalog Entry**: `id = "gin"`, `name = "市丸·银"`, `comic_type = 0` (Bleach), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/gin.swf"`, `start_frame = 1`, `action_sprite_id = 171`.
- **Movement & Defense Stats**: `speed = 10` (`2560` Q24.8), `jump_power = 16`, `heavy = 2`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 0`.
- **Converted Bundle (`3,263,021` bytes, `14` files, gameplay fingerprint `4119a969cc3b48a6`)**:
  - `40` animation clips (`1226` timeline frames, `0` unsupported events, `51` static test cases).
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[gin] OK`).

---

## 2. Verified Phase 6A-4.3 Mechanics & Parity

- Uses deterministic `moveTarget` opponent positioning alongside core Tier-3 cancel windows and conditional frame events without unsupported event leaks (`unsupported = 0`).
- Deterministic validation: [tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs) 43-variant smoke simulation + parity checks PASS.
- Parity report: [generated/reports/gin_parity_report.json](../generated/reports/gin_parity_report.json) (`54/55 PASS`, `1 PENDING` `original_runtime_trace`).
