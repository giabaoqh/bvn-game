# BVN Native Online — Tier 4 Character Batch 3 (`9` Fighters -> `64 / 65` Native)

Summary of the **9 Batch-3 Tier-4 playable variants** ported in **Phase 6A-5.3 (`PIPELINE_VERSION = "6A-5.3"`)**, raising native roster coverage from `55 -> 64 / 65` playable entries and completing `2 / 2` internal stance swap edges while keeping `gaara` (`sandMc_entity`), `minato`, and standalone `sasuke_susanoo::form_susanoo` outside playable selection.

---

## 1. Converted Variants Summary

| Variant | Role (`select.xml`) | Bundle / Atlases | Reproducibility (`2x --force`) | Asset Validator | Parity Summary (`generated/reports/`) |
| --- | --- | --- | --- | --- | --- |
| [`soifon`](./SOIFON_NATIVE_PORT.md) | `RootGrid` | `5.45 MiB` (`1+2` pages, `1332` frames) | Bit-identical SHA-256 | `OK` | `51 PASS / 0 PARTIAL / 1 PENDING` |
| [`starrk`](./STARRK_NATIVE_PORT.md) | `RootGrid` | `8.14 MiB` (`3+1` pages, `1273` frames) | Bit-identical SHA-256 | `OK` | `58 PASS / 1 PARTIAL (wj,wi empty) / 1 PENDING` |
| [`temari`](./TEMARI_NATIVE_PORT.md) | `RootGrid` | `6.81 MiB` (`7+1` pages, `1250` frames) | Bit-identical SHA-256 | `OK` | `48 PASS / 0 PARTIAL / 1 PENDING` |
| [`jiraiya`](./JIRAIYA_NATIVE_PORT.md) | `RootGrid` | `6.83 MiB` (`4+1` pages, `1255` frames) | Bit-identical SHA-256 | `OK` | `63 PASS / 0 PARTIAL / 1 PENDING` |
| [`mayuri`](./MAYURI_NATIVE_PORT.md) | `RootGrid` | `5.78 MiB` (`2+2` pages, `1230` frames) | Bit-identical SHA-256 | `OK` | `49 PASS / 0 PARTIAL / 1 PENDING` |
| [`juggo`](./JUGGO_NATIVE_PORT.md) | `RootGrid` | `2.55 MiB` (`1+1` pages, `1322` frames) | Bit-identical SHA-256 | `OK` | `58 PASS / 0 PARTIAL / 1 PENDING` |
| [`itachi`](./ITACHI_NATIVE_PORT.md) | `RootGrid` | `9.20 MiB` (`6+3` pages, `1412` frames) | Bit-identical SHA-256 | `OK` | `62 PASS / 1 PARTIAL (fenshen0 empty) / 1 PENDING` |
| [`gaara_old`](./GAARA_OLD_NATIVE_PORT.md) | `LegacyOldVariant` | `7.05 MiB` (`1+3` pages, `1251` frames) | Bit-identical SHA-256 | `OK` | `52 PASS / 0 PARTIAL / 1 PENDING` |
| [`sasuke_susanoo`](./SASUKE_SUSANOO_NATIVE_PORT.md) | `RootGrid` + Stance `3` | `30.19 MiB` (`7+1` base + `10` stance pages) | Bit-identical SHA-256 | `OK` | `66 PASS / 1 PARTIAL (susanoo1,xiaoshi,susanoo empty) / 1 PENDING` |

---

## 2. Pipeline & Roster Integrity Guarantees

- Targeted FFDec extraction exported only required sprites + sound tags per SWF cleanly (`all 9` incremental skip passes confirmed).
- Full [test_phase4e.py](../tools/test_phase4e.py) re-synchronized all `64` character bundles onto `PIPELINE_VERSION = "6A-5.3"`, preserving canonical `bvn_3600f_replay_fixture_v11.json` byte-for-byte.
- [tests/phase6a5_3_character_batch.rs](../tests/phase6a5_3_character_batch.rs) validates zero `EventCategory::Unsupported` across all clips and attackers of all 9 Batch-3 bundles and executes 240-frame dual-run determinism across all `64` variants (`0` mismatches).
- [tests/phase6a5_3_roster_selection.rs](../tests/phase6a5_3_roster_selection.rs) verifies P1/P2 independent cursor bounds, `gaara_old` (`LegacyOldVariant`, missing parent `gaara`), and `Random` filters excluding `minato`, `sasuke_susanoo::form_susanoo`, and `gaara`.
