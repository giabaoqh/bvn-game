# Native Character Port Report: `itachi` (Tier 4 — Batch 3)

Converted at `PIPELINE_VERSION = "6A-5.3"` from `imported/assets/fighter/itachi.swf`.

- **Selection Role (`select.xml`)**: `RosterSelectRole::RootGrid` (`comic_type = 1`, Naruto; legacy variant `itachi_old` sits in its `moreFighter` submenu).
- **Asset Summary**: `1412` timeline frames (`1384` non-empty), `6` base atlas pages + `3` projectile pages (`101.03 MiB` decoded RGBA), `0` embedded SWF sounds (verified via un-filtered `--types sound` export), total bundle **`9.20 MiB`**.
- **Reproducibility & Validation**: Bit-identical SHA-256 across 2x `--force` builds; incremental skip verified; `tools/validate_native_assets.py` `[itachi] OK`.
- **Special Engine Parity Fix (`SetMove`)**: Implemented `TypedAnimationEvent::SetMove` (`FighterMcCtrler.as:282`) + `CancelWindows::move_cancel` so `itachi::招2` frame `508` (`parent.$mc_ctrler.setMove()`) supports authentic walk-cancel without ignoring controller calls.
- **Parity Report ([generated/reports/itachi_parity_report.json](../generated/reports/itachi_parity_report.json))**: **`62 PASS`**, **`1 PARTIAL`**, `1 PENDING` (`original_runtime_trace`), `0 FAIL`, `0` unsupported events.
  - **Honest SWF Structure Disclosure (`PARTIAL`)**: Original `fighter/itachi.swf` attacker sprite `fenshen0` has empty hitbox definitions (`hitboxes_by_frame = {}`, `review_required = true`, zero fabricated hitboxes).
- **Native Verification**: Verified in [tests/phase6a5_3_character_batch.rs](../tests/phase6a5_3_character_batch.rs), [tests/phase6a5_3_rollback.rs](../tests/phase6a5_3_rollback.rs) (`itachi vs gaara_old` 1800f SyncTest `dist = 2,4,6,8`), Release UDP LAN `3600f` vs `gaara_old` (`0x0072a8b3e2f89527`), and `Noise_XX` Invite/Reply `3600f` vs `starrk` (`0xb1e650c479ad9c86`, `0` desyncs).
