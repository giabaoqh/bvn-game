# BVN Native Online — Character Port: Hollow Ichigo (`ogihci`)

Documentation for Tier-3 base fighter `ogihci` (`ichigo_zero.swf`, [tests/phase6a4_2_character_batch.rs](../tests/phase6a4_2_character_batch.rs)), paired via `doWanKai` with `ogihci_bankai`.

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/ogihci/`)

- **Catalog Entry**: `id = "ogihci"`, `name = "黑崎·一护 内虚"`, `comic_type = 0` (Bleach), `select.xml` Role = **`DualListed`**, `source_swf = "fighter/ichigo_zero.swf"`, `action_sprite_id = 680`, `transformations = ["ogihci_bankai"]`.
- **Movement & Defense Stats**:
  - `speed = 9` (`2304` Q24.8), `jump_power = 15`, `heavy = 3`, `defense_type = 0`
- **Converted Bundle (`5,181,584` bytes, `15` files, SHA-256 `61eaefcc4f481178...`)**:
  - `43` animation clips (`1372` timeline frames, `0` unsupported events, `53` static test cases)
  - `6` projectiles, `2` attackers (`bsmc`, `sbsmc`)
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[ogihci] OK`).

---

## 2. Verified Phase 6A-4.2 Mechanics & Parity

- **Conditional `moveTarget` + Follow Anchor (`kj10`) & `doWanKai`**:
  - `砍技1` @ frames `263..265` gates `moveTarget({ "followmc":"kj10", "speed":{ "x":28, "y":null } })` on `just_hit("kj1")` / `just_hit("kj12")` and clears via `moveTarget(null)`, reading extracted `follow_anchors["kj10"]`.
  - `万解` @ frame `1360` transforms cleanly into `ogihci_bankai`; `ichigo_zero.swf` holds both `ogihci` (`680`) and `ogihci_bankai` (`557`) cleanly with zero cross-contamination with `ichigo`.
  - 3600f GGRS SyncTest & 2-process UDP LAN `kenshin vs ogihci @ shuangji`: PASS (`hash = 0x1327a1ed197d0df6`).
  - Parity report: [generated/reports/ogihci_parity_report.json](../generated/reports/ogihci_parity_report.json) (`56/57` PASS, `Original Runtime Comparison Pending`).
