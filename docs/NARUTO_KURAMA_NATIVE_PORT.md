# BVN Native Online — Character Port: Kurama Naruto (`naruto_kurama`)

Documentation for Tier-3 pilot transformation form `naruto_kurama` ([tests/phase6a4_1_tier3_pilots.rs](../tests/phase6a4_1_tier3_pilots.rs), [tests/phase6a4_1_rollback.rs](../tests/phase6a4_1_rollback.rs)), completing the `naruto_hermit -> naruto_kurama` `doWanKai` edge and correcting `select.xml` classification (`SubmenuOnly` under `naruto_hermit`).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/naruto_kurama/`)

- **Catalog Entry**: `id = "naruto_kurama"`, `name = "漩涡·鸣人 九尾"`, `comic_type = 1` (Naruto), `select.xml` Role = **`SubmenuOnly`** (`parent = "naruto_hermit"`), `source_swf = "fighter/naruto_hermit.swf"`, `action_sprite_id = 775`, `transformations = []`.
- **Movement & Defense Stats**:
  - `speed = 12` (`3072` Q24.8), `jump_power = 16`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`
- **Converted Bundle (`10,761,455` bytes, `20` files, SHA-256 `9f4a577376bd1448...`)**:
  - `46` animation clips (`1613` timeline frames, `0` unsupported events, `2` conditional clip events, `47` static test cases)
  - `0` external projectiles / `0` external attackers (`8` atlas PNG pages rasterized cleanly from `fighter/naruto_hermit.swf`)
  - SHA-256 bit-identical across `--force` rebuilds; `validate_native_assets.py` PASS (`0` errors).

---

## 2. `select.xml` Correction & Rollback Verification

- **`select.xml` Hierarchy Fix (`src/config/mod.rs`)**:
  - Re-checked `imported/assets/config/select.xml:71` (`<item moreFighter="naruto_kurama">naruto_hermit</item>`) and corrected the earlier static swap so `naruto_hermit` is `RootGrid` (eligible for `Random`) and `naruto_kurama` is `SubmenuOnly` (excluded from `Random`, accessible via `naruto_hermit`'s variant tray or in-match `J+K` transformation).
- **Verification**:
  - [tests/phase6a4_1_tier3_pilots.rs](../tests/phase6a4_1_tier3_pilots.rs): `doWanKai` transform + `Random` exclusion + selection slot tests PASS.
  - [tests/phase6a4_1_rollback.rs](../tests/phase6a4_1_rollback.rs): post-transform `naruto_kurama` combat converges identically across `dist = 2, 4, 6, 8` through `3600` frames (`0` desyncs).
  - Parity report: [generated/reports/naruto_kurama_parity_report.json](../generated/reports/naruto_kurama_parity_report.json) (`50/51` PASS, `Original Runtime Comparison Pending`).
