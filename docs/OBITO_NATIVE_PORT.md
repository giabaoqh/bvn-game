# BVN Native Online — Character Port: Obito Uchiha (`obito`)

Documentation for Tier-3 base fighter `obito` ([tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs), [tests/phase6a4_3_hit_probes.rs](../tests/phase6a4_3_hit_probes.rs), [tests/phase6a4_3_transformations.rs](../tests/phase6a4_3_transformations.rs), [tests/phase6a4_3_rollback.rs](../tests/phase6a4_3_rollback.rs)), paired via `doWanKai(0)` with `obito_trueColors`.

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/obito/`)

- **Catalog Entry**: `id = "obito"`, `name = "宇智波·带土"`, `comic_type = 1` (Naruto), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/obito.swf"`, `start_frame = 1`, `action_sprite_id = 301`, `transformations = ["obito_trueColors"]`.
- **Movement & Defense Stats**: `speed = 12` (`3072` Q24.8), `jump_power = 16`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`.
- **Converted Bundle (`9,945,007` bytes, `24` files, gameplay fingerprint `e6fe1b0cde6d95da`)**:
  - `41` animation clips (`1310` timeline frames, `0` unsupported events, `39` static test cases).
  - `1` attacker (`zh3mc`), `*ckm` check probe (`sbs0ckm`).
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[obito] OK`).

---

## 2. Verified Phase 6A-4.3 Mechanics & AS3 Recovery

- **`*ckm` Non-Damaging Hit Probe (`sbs0ckm` -> `"超必杀HIT"`)**: `setHitTarget("sbs0ckm", "超必杀HIT")` probes opponent hurtboxes strictly via `FrameCollision::check_rects` without inflicting premature hitstun/damage (`tests/phase6a4_3_character_batch.rs`).
- **Obfuscation Recovery**: Recovered `"move_mc".moveTarget(null)` (`TypedAnimationEvent::ClearMoveTarget`) and stripped unreachable `if (sw == true)` decoy branch cleanly (`unsupported = 0`).
- **Awakening & Rollback**: `doWanKai(0)` evolves `obito -> obito_trueColors`; verified in 3600f LAN (`obito vs pain @ shuangji`, `hash = 0xbe27750606ebeaf0`) and multi-distance rollback (`dist = 2, 4, 6, 8`).
- Parity report: [generated/reports/obito_parity_report.json](../generated/reports/obito_parity_report.json) (`42/43 PASS`, `1 PENDING` `original_runtime_trace`).
