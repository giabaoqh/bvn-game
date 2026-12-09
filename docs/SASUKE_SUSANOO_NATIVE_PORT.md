# Native Character Port Report: `sasuke_susanoo` (Tier 4 — Batch 3 + Internal Stance)

Verification summary for **`sasuke_susanoo`** (`宇智波·佐助 须佐能乎`) and its integrated internal stance **`form_susanoo`** (`main_mc` frame `3`, sprite `807`) converted at `PIPELINE_VERSION = "6A-5.3"`.

---

## 1. Source, Selection Role & Bundle Inventory

- **Catalog Entry**: `id = "sasuke_susanoo"`, `comic_type = 1` (Naruto), `select.xml:32` `<item moreFighter="sasuke_susanoo_old">sasuke_susanoo</item>` (**`RosterSelectRole::RootGrid`**; `sasuke_susanoo_old` sits in its submenu, while `form_susanoo` stays `ExcludedInternal` standalone).
- **SWF Source**: `imported/assets/fighter/sasuke_susanoo.swf` (`main_mc` frame `2`, sprite `1015`, `1680` frames, `1669` non-empty, base `7+1` atlas pages, `110.38 MiB` RGBA) + `internal_stances.json` stance frame `3` (sprite `807`, `10` stance atlas pages, `133.47 MiB` RGBA; total bundle **`30.19 MiB`**).
- **Determinism & Build Integrity**: 2x independent `--force` builds produced bit-identical SHA-256 hashes across all `.json` and `.png` files; incremental rebuild skipped cleanly; `validate_native_assets.py` `[sasuke_susanoo] OK`.

---

## 2. Mechanics & Parity Coverage

- **Special Mechanics Active**:
  - `main_mc.gotoAndStop(3)` transitions via `砍3须佐` (`frame 598`), `招2` (`frame 634`, gated by `energy > 30`), `砍技1须佐` (`frame 681`), and `上必杀` (`frame 1038`).
  - Stance `3` (`form_susanoo`) activates `is_steel_body`, distinct movement speed, stance attack/skill timelines, `FighterEnergyOverload` / `energy < 20` fallback transitions (`main_mc.gotoAndStop(2)`), `addEnergy(-20)`, `setBeHit`, `setDefense`, and `瞬步` exit back to base frame `2`.
- **Parity Report ([generated/reports/sasuke_susanoo_parity_report.json](../generated/reports/sasuke_susanoo_parity_report.json))**:
  - `66 PASS`, `1 PARTIAL`, `1 PENDING` (`original_runtime_trace` — Flash forbidden by `AGENTS.md`), `0 FAIL`.
  - **Honest SWF Structure Disclosure (`PARTIAL`)**: Original `fighter/sasuke_susanoo.swf` attacker sprites `susanoo1`, `xiaoshi`, and `susanoo` contain empty hitbox definitions in the SWF dictionary and are preserved honestly with `hitboxes_by_frame = {}` (`review_required = true`, zero synthetic hitboxes added).

---

## 3. Native Combat, Rollback & Vulkan Verification

- Covered by [tests/phase6a5_3_character_batch.rs](../tests/phase6a5_3_character_batch.rs) (`上必杀` entering `active_stance_frame == 3` with `is_steel_body`), [tests/phase6a5_3_rollback.rs](../tests/phase6a5_3_rollback.rs) (`3600f` vs `starrk` & `300f` vs `juggo` SyncTest `dist = 2, 4, 6, 8`), real UDP LAN `3600f` vs `starrk` (`0xc876cda015223b22`, `p1_s3 = 1731` ticks, `335` rollbacks, `0` desyncs), `Noise_XX` Invite/Reply `3600f` vs `jiraiya` (`0x8c2346522b4cb760`, `p1_s3 = 2031` ticks, `308` rollbacks, `0` desyncs), Secure Fallback vs `itachi` (`p1_s3 = 146`), and RTX 3050 Vulkan GUI runs (`917 MiB` VRAM vs `starrk`, `1432 MiB` vs `aizen`).
