# BVN Native Online — Character Port: Grimmjow Jaegerjaquez (`grimmjow`)

Documentation for Tier-3 pilot fighter `grimmjow` ([tests/phase6a4_1_tier3_pilots.rs](../tests/phase6a4_1_tier3_pilots.rs), [tests/phase6a4_1_rollback.rs](../tests/phase6a4_1_rollback.rs)), verifying `targetInRange` branching, `setBishaAIR` air cancel routing, and `moveToTarget` dash-follow-ups.

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/grimmjow/`)

- **Catalog Entry**: `id = "grimmjow"`, `name = "葛力姆乔·贾卡杰克"`, `comic_type = 0` (Bleach), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/grimmjow.swf"`, `action_sprite_id = 553`, `transformations = []`.
- **Movement & Defense Stats**:
  - `speed = 12` (`3072` Q24.8), `jump_power = 15`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 0`
- **Converted Bundle (`3,476,843` bytes, `14` files, SHA-256 `21a5bd4b7f2b2082...`)**:
  - `41` animation clips (`1094` timeline frames, `0` unsupported events, `5` conditional clip events, `43` static test cases)
  - Pure melee/dash kit (`0` projectiles, `0` external attackers)
  - SHA-256 bit-identical across `--force` rebuilds; `validate_native_assets.py` PASS (`0` errors).

---

## 2. Verified Phase 6A-4.1 Mechanics & Parity

- **Conditional `targetInRange` Branch (`招3` -> `招3MISS`)**:
  - `frame 411`: when opponent `dx_fp` (facing-aware) lies within `[0, 1000] * 256`, executes conditional `moveToTarget(-70, 0, false)` followed by dash slide; otherwise executes `!target_in_range` `moveOnce(150, 0)` and transitions at `frame 414` to `"招3MISS"`.
- **Aerial Bisha (`setBishaAIR`)**:
  - `跳砍` (`frames 85..103`) opens `CancelWindows::bisha_air` at `frame 93`, transitioning cleanly into `"空中必杀"` (`100` Qi cost) on air Bisha press.
- **Verification**:
  - [tests/phase6a4_1_tier3_pilots.rs](../tests/phase6a4_1_tier3_pilots.rs): `招3` in-range vs out-of-range (`招3MISS`) + `跳砍 -> 空中必杀` verified PASS.
  - Dual-process 3600f UDP LAN (`grimmjow` vs `renji`, `shuangji`): Host/Guest converged at `target_hash = 0x4bc3fd1f5eab724d` (`confirmed = 3601`, `Guest rollbacks = 7`, `max_dist = 6`, `desyncs = 0`, `dup_entities = false`).
  - Parity report: [generated/reports/grimmjow_parity_report.json](../generated/reports/grimmjow_parity_report.json) (`46/47` PASS, `Original Runtime Comparison Pending`).
