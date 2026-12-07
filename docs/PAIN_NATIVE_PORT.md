# BVN Native Online — Character Port: Pain (`pain`)

Documentation for Tier-3 fighter `pain` ([tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs), [tests/phase6a4_3_hit_probes.rs](../tests/phase6a4_3_hit_probes.rs), [tests/phase6a4_3_rollback.rs](../tests/phase6a4_3_rollback.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/pain/`)

- **Catalog Entry**: `id = "pain"`, `name = "佩恩"`, `comic_type = 1` (Naruto), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/pain.swf"`, `start_frame = 1`, `action_sprite_id = 198`.
- **Movement & Defense Stats**: `speed = 10` (`2560` Q24.8), `jump_power = 15`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`.
- **Converted Bundle (`10,974,797` bytes, `15` files, gameplay fingerprint `bb9bddc39c0e1bea`)**:
  - `41` animation clips (`1400` timeline frames, `0` unsupported events, `49` static test cases).
  - `9` attackers (`tk2`, `kj2`, `zh1`, `zh2`, `zh20`, `zh3`, `sbs1`, `rjd`, `xld`).
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[pain] OK`).

---

## 2. Verified Phase 6A-4.3 Mechanics & Parity

- **Attacker-Level `setHitTarget` Probes**:
  - `pain::zh2` calls `setHitTarget("zh20atm", "hit")` inside the attacker's own timeline (`zh2` `frame@39 -> hit`) and `pain::zh3` calls `setHitTarget("zh30atm", "hit")`, both now wired natively via `SkillEntityState::hit_target_checker` / `check_attacker_hit_target_sensor` ([HIT_PROBE_AND_SENSOR_SYSTEM.md](./HIT_PROBE_AND_SENSOR_SYSTEM.md)).
- **Honest SWF Partial Disclosure**:
  - Attacker `zh20` (`sid 350`) has zero `*atm` rectangles in `fighter/pain.swf` (`named_clips=[]`), preserved cleanly as empty `hitboxes_by_frame` (`Partial (empty SWF hitbox: zh20)`).
- Parity report: [generated/reports/pain_parity_report.json](../generated/reports/pain_parity_report.json) (`52/54 PASS`, `1 PARTIAL`, `1 PENDING` `original_runtime_trace`).
