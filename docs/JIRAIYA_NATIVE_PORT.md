# Native Character Port Report: `jiraiya` (Tier 4 — Batch 3)

Converted at `PIPELINE_VERSION = "6A-5.3"` from `imported/assets/fighter/jiraiya.swf`.

- **Selection Role (`select.xml`)**: `RosterSelectRole::RootGrid` (`comic_type = 1`, Naruto).
- **Asset Summary**: `1255` timeline frames (`1248` non-empty), `4` base atlas pages + `1` projectile page (`47.35 MiB` decoded RGBA), `22` exported MP3 sounds, total bundle **`6.83 MiB`**.
- **Reproducibility & Validation**: Bit-identical SHA-256 across 2x `--force` builds; incremental skip verified; `tools/validate_native_assets.py` `[jiraiya] OK`.
- **Parity Report ([generated/reports/jiraiya_parity_report.json](../generated/reports/jiraiya_parity_report.json))**: **`63 PASS`**, `0 PARTIAL`, `1 PENDING` (`original_runtime_trace`), `0 FAIL`, `0` unsupported events.
- **Native Verification**: Verified in [tests/phase6a5_3_character_batch.rs](../tests/phase6a5_3_character_batch.rs), [tests/phase6a5_3_rollback.rs](../tests/phase6a5_3_rollback.rs) (`jiraiya vs mayuri` 1800f SyncTest `dist = 2,4,6,8`), and Release STUN/ICE + `Noise_XX` Invite/Reply `3600f` vs `sasuke_susanoo` (`0x8c2346522b4cb760`, `0` desyncs).
