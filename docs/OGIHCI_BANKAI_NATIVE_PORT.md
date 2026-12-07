# BVN Native Online — Character Port: Hollow Ichigo Bankai (`ogihci_bankai`)

Documentation for Tier-3 evolved fighter `ogihci_bankai` (`ichigo_zero.swf`, [tests/phase6a4_2_conditional_combat.rs](../tests/phase6a4_2_conditional_combat.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/ogihci_bankai/`)

- **Catalog Entry**: `id = "ogihci_bankai"`, `name = "黑崎·一护 内虚 卍解"`, `comic_type = 0` (Bleach), `select.xml` Role = **`SubmenuOnly`**, `source_swf = "fighter/ichigo_zero.swf"`, `action_sprite_id = 557`, `transformations = []`.
- **Movement & Defense Stats**:
  - `speed = 11` (`2816` Q24.8), `jump_power = 15`, `heavy = 3`, `defense_type = 0`
- **Converted Bundle (`2,895,223` bytes, `14` files, SHA-256 `fb18e97c1eb1fa1b...`)**:
  - `43` animation clips (`1163` timeline frames, `0` unsupported events, `46` static test cases)
  - `1` projectile, `0` attackers
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[ogihci_bankai] OK`).

---

## 2. Verified Phase 6A-4.2 Mechanics & Parity

- **Conditional State Branch (`超必杀`)**:
  - Frame `814` evaluates `getTargetState() == 21` (`Hurt`), branching to `"超必杀2"` vs `idle()` (`TargetStateCmp { op: Eq, value: 21 }` + `Not`).
  - `跳砍` @ frame `77` enables `setBishaAIR`.
  - Parity report: [generated/reports/ogihci_bankai_parity_report.json](../generated/reports/ogihci_bankai_parity_report.json) (`49/50` PASS, `Original Runtime Comparison Pending`).
