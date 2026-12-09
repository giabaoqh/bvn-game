# Native Character Port Report: `temari` (Tier 4 — Batch 3)

Converted at `PIPELINE_VERSION = "6A-5.3"` from `imported/assets/fighter/temari.swf`.

- **Selection Role (`select.xml`)**: `RosterSelectRole::RootGrid` (`comic_type = 1`, Naruto).
- **Asset Summary**: `1250` timeline frames (`1244` non-empty), `7` base atlas pages + `1` projectile page (`93.49 MiB` decoded RGBA), `26` exported MP3 sounds, total bundle **`6.81 MiB`**.
- **Reproducibility & Validation**: Bit-identical SHA-256 across 2x `--force` builds; incremental skip verified; `tools/validate_native_assets.py` `[temari] OK`.
- **Parity Report ([generated/reports/temari_parity_report.json](../generated/reports/temari_parity_report.json))**: **`48 PASS`**, `0 PARTIAL`, `1 PENDING` (`original_runtime_trace`), `0 FAIL`, `0` unsupported events.
- **Native Verification**: Verified in [tests/phase6a5_3_character_batch.rs](../tests/phase6a5_3_character_batch.rs), [tests/phase6a5_3_rollback.rs](../tests/phase6a5_3_rollback.rs) (`soifon vs temari` 1800f SyncTest `dist = 2,4,6,8`), and Release UDP LAN `3600f` (`0xbb91b2f559182d88`, `0` desyncs).
