# BVN Native Online — Character Port: Obito Uchiha (True Colors / `obito_trueColors`)

Documentation for Tier-3 awakened & dual-listed fighter `obito_trueColors` ([tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs), [tests/phase6a4_3_transformations.rs](../tests/phase6a4_3_transformations.rs), [tests/phase6a4_3_roster_selection.rs](../tests/phase6a4_3_roster_selection.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/obito_trueColors/`)

- **Catalog Entry**: `id = "obito_trueColors"`, `name = "宇智波·带土 真面目"`, `comic_type = 1` (Naruto), `select.xml` Role = **`DualListed`** (`parent = "obito"`, `select.xml:69, 136`), `source_swf = "fighter/obito.swf"`, `start_frame = 2`, `action_sprite_id = 12`.
- **Movement & Defense Stats**: `speed = 13` (`3328` Q24.8), `jump_power = 16`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`.
- **Converted Bundle (`43,269,283` bytes, `59` files, gameplay fingerprint `1b01ce9ad16e1fdb`)**:
  - `42` animation clips (`1411` timeline frames, `0` unsupported events, `45` static test cases).
  - `1` attacker (`kj2mc`), `*ckm` check probe (`bs0ckm`).
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[obito_trueColors] OK`).

---

## 2. Verified Phase 6A-4.3 Mechanics & Pipeline Fixes

- **`*ckm` Probe (`bs0ckm` -> `"必杀HIT"`) & Obfuscated `moveTarget` Recovery**: Parsed `{("x"): 70, ("y"): -5}` cleanly and wired non-damaging `bs0ckm` hit-probe transitions (`tests/phase6a4_3_character_batch.rs`).
- **Expanded Atlas Page Guard**: Accommodated `2070 x 731` wide animation sprite cleanly inside `pack_sprites_shelf` (`tools/build_atlas.py`, `<= 4096` cap only when an individual sprite exceeds `2048px`).
- **Selection Parity**: Reclassified as `RosterSelectRole::DualListed` (`RootGrid` + `obito` `moreFighter` child, Random-eligible).
- Parity report: [generated/reports/obito_trueColors_parity_report.json](../generated/reports/obito_trueColors_parity_report.json) (`48/49 PASS`, `1 PENDING` `original_runtime_trace`).
