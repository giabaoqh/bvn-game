# BVN Native Online — Character Port: Renji Abarai (`renji`)

Documentation for Tier-3 pilot fighter `renji` ([tests/phase6a4_1_tier3_pilots.rs](../tests/phase6a4_1_tier3_pilots.rs), [tests/phase6a4_1_rollback.rs](../tests/phase6a4_1_rollback.rs)), verifying `getTargetState()` conditional combo branching and `dao` attacker integration.

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/renji/`)

- **Catalog Entry**: `id = "renji"`, `name = "阿散井·恋次"`, `comic_type = 0` (Bleach), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/renji.swf"`, `action_sprite_id = 229`, `transformations = []`.
- **Movement & Defense Stats**:
  - `speed = 8` (`2048` Q24.8), `jump_power = 15`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 0`
- **Converted Bundle (`3,185,035` bytes, `14` files, SHA-256 `6fa9449cf19d4928...`)**:
  - `37` animation clips (`1264` timeline frames, `0` unsupported events, `1` conditional clip event, `43` static test cases)
  - `0` projectiles, `1` attacker (`dao`, `14` active hitbox frames)
  - SHA-256 bit-identical across `--force` rebuilds; `validate_native_assets.py` PASS (`0` errors).

---

## 2. Verified Phase 6A-4.1 Mechanics & Parity

- **Conditional `getTargetState() == 21` Branch (`上必杀` -> `上必杀2`)**:
  - Frame `640` checks opponent state via AS3 `FighterCtrler.getTargetState()`: transitions into `"上必杀2"` **only** when target state equals `21` (`Hurt`), verified against both Idle and Hurt opponents in [tests/phase6a4_1_tier3_pilots.rs](../tests/phase6a4_1_tier3_pilots.rs).
- **Multiplayer & Rollback**:
  - Dual-process 3600f UDP LAN (`grimmjow` vs `renji`, `shuangji`): Host/Guest converged at `target_hash = 0x4bc3fd1f5eab724d` (`confirmed = 3601`, `Guest rollbacks = 7`, `max_dist = 6`, `desyncs = 0`).
  - [tests/phase6a4_1_rollback.rs](../tests/phase6a4_1_rollback.rs): 300f (`grimmjow` vs `renji`) and 3600f (`naruto_hermit` vs `renji`) GGRS SyncTest PASS across `dist = 2, 4, 6, 8`.
  - Parity report: [generated/reports/renji_parity_report.json](../generated/reports/renji_parity_report.json) (`46/47` PASS, `Original Runtime Comparison Pending`).
