# BVN Native Online — Character Port: Kimimaro (`kimimaro`)

Documentation for Tier-3 fighter `kimimaro` ([tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/kimimaro/`)

- **Catalog Entry**: `id = "kimimaro"`, `name = "君麻吕"`, `comic_type = 1` (Naruto), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/kimimaro.swf"`, `start_frame = 1`, `action_sprite_id = 692`.
- **Movement & Defense Stats**: `speed = 11` (`2816` Q24.8), `jump_power = 15`, `heavy = 2`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`.
- **Converted Bundle (`3,304,579` bytes, `13` files, gameplay fingerprint `2e2cf0072c2e2969`)**:
  - `46` animation clips (`1382` timeline frames, `0` unsupported events, `48` static test cases).
  - `1` projectile (`zh1atm`), `2` attackers (`gutou`, `huanshu`).
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[kimimaro] OK`).

---

## 2. Verified Phase 6A-4.3 Mechanics & Parity

- Deterministic projectile (`zh1atm`), independent attackers (`gutou`, `huanshu`), and Tier-3 state/range branching verified with `unsupported = 0`.
- Parity report: [generated/reports/kimimaro_parity_report.json](../generated/reports/kimimaro_parity_report.json) (`51/52 PASS`, `1 PENDING` `original_runtime_trace`).
