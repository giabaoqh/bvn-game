# BVN Native Online — Character Port: Kenshin Battousai / Slash (`kenshin_slash`)

Documentation for Tier-3 evolved fighter `kenshin_slash` ([tests/phase6a4_2_advanced_movement.rs](../tests/phase6a4_2_advanced_movement.rs), [tests/phase6a4_2_conditional_combat.rs](../tests/phase6a4_2_conditional_combat.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/kenshin_slash/`)

- **Catalog Entry**: `id = "kenshin_slash"`, `name = "绯村·剑心 拔刀斋"`, `comic_type = 1`, `select.xml` Role = **`SubmenuOnly`**, `source_swf = "fighter/kenshin.swf"`, `action_sprite_id = 1191`, `transformations = []`.
- **Movement & Defense Stats**:
  - `speed = 14` (`3584` Q24.8), `jump_power = 18`, `heavy = 2`, `defense_type = 0`
- **Converted Bundle (`6,124,195` bytes, `16` files, SHA-256 `880ed1828dc7e35b...`)**:
  - `49` animation clips (`1435` timeline frames, `0` unsupported events, `59` static test cases)
  - `0` projectiles, `0` attackers
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[kenshin_slash] OK`).

---

## 2. Verified Phase 6A-4.2 Mechanics & Parity

- **Zero-Cost `setBishaAIR("kzbs4", 0)` & `moveTarget("move_mc")`**:
  - `kzbs3` @ frame `978` executes `setBishaAIR("kzbs4", 0)`, allowing airborne cancellation into `kzbs4` at `qi == 0` ([tests/phase6a4_2_conditional_combat.rs](../tests/phase6a4_2_conditional_combat.rs)).
  - `超必杀` @ frame `1139` activates continuous `moveTarget({ "followmc":"move_mc", "speed":10 })` using extracted `follow_anchors["move_mc"]`, cleared via `moveTarget(null)` @ `1169`.
  - Parity report: [generated/reports/kenshin_slash_parity_report.json](../generated/reports/kenshin_slash_parity_report.json) (`62/63` PASS, `Original Runtime Comparison Pending`).
