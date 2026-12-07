# BVN Native Online — Character Port: Toshiro Hitsugaya (`toushirou`)

Documentation for Tier-3 base fighter `toushirou` ([tests/phase6a4_2_character_batch.rs](../tests/phase6a4_2_character_batch.rs), [tests/phase6a4_2_advanced_movement.rs](../tests/phase6a4_2_advanced_movement.rs)), paired via `doWanKai` with `toushirou_bankai`.

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/toushirou/`)

- **Catalog Entry**: `id = "toushirou"`, `name = "日番谷·东狮郎"`, `comic_type = 0` (Bleach), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/toushirou.swf"`, `action_sprite_id = 522`, `transformations = ["toushirou_bankai"]`.
- **Movement & Defense Stats**:
  - `speed = 8` (`2048` Q24.8), `jump_power = 16`, `heavy = 2`, `defense_type = 0`
- **Converted Bundle (`2,651,198` bytes, `13` files, SHA-256 `5094bf49e1814cb9...`)**:
  - `38` animation clips (`1232` timeline frames, `0` unsupported events, `45` static test cases)
  - `3` projectiles, `1` attacker (`bsmc`, with spawn `range: [0, 400]` / `[-200, 200]`)
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[toushirou] OK`).

---

## 2. Verified Phase 6A-4.2 Mechanics & Parity

- **Clamped `AttackerSpawnParams` & `doWanKai`**:
  - `超必杀` @ frame `704` spawns `bsmc` with `range_x = [0, 400]`, `range_y = [-200, 200]`, clamping relative offset in `spawn_attacker_from_event`.
  - `万解` @ frame `1207` transitions into `toushirou_bankai` deterministically ([tests/phase6a4_2_transformations.rs](../tests/phase6a4_2_transformations.rs)).
  - 3600f GGRS SyncTest & 2-process UDP LAN `toushirou vs ulquiorra @ desert`: PASS (`hash = 0xf5233804a7c2ad32`).
  - Parity report: [generated/reports/toushirou_parity_report.json](../generated/reports/toushirou_parity_report.json) (`48/49` PASS, `Original Runtime Comparison Pending`).
