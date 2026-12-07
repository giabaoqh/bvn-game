# BVN Native Online — Character Port: Rukia Kuchiki Shikai (`rukia_shikai`)

Documentation for Tier-3 evolved fighter `rukia_shikai` ([tests/phase6a4_2_character_batch.rs](../tests/phase6a4_2_character_batch.rs), [tests/phase6a4_2_transformations.rs](../tests/phase6a4_2_transformations.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/rukia_shikai/`)

- **Catalog Entry**: `id = "rukia_shikai"`, `name = "朽木·露琪亚 始解"`, `comic_type = 0` (Bleach), `select.xml` Role = **`DualListed`**, `source_swf = "fighter/rukia.swf"`, `action_sprite_id = 917`, `transformations = []`.
- **Movement & Defense Stats**:
  - `speed = 9` (`2304` Q24.8), `jump_power = 15`, `heavy = 2`, `defense_type = 0`
- **Converted Bundle (`5,139,463` bytes, `16` files, SHA-256 `a684faad39af3947...`)**:
  - `40` animation clips (`1258` timeline frames, `0` unsupported events, `55` static test cases)
  - `2` projectiles, `0` attackers
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[rukia_shikai] OK`).

---

## 2. Verified Phase 6A-4.2 Mechanics & Parity

- **Reverse Timeline (`rev=True`) & Intro Transition**:
  - Post-transform `"开场"` (`80` frames / `160` ticks) executes `endWanKai` @ `1169` and settles cleanly to `Idle` (`idle()` @ `1180`), with `0` leaked obfuscation decoy calls (`0` unsupported events).
  - `跳砍` @ frame `95` wires `setBishaAIR` cleanly.
  - Parity report: [generated/reports/rukia_shikai_parity_report.json](../generated/reports/rukia_shikai_parity_report.json) (`58/59` PASS, `Original Runtime Comparison Pending`).
