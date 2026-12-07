# BVN Native Online — Character Conversion & Verification Guide

Practical developer checklist for auditing, converting, validating, and determinism-testing characters ported from legal BVN 3.5 SWF/XML inputs.

---

## 1. Pre-Flight Checks (Before Porting a Fighter)

1. Run the deterministic catalog auditors & Tier-3 planner:
   ```sh
   python3 tools/audit_character_roster.py --strict
   python3 tools/audit_character_mechanics.py
   python3 tools/audit_animation_coverage.py
   python3 tools/generate_tier3_plan.py
   ```
2. Check the target character in `generated/catalog/mechanics_matrix.json` and `generated/catalog/animation_coverage.json`:
   - Confirm `unsupported_mechanics`: every mechanic listed as `Unsupported` (outside the Phase 6A-2 global parity fixes) **must** have an implemented deterministic subsystem in `src/` before the character is marked playable.
   - Check `ckm_probe_markers` and `special_mc_instances`: if non-empty (`kakashi_kamui`, `obito`, `obito_trueColors`, `gaara`), extend `tools/extract_animations.py` / simulation probes first.
   - Check `review_required`: when `true`, export scripts via `tools/export_swf.py` (`--types script`) and inspect exact `.as` frame functions manually.

## 2. Exporting Raw Assets from SWF (Legal Local Copy Only)

1. Never edit files in `original/` or `imported/`.
2. Export target SWF assets using FFDec:
   ```sh
   python3 tools/export_swf.py ~/.local/bin/ffdec imported/assets/fighter/<swf>.swf exported/<char_or_swf> --types script,sprite,sound
   ```
3. For multi-variant SWFs (where multiple `startFrame` forms live inside `main_mc`, such as `ichigo.swf`, `naruto.swf`, `byakuya.swf`, `sasuke.swf`), verify `action_sprite_id` from `character_catalog.json` and pass `--select-id <sprite_id>` if exporting raw frames into `<variant>_raw` directories.
4. For forms with `clip_depth` masks (`16` forms, including `aizen`, `jiraiya`, `ogihci_bankai`, `kenshin_slash`), rely on FFDec sprite PNG export so masks are rasterized cleanly.

## 3. Extracting Native Bundles & Building Atlases

1. Confirm `character.json`, `animations.json`, `collision.json`, `projectiles.json`, `nested_animations.json`, `sound_cues.json`, and `atlas.json` + PNG pages are generated into `generated/characters/<id>/` via `build_pipeline.py --character <id>` (atomic `.staging` build -> validation -> swap).
2. Run static test case generation and parity verification:
   ```sh
   .venv/bin/python tools/generate_character_test_cases.py generated/characters/<id> --out generated/reports/<id>_test_cases.json
   .venv/bin/python tools/verify_character_parity.py <id> --out generated/reports/<id>_parity_report.json
   .venv/bin/python tools/validate_native_assets.py
   ```

## 4. Determinism, Parity & Rollback Acceptance

Every newly ported character must pass all checks before merge:
1. **Unit & Asset Tests**: `cargo test -j 1` and `.venv/bin/python -m unittest discover -s tools -v`.
2. **Headless GGRS Rollback SyncTest**: verify `0` desyncs across prediction windows `2, 4, 6, 8` (`--synctest` / `--rollback-test`).
3. **Transformation Graph Validation**: `CharacterRegistry::validate_transformation_targets_strict()` passes if all transformation targets are ported, with `0` cycles (`doWanKai`).
4. **Canonical Replay & Multiplayer Invariants**: verify `tests/fixtures/bvn_3600f_replay_fixture_v8.json` (`MATCH_STATE_VERSION = 8`, keeping historical `v3`..`v7` fixtures preserved untouched on disk) and dual-process UDP + encrypted `Noise_XX` determinism without touching netcode security invariants.
