# BVN Native Online — Character Port: Sasuke Uchiha (`sasuke`)

Documentation for Tier-3 base fighter `sasuke` ([tests/phase6a4_2_character_batch.rs](../tests/phase6a4_2_character_batch.rs), [tests/phase6a4_2_conditional_combat.rs](../tests/phase6a4_2_conditional_combat.rs), [tests/phase6a4_2_advanced_movement.rs](../tests/phase6a4_2_advanced_movement.rs)), paired via `doWanKai` with `sasuke_mantra`.

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/sasuke/`)

- **Catalog Entry**: `id = "sasuke"`, `name = "宇智波·佐助"`, `comic_type = 1` (Naruto), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/sasuke.swf"`, `action_sprite_id = 2`, `transformations = ["sasuke_mantra"]`.
- **Movement & Defense Stats**:
  - `speed = 8` (`2048` Q24.8), `jump_power = 15`, `heavy = 3`, `defense_type = 0`
- **Converted Bundle (`5,183,896` bytes, `14` files, SHA-256 `02a1cd272495ab1c...`)**:
  - `53` animation clips (`1399` timeline frames, `0` unsupported events, `70` static test cases)
  - `1` projectile, `1` attacker (`zz1`)
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[sasuke] OK`).

---

## 2. Verified Phase 6A-4.2 Mechanics & Parity

- **`SetActionSlot` Dynamic Window Nullification & Conditionals**:
  - Frames `277` (`砍技1`: `skill2 = null`, `zhao2 = null`), `390` (`招1x`: `zhao3 = null`), `449` (`招2x`), `1298` (`招23x`), `1320` (`招21`) clean out dynamic cancel slots via `SetActionSlot`, without raw `getAction()` leaks (`unsupported = 0`).
  - `砍2@202` (`target_state_cmp == 20 || 21`), `招22@1283` (`target_in_range`), and `超必杀@1385` branch deterministically; `万解` (`145` frames, `290` ticks, `doWanKai` @ `1269`) evolves into `sasuke_mantra`.
  - 3600f GGRS SyncTest & 2-process Encrypted `Noise_XX` Invite/Reply `sasuke vs rukia @ shuangji`: PASS (`hash = 0x4b9050d10e4e9bc4`).
  - Parity report: [generated/reports/sasuke_parity_report.json](../generated/reports/sasuke_parity_report.json) (`73/74` PASS, `Original Runtime Comparison Pending`).
