# BVN Native Online — Character Port: Kenshin Himura (`kenshin`)

Documentation for Tier-3 base fighter `kenshin` ([tests/phase6a4_2_character_batch.rs](../tests/phase6a4_2_character_batch.rs), [tests/phase6a4_2_rollback.rs](../tests/phase6a4_2_rollback.rs)), paired via `doWanKai` with `kenshin_slash`.

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/kenshin/`)

- **Catalog Entry**: `id = "kenshin"`, `name = "绯村·剑心"`, `comic_type = 1` (Anime/Rurouni Kenshin), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/kenshin.swf"`, `action_sprite_id = 845`, `transformations = ["kenshin_slash"]`.
- **Movement & Defense Stats**:
  - `speed = 12` (`3072` Q24.8), `jump_power = 17`, `heavy = 2`, `defense_type = 0`
- **Converted Bundle (`4,263,816` bytes, `14` files, SHA-256 `381308f9887eec7e...`)**:
  - `41` animation clips (`1108` timeline frames, `0` unsupported events, `36` static test cases)
  - `0` projectiles, `0` attackers
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[kenshin] OK`).

---

## 2. Verified Phase 6A-4.2 Mechanics & Parity

- **Conditional `moveTarget` (`zh10`) & `doWanKai`**:
  - `砍技12` @ frame `235` fires `moveTarget({ "followmc":"zh10", "speed":{ "x":10, "y":null } })` when `just_hit("kj1")` holds, pulling opponent using `follow_anchors["zh10"]`.
  - `万解` @ frame `1091` transforms into `kenshin_slash`.
  - Multi-distance (`dist = 2, 4, 6, 8`, 1800f) GGRS SyncTest & 2-process 3600f UDP LAN `kenshin vs ogihci @ shuangji`: PASS (`hash = 0x1327a1ed197d0df6`); 2-process `Noise_XX` `rukia vs kenshin @ desert`: PASS (`hash = 0xff9691edf11b03ab`).
  - Parity report: [generated/reports/kenshin_parity_report.json](../generated/reports/kenshin_parity_report.json) (`39/40` PASS, `Original Runtime Comparison Pending`).
