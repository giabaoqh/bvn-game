# BVN Native Online — Internal Stance Asset Pipeline & Fingerprinting

Extraction, atlas packing, validation, and cryptographic compatibility closure for `internal_stances.json` in [tools/extract_animations.py](../tools/extract_animations.py), [tools/build_atlas.py](../tools/build_atlas.py), [tools/build_pipeline.py](../tools/build_pipeline.py), [tools/validate_native_assets.py](../tools/validate_native_assets.py), and [tools/audit_character_roster.py](../tools/audit_character_roster.py).

---

## 1. Automated Pipeline Integration (`PIPELINE_VERSION = "6A-5.3"`)

1. **Stance Discovery (`extract_animations.py::_discover_stance_sprite_map`)**:
   - Inspects `PlaceObject2` entries across `main_mc` frames > `startFrame` (`main_mc` frame `3` on `sasuke_susanoo.swf` -> sprite `807`, `须作能乎_40`), adding required stance & child sprite IDs to `discover_conversion_specs()["stance_sprite_ids"]` and build inputs.
2. **Stance Metadata, Collisions & Timelines (`extract_animations.py`)**:
   - Extracts stance movement stats, skills, `enter_events`, timeline events (preserving `main_mc.gotoAndStop(2)` / `addEnergy(-20)` / `setBeHit` / `setDefense`), sprite-scoped hitboxes/hurtboxes (`_extract_sprite_collisions_and_bounds`), projectiles, and `sound_cues`, writing them to `<char>/internal_stances.json` and summarizing each stance onto `character.json::internal_stances`.
3. **Deterministic Atlas Packing (`build_atlas.py`)**:
   - Packs base frames into `atlas_*.png` / `proj_*.png` and each internal stance into `stance_{root_frame}_atlas_*.png` / `stance_{root_frame}_proj_*.png` using shared shelf packing (`--workers 1` reproducible). On `sasuke_susanoo`, base uses `7 + 1` pages (`110.38 MiB` RGBA) and stance `3` uses `10` pages (`133.47 MiB` RGBA).
4. **Validation & Compatibility Closure**:
   - `tools/validate_native_assets.py` checks every stance's clips, conditions, atlas rects, PNG files, and collisions (`sasuke_susanoo` validated cleanly inside `70/70 OK`).
   - `compute_match_asset_fingerprint_with_closures` ([src/simulation/mod.rs](../src/simulation/mod.rs)) incorporates `CharacterData::internal_stances` (`gameplay_fingerprint_sha256` covering both base & stance gameplay data), verified by [tests/phase6a5_3_stance_assets.rs](../tests/phase6a5_3_stance_assets.rs) (`internal_stance_fingerprint_closure_detects_stance_data_tampering`).
   - `audit_character_roster.py` marks `sasuke_susanoo <-> sasuke_susanoo::form_susanoo` edges (`2/2`) as `native_supported = True` while keeping `sasuke_susanoo::form_susanoo` outside `native_ids` (`64` playable entries).
