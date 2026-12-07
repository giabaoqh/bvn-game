# BVN Native Online — Character Port: Rock Lee (Gate of Opening / `lee_domen`)

Documentation for Tier-3 variant `lee_domen` ([tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs), [tests/phase6a4_3_rollback.rs](../tests/phase6a4_3_rollback.rs)), `select.xml` submenu variant of Tier-4 base `lee`.

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/lee_domen/`)

- **Catalog Entry**: `id = "lee_domen"`, `name = "李·洛克 杜门"`, `comic_type = 1` (Naruto), `select.xml` Role = **`SubmenuOnly`** (`parent = "lee"`), `source_swf = "fighter/lee.swf"`, `start_frame = 2`, `action_sprite_id = 1154`.
- **Movement & Defense Stats**: `speed = 12` (`3072` Q24.8), `jump_power = 15`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`.
- **Converted Bundle (`4,744,415` bytes, `14` files, gameplay fingerprint `258f48bfb7054e03`)**:
  - `53` animation clips (`1466` timeline frames, `0` unsupported events, `57` static test cases).
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[lee_domen] OK`).

---

## 2. Verified Phase 6A-4.3 Mechanics & Parity

- Unlike Tier-4 base `lee` (`loseHp`), `lee_domen` relies cleanly on Tier-3 melee chains, aerial Bisha, and conditional follow-ups with zero unsupported events (`unsupported = 0`).
- Verified in 3600f GGRS rollback & Release dual-process network runs (`sasuke_susanoo_old vs lee_domen @ shuangji`).
- Parity report: [generated/reports/lee_domen_parity_report.json](../generated/reports/lee_domen_parity_report.json) (`60/61 PASS`, `1 PENDING` `original_runtime_trace`).
