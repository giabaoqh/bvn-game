# BVN Native Online — Character Port: Ulquiorra Cifer (`ulquiorra`)

Documentation for Tier-3 base fighter `ulquiorra` ([tests/phase6a4_2_character_batch.rs](../tests/phase6a4_2_character_batch.rs), [tests/phase6a4_2_rollback.rs](../tests/phase6a4_2_rollback.rs)), paired via `doWanKai` with `ulquiorra_resurreccion`.

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/ulquiorra/`)

- **Catalog Entry**: `id = "ulquiorra"`, `name = "乌尔奇奥拉·西法"`, `comic_type = 0` (Bleach), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/ulquiorra.swf"`, `action_sprite_id = 303`, `transformations = ["ulquiorra_resurreccion"]`.
- **Movement & Defense Stats**:
  - `speed = 12` (`3072` Q24.8), `jump_power = 15`, `heavy = 2`, `defense_type = 1`
- **Converted Bundle (`3,132,415` bytes, `14` files, SHA-256 `1478e70810848bf1...`)**:
  - `39` animation clips (`1151` timeline frames, `0` unsupported events, `38` static test cases)
  - `0` projectiles, `0` attackers
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[ulquiorra] OK`).

---

## 2. Verified Phase 6A-4.2 Mechanics & Parity

- **Transformation Chain & Air Bisha**:
  - `万解` @ frame `1145` transforms into `ulquiorra_resurreccion` cleanly; `跳砍` @ frame `84` sets `setBishaAIR`.
  - 3600f GGRS SyncTest & 2-process UDP LAN `toushirou vs ulquiorra @ desert`: PASS (`hash = 0xf5233804a7c2ad32`).
  - Parity report: [generated/reports/ulquiorra_parity_report.json](../generated/reports/ulquiorra_parity_report.json) (`41/42` PASS, `Original Runtime Comparison Pending`).
