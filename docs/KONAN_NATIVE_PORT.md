# BVN Native Online — Character Port: Konan (`konan`)

Documentation for Tier-3 fighter `konan` ([tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/konan/`)

- **Catalog Entry**: `id = "konan"`, `name = "小南"`, `comic_type = 1` (Naruto), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/konan.swf"`, `start_frame = 1`, `action_sprite_id = 474`.
- **Movement & Defense Stats**: `speed = 10` (`2560` Q24.8), `jump_power = 16`, `heavy = 1`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`.
- **Converted Bundle (`3,182,136` bytes, `15` files, gameplay fingerprint `8cd282e49372d109`)**:
  - `39` animation clips (`1233` timeline frames, `0` unsupported events, `40` static test cases).
  - `4` attackers (`zh2mc`, `aabb`, `bsmc`, `sbsmc`).
  - SHA-256 bit-identical across 2x `--force` rebuilds; `validate_native_assets.py` PASS (`[konan] OK`).

---

## 2. Verified Mechanics & Honest SWF Partial Attacker Disclosure

- Attacker `bsmc` contains deterministic `*atm` hitbox frames (`PASS`), while `zh2mc` (`sid 553`), `aabb` (`sid 342`), and `sbsmc` (`sid 157`) have genuinely empty `named_clips=[]` in `fighter/konan.swf`.
- Per `AGENTS.md`, no synthetic hitboxes are fabricated; `konan` preserves visual attacker lifecycles with empty `hitboxes_by_frame` and surfaces `Partial (empty SWF hitbox: zh2mc, aabb, sbsmc)` in native UI metadata ([src/app_state.rs](../src/app_state.rs)).
- Parity report: [generated/reports/konan_parity_report.json](../generated/reports/konan_parity_report.json) (`43/45 PASS`, `1 PARTIAL`, `1 PENDING` `original_runtime_trace`).
