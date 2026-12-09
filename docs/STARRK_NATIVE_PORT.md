# Native Character Port Report: `starrk` (Tier 4 — Batch 3)

Converted at `PIPELINE_VERSION = "6A-5.3"` from `imported/assets/fighter/starrk.swf`.

- **Selection Role (`select.xml`)**: `RosterSelectRole::RootGrid` (`comic_type = 0`, Bleach).
- **Asset Summary**: `1273` timeline frames (`1265` non-empty), `3` base atlas pages + `1` projectile page (`40.59 MiB` decoded RGBA), `19` exported MP3 sounds, total bundle **`8.14 MiB`**.
- **Reproducibility & Validation**: Bit-identical SHA-256 across 2x `--force` builds; incremental skip verified; `tools/validate_native_assets.py` `[starrk] OK`.
- **Parity Report ([generated/reports/starrk_parity_report.json](../generated/reports/starrk_parity_report.json))**: **`58 PASS`**, **`1 PARTIAL`**, `1 PENDING` (`original_runtime_trace`), `0 FAIL`, `0` unsupported events.
  - **Honest SWF Structure Disclosure (`PARTIAL`)**: Original `fighter/starrk.swf` attacker sprites `wj` and `wi` lack valid dictionary hitbox shapes (`hitboxes_by_frame = {}`, `review_required = true`, zero synthetic hitboxes fabricated).
- **Native Verification**: Verified across [tests/phase6a5_3_character_batch.rs](../tests/phase6a5_3_character_batch.rs), [tests/phase6a5_3_rollback.rs](../tests/phase6a5_3_rollback.rs) (`3600f` vs `sasuke_susanoo`), Release `Noise_XX` Invite/Reply `3600f` vs `itachi` (`0xb1e650c479ad9c86`), and UDP LAN `3600f` vs `sasuke_susanoo` (`0xc876cda015223b22`, `0` desyncs).
