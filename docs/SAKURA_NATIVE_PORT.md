# BVN Native Online — Character Port: Sakura Haruno (`sakura`)

Documentation for Tier-3 fighter `sakura` ([tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/sakura/`)

- **Catalog Entry**: `id = "sakura"`, `name = "春野·樱"`, `comic_type = 1` (Naruto), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/sakura.swf"`, `start_frame = 1`, `action_sprite_id = 421`.
- **Movement & Defense Stats**: `speed = 9` (`2304` Q24.8), `jump_power = 15`, `heavy = 2`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`.
- **Converted Bundle (`2,681,242` bytes, `13` files, gameplay fingerprint `1f44f0bd0a1b21a1`)**:
  - `44` animation clips (`1162` timeline frames, `0` unsupported events, `49` static test cases).
  - `4` projectiles (`zh1atm`, `zh3atm`, `zh31atm`, `zh32atm`), `1` attacker (`stone`).
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[sakura] OK`).

---

## 2. Verified Phase 6A-4.3 Mechanics & Parity

- Extracts multi-stage projectiles (`zh1atm`, `zh3atm`, `zh31atm`, `zh32atm`) and independent attacker `stone` deterministically (`unsupported = 0`).
- Parity report: [generated/reports/sakura_parity_report.json](../generated/reports/sakura_parity_report.json) (`52/53 PASS`, `1 PENDING` `original_runtime_trace`).
