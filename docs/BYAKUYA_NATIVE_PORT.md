# BVN Native Online — Character Port: Byakuya Kuchiki (`byakuya`)

Documentation for Tier-3 base fighter `byakuya` ([tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs), [tests/phase6a4_3_transformations.rs](../tests/phase6a4_3_transformations.rs), [tests/phase6a4_3_rollback.rs](../tests/phase6a4_3_rollback.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/byakuya/`)

- **Catalog Entry**: `id = "byakuya"`, `name = "朽木·白哉"`, `comic_type = 0` (Bleach), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/byakuya.swf"`, `start_frame = 1`, `action_sprite_id = 482`, `transformations = ["byakuya_bankai"]`.
- **Movement & Defense Stats**: `speed = 10` (`2560` Q24.8), `jump_power = 15`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`.
- **Converted Bundle (`3,640,718` bytes, `14` files, gameplay fingerprint `a5e6ff3a646168f9`)**:
  - `40` animation clips (`1120` timeline frames, `0` unsupported events, `41` static test cases).
  - `2` attackers (`liuzhang`, `shijie`).
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[byakuya] OK`).

---

## 2. Verified Phase 6A-4.3 Mechanics & Tier-4 Boundary

- **Parser Fix (`getTargetSP().actionState == 21`)**: Mapped direct AS3 property comparison on `getTargetSP().actionState` into `ConditionExpr::TargetStateCmp` (`21 = Hurt`, `unsupported = 0`).
- **Tier-4 Boundary**: Awakening target `byakuya_bankai` (`setHurtAction` / `getAttacker`, Tier-4) is out of Phase 6A-4.3 scope; `byakuya` reports an honest asset warning `[asset-warning] Character 'byakuya' declares transformation target 'byakuya_bankai' which is not loaded` without panicking.
- Parity report: [generated/reports/byakuya_parity_report.json](../generated/reports/byakuya_parity_report.json) (`44/45 PASS`, `1 PENDING` `original_runtime_trace`).
