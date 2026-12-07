# BVN Native Online — Character Port: Madara Uchiha (`madara`)

Documentation for Tier-3 fighter `madara` ([tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/madara/`)

- **Catalog Entry**: `id = "madara"`, `name = "宇智波·斑"`, `comic_type = 1` (Naruto), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/madara.swf"`, `start_frame = 1`, `action_sprite_id = 252`.
- **Movement & Defense Stats**: `speed = 14` (`3584` Q24.8), `jump_power = 16`, `heavy = 4`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`.
- **Converted Bundle (`85,089,427` bytes, `52` files, gameplay fingerprint `944bf1fc6e180d08`)**:
  - `42` animation clips (`1348` timeline frames, `0` unsupported events, `45` static test cases).
  - `5` projectiles (`tzatm`, `zh12atm`, `zh1atm`, `zh3atm`, `kbsatm`).
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[madara] OK`).

---

## 2. Verified Phase 6A-4.3 Mechanics & Parity

- Deterministic extraction of all `5` projectile definitions (`tzatm`, `zh12atm`, `zh1atm`, `zh3atm`, `kbsatm`) and high-resolution multi-page atlases (`52` files) verified without unsupported AS3 calls.
- Parity report: [generated/reports/madara_parity_report.json](../generated/reports/madara_parity_report.json) (`48/49 PASS`, `1 PENDING` `original_runtime_trace`).
