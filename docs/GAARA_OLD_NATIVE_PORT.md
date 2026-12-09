# Native Character Port Report: `gaara_old` (Tier 4 — Batch 3)

Converted at `PIPELINE_VERSION = "6A-5.3"` from `imported/assets/fighter/gaara_old.swf`.

- **Selection Role (`select.xml:42`)**: `RosterSelectRole::LegacyOldVariant` (`comic_type = 1`, Naruto; `moreFighter` submenu child of missing parent `gaara`, excluded cleanly from `RootGrid` & `Random` per selection policy).
- **Asset Summary**: `1251` timeline frames (`1244` non-empty), `1` base atlas page + `3` projectile pages (`45.04 MiB` decoded RGBA), `0` embedded SWF sounds (verified via un-filtered `--types sound` export), total bundle **`7.05 MiB`**.
- **Extractor Fix (`addAttacker` Nested Literal)**: Fixed `"x".addAttacker("prop", {(val): null})` step `2c` in [tools/extract_animations.py](../tools/extract_animations.py) (`gaara_old@270`, `unknown_conds = 0`).
- **Reproducibility & Validation**: Bit-identical SHA-256 across 2x `--force` builds; incremental skip verified; `tools/validate_native_assets.py` `[gaara_old] OK`.
- **Parity Report ([generated/reports/gaara_old_parity_report.json](../generated/reports/gaara_old_parity_report.json))**: **`52 PASS`**, `0 PARTIAL`, `1 PENDING` (`original_runtime_trace`), `0 FAIL`, `0` unsupported events.
- **Native Verification**: Verified in [tests/phase6a5_3_character_batch.rs](../tests/phase6a5_3_character_batch.rs), [tests/phase6a5_3_roster_selection.rs](../tests/phase6a5_3_roster_selection.rs) (missing parent `gaara` submenu behavior), [tests/phase6a5_3_rollback.rs](../tests/phase6a5_3_rollback.rs) (`itachi vs gaara_old` 1800f SyncTest `dist = 2,4,6,8`), and Release UDP LAN `3600f` vs `itachi` (`0x0072a8b3e2f89527`, `0` desyncs).
