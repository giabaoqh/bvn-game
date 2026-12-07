# BVN Native Online — Character Port: Pain [Old] (`pain_old`)

Documentation for Tier-3 legacy variant `pain_old` ([tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs)), `select.xml` `moreFighter` child under `pain`.

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/pain_old/`)

- **Catalog Entry**: `id = "pain_old"`, `name = "[旧版] 佩恩"`, `comic_type = 1` (Naruto), `select.xml` Role = **`LegacyOldVariant`** (`parent = "pain"`), `source_swf = "fighter/pain_old.swf"`, `start_frame = 1`, `action_sprite_id = 630`.
- **Movement & Defense Stats**: `speed = 10` (`2560` Q24.8), `jump_power = 15`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`.
- **Converted Bundle (`14,348,183` bytes, `18` files, gameplay fingerprint `2684ec1ba033914b`)**:
  - `40` animation clips (`1439` timeline frames, `0` unsupported events, `46` static test cases).
  - `2` attackers (`man1`, `jiachong`).
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[pain_old] OK`).

---

## 2. Verified Phase 6A-4.3 Mechanics & Parity

- Deterministic legacy attacker defs (`man1`, `jiachong`), aerial Bisha, and `LegacyOldVariant` exclusion from Random selectors verified cleanly (`unsupported = 0`).
- Parity report: [generated/reports/pain_old_parity_report.json](../generated/reports/pain_old_parity_report.json) (`49/50 PASS`, `1 PENDING` `original_runtime_trace`).
