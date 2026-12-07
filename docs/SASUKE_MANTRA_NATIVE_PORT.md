# BVN Native Online — Character Port: Sasuke Curse Mark / Mantra (`sasuke_mantra`)

Documentation for Tier-3 evolved fighter `sasuke_mantra` ([tests/phase6a4_2_character_batch.rs](../tests/phase6a4_2_character_batch.rs), [tests/phase6a4_2_transformations.rs](../tests/phase6a4_2_transformations.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/sasuke_mantra/`)

- **Catalog Entry**: `id = "sasuke_mantra"`, `name = "宇智波·佐助 咒怨"`, `comic_type = 1` (Naruto), `select.xml` Role = **`DualListed`** (submenu parent `sasuke`), `source_swf = "fighter/sasuke.swf"`, `action_sprite_id = 823`, `transformations = []`.
- **Movement & Defense Stats**:
  - `speed = 10` (`2560` Q24.8), `jump_power = 15`, `heavy = 3`, `defense_type = 1`
- **Converted Bundle (`3,256,663` bytes, `14` files, SHA-256 `35fc930fc1cdbef0...`)**:
  - `36` animation clips (`1016` timeline frames, `0` unsupported events, `43` static test cases)
  - `2` projectiles, `1` attacker (`zz1`, with nested KV reconstruction at `超必杀@729`)
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[sasuke_mantra] OK`).

---

## 2. Verified Phase 6A-4.2 Mechanics & Parity

- **Nested KV Attacker Reconstruction & `moveTarget("kj10")`**:
  - `超必杀@729` nested object literal (`{ "x":{ "moveToTarget":true, "offset":0 }, "y":{ "moveToTarget":false } }`) cleanly reconstructed via `_try_reconstruct_kv_object` in [tools/extract_animations.py](../tools/extract_animations.py).
  - `砍技1@257..258` uses `moveTarget("kj10")` + `moveTarget(null)` gated on `just_hit("kj1")`.
  - Parity report: [generated/reports/sasuke_mantra_parity_report.json](../generated/reports/sasuke_mantra_parity_report.json) (`46/47` PASS, `Original Runtime Comparison Pending`).
