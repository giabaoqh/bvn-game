# Native Character Port Report: `juggo` (Tier 4 — Batch 3)

Converted at `PIPELINE_VERSION = "6A-5.3"` from `imported/assets/fighter/juggo.swf`.

- **Selection Role (`select.xml`)**: `RosterSelectRole::RootGrid` (`comic_type = 1`, Naruto).
- **Asset Summary**: `1322` timeline frames (`1320` non-empty), `1` base atlas page + `1` projectile page (`12.18 MiB` decoded RGBA), `0` embedded SWF sounds (verified via un-filtered `--types sound` export), total bundle **`2.55 MiB`**.
- **Reproducibility & Validation**: Bit-identical SHA-256 across 2x `--force` builds; incremental skip verified; `tools/validate_native_assets.py` `[juggo] OK`.
- **Parity Report ([generated/reports/juggo_parity_report.json](../generated/reports/juggo_parity_report.json))**: **`58 PASS`**, `0 PARTIAL`, `1 PENDING` (`original_runtime_trace`), `0 FAIL`, `0` unsupported events.
- **Native Verification**: Verified in [tests/phase6a5_3_character_batch.rs](../tests/phase6a5_3_character_batch.rs), [tests/phase6a5_3_rollback.rs](../tests/phase6a5_3_rollback.rs) (`juggo vs sasuke_susanoo` 300f SyncTest `dist = 2,4,6,8`), and Release STUN/ICE + `Noise_XX` Invite/Reply `3600f` vs `mayuri` (`0x73568607924b870a`, `0` desyncs).
