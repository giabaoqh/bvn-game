# BVN Native Online — Character Port: Toshiro Hitsugaya Bankai (`toushirou_bankai`)

Documentation for Tier-3 evolved fighter `toushirou_bankai` ([tests/phase6a4_2_character_batch.rs](../tests/phase6a4_2_character_batch.rs), [tests/phase6a4_2_transformations.rs](../tests/phase6a4_2_transformations.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/toushirou_bankai/`)

- **Catalog Entry**: `id = "toushirou_bankai"`, `name = "日番谷·东狮郎 卍解"`, `comic_type = 0` (Bleach), `select.xml` Role = **`DualListed`**, `source_swf = "fighter/toushirou.swf"`, `action_sprite_id = 670`, `transformations = []`.
- **Movement & Defense Stats**:
  - `speed = 10` (`2560` Q24.8), `jump_power = 18`, `heavy = 4`, `defense_type = 0`
- **Converted Bundle (`7,403,604` bytes, `16` files, SHA-256 `caba1cbfc8f50d88...`)**:
  - `42` animation clips (`1266` timeline frames, `0` unsupported events, `42` static test cases)
  - `0` projectiles, `1` attacker (`cbsmc`, `range: [0, 500]` / `[-250, 250]`)
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[toushirou_bankai] OK`).

---

## 2. Verified Phase 6A-4.2 Mechanics & Parity

- **Bankai Attacker & Air Bisha**:
  - `招3` @ frame `463` sets `setBishaAIR`; `超必杀` @ frame `758` spawns clamped `cbsmc`.
  - Parity report: [generated/reports/toushirou_bankai_parity_report.json](../generated/reports/toushirou_bankai_parity_report.json) (`45/46` PASS, `Original Runtime Comparison Pending`).
