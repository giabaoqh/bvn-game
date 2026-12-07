# BVN Native Online — Character Port: Sasuke Uchiha (Susanoo [Old] / `sasuke_susanoo_old`)

Documentation for Tier-3 legacy variant `sasuke_susanoo_old` ([tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs), [tests/phase6a4_3_roster_selection.rs](../tests/phase6a4_3_roster_selection.rs), [tests/phase6a4_3_rollback.rs](../tests/phase6a4_3_rollback.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/sasuke_susanoo_old/`)

- **Catalog Entry**: `id = "sasuke_susanoo_old"`, `name = "[旧版] 宇智波·佐助 须佐能乎"`, `comic_type = 1` (Naruto), `select.xml` Role = **`LegacyOldVariant`** (`parent = "sasuke_susanoo"` via `select.xml:32`), `source_swf = "fighter/sasuke_susanoo_old.swf"`, `start_frame = 1`, `action_sprite_id = 250`.
- **Movement & Defense Stats**: `speed = 12` (`3072` Q24.8), `jump_power = 17`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`.
- **Converted Bundle (`15,413,848` bytes, `25` files, gameplay fingerprint `d57ebe3ffaac071e`)**:
  - `44` animation clips (`1586` timeline frames, `0` unsupported events, `45` static test cases).
  - `1` attacker (`tianzhao`).
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[sasuke_susanoo_old] OK`).

---

## 2. Verified Phase 6A-4.3 Mechanics & Parity

- **Fixed `select.xml` Parent Mapping**: Corrected `select_xml_submenu_parent("sasuke_susanoo_old")` to `Some("sasuke_susanoo")` ([src/config/mod.rs](../src/config/mod.rs)) so `sasuke_susanoo_old` classifies strictly as `LegacyOldVariant` (excluded from Random pools).
- Verified in 3600f GGRS rollback & Release dual-process LAN runs (`sasuke_susanoo_old vs lee_domen @ shuangji`, `hash = 0x69d62cf5aebd2f41`).
- Parity report: [generated/reports/sasuke_susanoo_old_parity_report.json](../generated/reports/sasuke_susanoo_old_parity_report.json) (`48/49 PASS`, `1 PENDING` `original_runtime_trace`).
