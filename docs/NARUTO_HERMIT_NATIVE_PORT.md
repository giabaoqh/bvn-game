# BVN Native Online — Character Port: Sage Naruto (`naruto_hermit`)

Documentation for Tier-3 pilot fighter `naruto_hermit` ([tests/phase6a4_1_tier3_pilots.rs](../tests/phase6a4_1_tier3_pilots.rs), [tests/phase6a4_1_rollback.rs](../tests/phase6a4_1_rollback.rs)), verifying `justHit` hit-confirmed branching, `getTargetState` predicates, attacker `kbsmc`, and `doWanKai` transformation into `naruto_kurama`.

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/naruto_hermit/`)

- **Catalog Entry**: `id = "naruto_hermit"`, `name = "漩涡·鸣人 仙人"`, `comic_type = 1` (Naruto), `select.xml` Role = **`RootGrid`** (`moreFighter="naruto_kurama"`), `source_swf = "fighter/naruto_hermit.swf"`, `action_sprite_id = 526`, `transformations = [naruto_kurama @ frame 1341]`.
- **Movement & Defense Stats**:
  - `speed = 9` (`2304` Q24.8), `jump_power = 15`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`
- **Converted Bundle (`9,271,451` bytes, `17` files, SHA-256 `b4b28216b2060ba7...`)**:
  - `47` animation clips (`1355` timeline frames, `0` unsupported events, `9` conditional clip events, `56` static test cases)
  - `0` projectiles, `1` attacker (`kbsmc`, `35` active hitbox frames)
  - SHA-256 bit-identical across `--force` rebuilds; `validate_native_assets.py` PASS (`0` errors).

---

## 2. Verified Phase 6A-4.1 Mechanics & Parity

- **Conditional `justHit` & `getTargetState` Predicates**:
  - `砍技1`: `frame 270` checks `justHit("kj1", false)` -> conditional `move(0, -1)` + `damping(0, 0.02)` on unguarded hit (`frame 289` `justHit("kj12")` -> `move(-2, -2)`). Verified hit (`vy_fp < 0`) vs guarded (`vy_fp > 0`) in [tests/phase6a4_1_tier3_pilots.rs](../tests/phase6a4_1_tier3_pilots.rs).
  - `招12`: `frame 395` opens conditional `setBishaUP` only when `justHit("zh1", false)` connects.
  - `招3` / `招32`: branches via `getTargetState() == 0 || 20` (`招32`), `== 21` (`空中必杀` / `招31`), and `!= 21` (`招33`).
- **Awakening (`doWanKai` -> `naruto_kurama`) & Multiplayer**:
  - `万解` transitions seamlessly into `naruto_kurama` under GGRS rollback across `dist = 2, 4, 6, 8` (`3600` frames, `0` desyncs).
  - Dual-process 3600f encrypted `Noise_XX` (`naruto_hermit` vs `deidara`, `desert`): `target_hash = 0x9c73e3567f2a49b0`, `confirmed = 3601`, `desyncs = 0`.
  - Parity report: [generated/reports/naruto_hermit_parity_report.json](../generated/reports/naruto_hermit_parity_report.json) (`59/60` PASS, `Original Runtime Comparison Pending`).
