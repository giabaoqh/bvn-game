# Native Character Port Report: `soifon` (Tier 4 — Batch 3)

Converted at `PIPELINE_VERSION = "6A-5.3"` from `imported/assets/fighter/soifon.swf`.

- **Selection Role (`select.xml`)**: `RosterSelectRole::RootGrid` (`comic_type = 0`, Bleach).
- **Asset Summary**: `1332` timeline frames (`1302` non-empty), `1` base atlas page + `2` projectile pages (`36.45 MiB` decoded RGBA), `24` exported MP3 sounds, total bundle **`5.45 MiB`**.
- **Reproducibility & Validation**: Bit-identical SHA-256 across 2x `--force` builds; incremental skip verified; `tools/validate_native_assets.py` `[soifon] OK`.
- **Parity Report ([generated/reports/soifon_parity_report.json](../generated/reports/soifon_parity_report.json))**: **`51 PASS`**, `0 PARTIAL`, `1 PENDING` (`original_runtime_trace` per `AGENTS.md`), `0 FAIL`, `0` unsupported events.
- **Native Verification**: Checked in [tests/phase6a5_3_character_batch.rs](../tests/phase6a5_3_character_batch.rs) (`64`-variant deterministic smoke), [tests/phase6a5_3_rollback.rs](../tests/phase6a5_3_rollback.rs) (`soifon vs temari` 1800f SyncTest `dist = 2,4,6,8`), and Release 3600f UDP LAN `soifon vs temari @ shuangji` (`0xbb91b2f559182d88`, `0` desyncs).
