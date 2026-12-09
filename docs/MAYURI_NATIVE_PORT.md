# Native Character Port Report: `mayuri` (Tier 4 — Batch 3)

Converted at `PIPELINE_VERSION = "6A-5.3"` from `imported/assets/fighter/mayuri.swf`.

- **Selection Role (`select.xml`)**: `RosterSelectRole::RootGrid` (`comic_type = 0`, Bleach).
- **Asset Summary**: `1230` timeline frames (`1228` non-empty), `2` base atlas pages + `2` projectile pages (`39.98 MiB` decoded RGBA), `0` embedded SWF sounds (verified via un-filtered `--types sound` export), total bundle **`5.78 MiB`**.
- **Reproducibility & Validation**: Bit-identical SHA-256 across 2x `--force` builds; incremental skip verified; `tools/validate_native_assets.py` `[mayuri] OK`.
- **Parity Report ([generated/reports/mayuri_parity_report.json](../generated/reports/mayuri_parity_report.json))**: **`49 PASS`**, `0 PARTIAL`, `1 PENDING` (`original_runtime_trace`), `0 FAIL`, `0` unsupported events.
- **Native Verification**: Verified in [tests/phase6a5_3_character_batch.rs](../tests/phase6a5_3_character_batch.rs), [tests/phase6a5_3_rollback.rs](../tests/phase6a5_3_rollback.rs) (`jiraiya vs mayuri` 1800f SyncTest `dist = 2,4,6,8`), and Release STUN/ICE + `Noise_XX` Invite/Reply `3600f` vs `juggo` (`0x73568607924b870a`, `0` desyncs).
