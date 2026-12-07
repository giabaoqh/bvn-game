# BVN Native Online — Data-Driven Character Conversion Pipeline (`6A-4.1`)

Architecture and operational contract of the catalog-driven, dependency-aware, incremental character asset conversion pipeline ([tools/extract_animations.py](file:///home/giabaoqh/Projects/bvn-native/tools/extract_animations.py), [tools/build_atlas.py](file:///home/giabaoqh/Projects/bvn-native/tools/build_atlas.py), [tools/build_pipeline.py](file:///home/giabaoqh/Projects/bvn-native/tools/build_pipeline.py), [tools/generate_tier3_plan.py](file:///home/giabaoqh/Projects/bvn-native/tools/generate_tier3_plan.py)).

---

## 1. Catalog-Driven Discovery (Zero Hardcoded `VARIANTS`)

`discover_conversion_specs()` replaces the legacy static 5-character `VARIANTS` map by joining three deterministic catalogs + XML config:
1. `generated/catalog/character_catalog.json`: enumerates all **65** playable entries (`id`, `url`, `start_frame`, `main_mc_frame`, `action_sprite_id`, `action_sprite_symbol`, `swf_frame_count`, `swf_label_count`, `transformation_targets`, portrait paths, `native_status`).
2. `generated/catalog/mechanics_matrix.json`: per-form `detected_mechanics`, `porting_tier` (`1..4`).
3. `generated/catalog/animation_coverage.json`: per-form `ckm_probe_markers` and `special_mc_instances`.
4. `imported/assets/config/fighter.xml`: fallback when prebuilt catalog JSON is absent.

`resolve_character_io_paths(cid, url, sprite_id, action_sym)` resolves exported scripts, raw sprite directories (`exported/<stem>_<id>_raw/sprites/DefineSprite_<sprite_id>...` or `exported/<cid>/sprites/DefineSprite_<sprite_id>...`), and exported sounds consistently for both `extract_animations.py` and `build_atlas.py`.

---

## 2. Pre-Flight Dependency & Readiness Analyzer

Before extracting frames or packing atlases, `analyze_character_dependencies(cid, specs, fighter_by_id, generated_root)` checks:
- Source SWF presence, mapped `action_sprite_id`, and portrait PNG existence (`INVALID_SOURCE` on error).
- Exported FFDec `main_mc.as`, action sprite timeline script (`sprite_id`), and frame PNG directory (`BLOCKED_DEPENDENCY`).
- Missing `doWanKai` target bundles (surfaces explicit warning while keeping asset conversion valid).
- Unimplemented combat APIs against `NATIVE_SUPPORTED_MECHANICS` (**27** APIs) & `NATIVE_PARTIAL_MECHANICS` (**3** APIs) plus `*ckm` probes / `sandMc` entities / `moveTarget` (`BLOCKED_MECHANICS` unless `--allow-assets-only` is passed).

Every target receives one canonical status: `SUCCESS`, `ASSETS_ONLY`, `BLOCKED_MECHANICS`, `BLOCKED_DEPENDENCY`, `INVALID_SOURCE`, or `FAILED`.

---

## 3. Deterministic Incremental Caching & Atomic Promotion

- **Pure Byte Digests (`compute_files_digest`)**: hashes relative file path, file size, and SHA-256 of content bytes along with `PIPELINE_VERSION = "6A-4.1"`. Timestamps (`st_mtime_ns`) are excluded so clean clones/rebuilds stay bit-for-bit reproducible.
- **Sorted Output**: all JSON artifacts (`character.json`, `animations.json`, `atlas.json`, `collision.json`, `conversion_report.json`, etc.) serialize with `sort_keys=True`.
- **Atomic Staging & Promotion (`build_pipeline.py`)**: builds each dirty character inside `generated/.staging/characters/<cid>`, runs `validate_native_assets.validate_character_dir(..., require_phase4c=True)`, and atomically promotes into `generated/characters/<cid>` only if zero validation errors occur—never half-overwriting a valid live bundle.
- **CLI Controls**: `--character <id>`, `--characters a,b`, `--tier <1..4>`, `--dry-run`, `--allow-assets-only`, `--force`, `--workers N`, and `--report` (writes `generated/reports/pipeline_build_report.json`).
