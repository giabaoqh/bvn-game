# BVN Native Online — Character Port: Neji Hyuga (`neji`)

Documentation for Tier-3 fighter `neji` ([tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/neji/`)

- **Catalog Entry**: `id = "neji"`, `name = "日向·宁次"`, `comic_type = 1` (Naruto), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/neji.swf"`, `start_frame = 1`, `action_sprite_id = 552`.
- **Movement & Defense Stats**: `speed = 8` (`2048` Q24.8), `jump_power = 15`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`.
- **Converted Bundle (`2,691,737` bytes, `13` files, gameplay fingerprint `dc6230521233cbca`)**:
  - `39` animation clips (`1216` timeline frames, `0` unsupported events, `50` static test cases).
  - `1` projectile (`zh1atm`).
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[neji] OK`).

---

## 2. Verified Phase 6A-4.3 Mechanics & Parity

- Full melee, `zh1atm` projectile, `setSkill1/2`, and Tier-3 state/hit-confirmation mechanics converted cleanly (`unsupported = 0`).
- Parity report: [generated/reports/neji_parity_report.json](../generated/reports/neji_parity_report.json) (`53/54 PASS`, `1 PENDING` `original_runtime_trace`).
