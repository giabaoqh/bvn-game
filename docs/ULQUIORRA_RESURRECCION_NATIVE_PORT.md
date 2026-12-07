# BVN Native Online — Character Port: Ulquiorra Resurreccion (`ulquiorra_resurreccion`)

Documentation for Tier-3 evolved fighter `ulquiorra_resurreccion` ([tests/phase6a4_2_character_batch.rs](../tests/phase6a4_2_character_batch.rs), [tests/phase6a4_2_transformations.rs](../tests/phase6a4_2_transformations.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/ulquiorra_resurreccion/`)

- **Catalog Entry**: `id = "ulquiorra_resurreccion"`, `name = "乌尔奇奥拉·西法 归刃"`, `comic_type = 0` (Bleach), `select.xml` Role = **`SubmenuOnly`**, `source_swf = "fighter/ulquiorra.swf"`, `action_sprite_id = 367`, `transformations = []`.
- **Movement & Defense Stats**:
  - `speed = 14` (`3584` Q24.8), `jump_power = 16`, `heavy = 2`, `defense_type = 0`
- **Converted Bundle (`3,556,086` bytes, `14` files, SHA-256 `9fb8b24542e9670d...`)**:
  - `40` animation clips (`1154` timeline frames, `0` unsupported events, `42` static test cases)
  - `1` projectile, `0` attackers
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[ulquiorra_resurreccion] OK`).

---

## 2. Verified Phase 6A-4.2 Mechanics & Parity

- **Resurreccion Moveset**:
  - `砍技2` @ frame `274` configures `setBishaAIR`, high mobility `speed = 14` verified across 240-tick combat and post-`doWanKai` continuity tests.
  - Parity report: [generated/reports/ulquiorra_resurreccion_parity_report.json](../generated/reports/ulquiorra_resurreccion_parity_report.json) (`45/46` PASS, `Original Runtime Comparison Pending`).
