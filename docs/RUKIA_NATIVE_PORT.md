# BVN Native Online — Character Port: Rukia Kuchiki (`rukia`)

Documentation for Tier-3 base fighter `rukia` ([tests/phase6a4_2_character_batch.rs](../tests/phase6a4_2_character_batch.rs), [tests/phase6a4_2_transformations.rs](../tests/phase6a4_2_transformations.rs)), paired via `doWanKai` with `rukia_shikai`.

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/rukia/`)

- **Catalog Entry**: `id = "rukia"`, `name = "朽木·露琪亚 义骸"`, `comic_type = 0` (Bleach), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/rukia.swf"`, `action_sprite_id = 686`, `transformations = ["rukia_shikai"]`.
- **Movement & Defense Stats**:
  - `speed = 6` (`1536` Q24.8), `jump_power = 15`, `heavy = 1`, `defense_type = 1`
- **Converted Bundle (`1,603,012` bytes, `13` files, SHA-256 `990be01d60d988f4...`)**:
  - `37` animation clips (`1111` timeline frames, `0` unsupported events, `36` static test cases)
  - `0` projectiles, `0` attackers
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[rukia] OK`).

---

## 2. Verified Phase 6A-4.2 Mechanics & Parity

- **Transformation & Air Bisha**:
  - `万解` @ frame `1097` executes `doWanKai` into `rukia_shikai` cleanly (300 Qi gate + `initMc` cleanup + post-transform intro `"开场"` verified in [tests/phase6a4_2_transformations.rs](../tests/phase6a4_2_transformations.rs)).
  - `砍技2` @ frame `317` configures `setBishaAIR` cleanly.
- **Multiplayer & Rollback**:
  - 3600f GGRS SyncTest `sasuke vs rukia` (`dist = 2, 8`, `shuangji`): PASS, 0 duplicate entities.
  - Real 2-process Encrypted `Noise_XX` Invite/Reply `3600f`: `sasuke vs rukia @ shuangji` (`hash = 0x4b9050d10e4e9bc4`) and `rukia vs kenshin @ desert` (`hash = 0xff9691edf11b03ab`).
  - Parity report: [generated/reports/rukia_parity_report.json](../generated/reports/rukia_parity_report.json) (`39/40` PASS, `Original Runtime Comparison Pending`).
