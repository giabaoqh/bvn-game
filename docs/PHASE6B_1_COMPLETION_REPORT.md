# BVN Native Online — Phase 6B-1 Completion Report

**Phase**: `Phase 6B-1 — Full Stage Conversion, Map Rendering, Collision Geometry & Stage Selection`  
**Portable Linux Preview Bundle**: `0.1.0-phase6b1` (`870M` with local test assets at `/tmp/bvn-native-0.1.0-phase6b1`; `160M` engine-only at `/tmp/bvn-native-0.1.0-phase6b1-engine`)  
**Asset Pipeline Version**: `PIPELINE_VERSION = "6B-1"`  
**Rollback State Version**: `MATCH_STATE_VERSION = 12` (canonical `V3–V12` historical replay fixtures preserved untouched)

---

## 1. Executive Summary (`2 -> 19 / 19` Native Playable Stages)

- **Catalog Reconciliation (`19` vs `20`)** ([docs/PHASE6B_1_STAGE_CATALOG_AUDIT.md](file:///home/giabaoqh/Projects/bvn-native/docs/PHASE6B_1_STAGE_CATALOG_AUDIT.md), [generated/catalog/stage_catalog.json](file:///home/giabaoqh/Projects/bvn-native/generated/catalog/stage_catalog.json)):
  - Reconciled [imported/assets/config/map.xml](file:///home/giabaoqh/Projects/bvn-native/imported/assets/config/map.xml): **`19` playable stage SWFs** (`124` total `FloorVO`s across `15` multi-floor maps + `4` 0-floor maps) + **`1` `random` UI selector entry** (`map/random.png`, no SWF), zero unlinked map SWFs or Mosou maps.
- **Data-Driven Stage Conversion Pipeline & `17` Missing Maps Converted** ([tools/extract_stages.py](file:///home/giabaoqh/Projects/bvn-native/tools/extract_stages.py), [tools/audit_stage_catalog.py](file:///home/giabaoqh/Projects/bvn-native/tools/audit_stage_catalog.py), [tools/verify_stage_parity.py](file:///home/giabaoqh/Projects/bvn-native/tools/verify_stage_parity.py)):
  - Targeted FFDec `--types sprite` export completed for all `17` missing maps (`Batch A/B/C`: `xianshi`, `liuhunjie`, `jingyantin`, `shihunjietongdao`, `jianchang`, `zoulang`, `neixin`, `muyecun`, `wenquan`, `pubu`, `louding`, `yuzhibocun`, `senlin`, `wuyingcun`, `mountain`, `snow`, `woods`).
  - Converted all `17` stages with atomic `.staging` validation, `thumbnail.png` bundling, and `sort_keys=True` determinism; `2x` independent conversions across all `122` generated files in the `17` new stages produced **`0` SHA-256 diffs** (`100%` bit-identical).
  - Generated `19 / 19` machine-readable stage parity reports (`generated/reports/stage_*_parity_report.json`), `0` unsupported events, honestly disclosing baked `logo4399`/`logo_mine` watermarks inside parent `map` sprites and hidden `floor` debug collision exclusion (`MapMain.as`).
- **Engine Lazy Loading, Rendering & Paginated Stage Selection** ([docs/STAGE_RENDERING_AND_SELECTION_ARCHITECTURE.md](file:///home/giabaoqh/Projects/bvn-native/docs/STAGE_RENDERING_AND_SELECTION_ARCHITECTURE.md)):
  - Filtered visual `"floor"` debug collision boxes out of `sync_stage_layers_and_camera`, added camera-pan interpolation for `1500px` wide `bg` panoramas (`mountain`, `woods`) and `(cam_x - center) * 0.1` parallax + `0.5` optical alpha fade for `front`/`front_fix` layers ([src/rendering/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/rendering/mod.rs)).
  - Added `build_stage_render_registry_for_stage` so `MatchLoading` ([src/app_state.rs](file:///home/giabaoqh/Projects/bvn-native/src/app_state.rs)) only uploads textures for the selected stage (`18/19` unselected stage slots stay unloaded).
  - Ordered `StageRegistry` ([src/stage/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/stage/mod.rs)) by canonical `map.xml` UI order, added SplitMix64 `resolve_random_stage_id`, upgraded `StageSelection` ([src/ui/menus.rs](file:///home/giabaoqh/Projects/bvn-native/src/ui/menus.rs)) to a responsive `4×2` paginated grid supporting `Random Stage` + all `19` stages (`800×600`..`2560×1440`), and wired `Random Stage` host->guest deterministic resolution & rematch re-roll across [src/netcode/lobby.rs](file:///home/giabaoqh/Projects/bvn-native/src/netcode/lobby.rs) and [src/ui/multiplayer.rs](file:///home/giabaoqh/Projects/bvn-native/src/ui/multiplayer.rs).
- **Phase 6B-2 Assist Preparation (Zero New Assists Converted)**:
  - Audited all `37` assist SWFs in [tools/generate_assist_plan.py](file:///home/giabaoqh/Projects/bvn-native/tools/generate_assist_plan.py) -> [generated/catalog/assist_dependency_plan.json](file:///home/giabaoqh/Projects/bvn-native/generated/catalog/assist_dependency_plan.json) and [docs/PHASE6B_2_ASSIST_CONVERSION_PLAN.md](file:///home/giabaoqh/Projects/bvn-native/docs/PHASE6B_2_ASSIST_CONVERSION_PLAN.md).

---

## 2. Final Verification Results

| Check | Result | Scope / Key Output |
| --- | --- | --- |
| `cargo fmt --check` | **PASS** | Zero diffs |
| `cargo clippy --all-targets -j 1 -- -D warnings` | **PASS** | Zero warnings across all targets |
| `cargo build --locked -j 1` & `--release --locked -j 1` | **PASS** | Clean debug + release (`167,165,752` B) |
| `cargo test -j 1` | **PASS (`224 / 224`)** | `67` test binaries incl. `7` new tests in [tests/phase6b1_stages.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6b1_stages.rs) (`0` failed, `0` ignored) |
| `unittest` non-mutating Python suites (`13` files) | **PASS (`54 / 54`)** | Includes [tools/test_phase6b1.py](file:///home/giabaoqh/Projects/bvn-native/tools/test_phase6b1.py) (`5/5 OK`); *(global `test_phase4e` excluded from mutating `hashes.json`)* |
| `validate_native_assets.py` | **PASS (`88 / 88 OK`)** | `65` chars + `19` stages + `2` assists + `audio/manifest` + `ui` |
| `validate_native_assets.py --check-completeness` | **19/19 stages, 65/65 chars** | Honestly reports `2/37` assists (6B-2) and `10/65` open `attacker_hitbox_integrity` |
| `audit_character_roster.py --strict` | **PASS** | `65` playable, `11` NPCs, `37` assists, `19` `doWanKai` + `2` stance edges |
| `examples/stage_matrix.rs --frames 300 --jobs 4` | **PASS (`1,235 / 1,235`)** | `65 × 19` ordered matchups with checkpoint replay verify (`0 FAIL`) |
| Canonical `V12` Replay + `--synctest` + `--rollback-test` | **PASS** | `V12`: `0x2071d8acc4e5fbf1` / `0x17f43e2b74a38e1a6e144e7e4e2c935b`; `SyncTest 2,4,6,8`: `0xdebbfb0e6b0f8edd` |
| `5` Python Dual-Process Network Suites | **PASS (`34 / 34`)** | `14` LAN + `5` Noise + `5` ICE + `5` Invite/Reply + `5` Fallback (`0` desyncs) |
| Release `3600f` New-Stage LAN & `Noise_XX` Invite (`6/6`) + Fallback/Invite (`2/2`) | **PASS (`8 / 8`)** | `woods` (`0x5eb8cb57f08697f4`), `senlin` (`0x727948b98667cbf7`), `jianchang` (`0x2448424bf4f9eae4`), `jingyantin` (`0x5d8d6c81533117b8`), `wenquan` (`0x948053db04ee71f5`), `louding` (`0x283b3ec8ebf7238f`), `0` desyncs |
| Portable Preview `0.1.0-phase6b1` (`870M` / `160M` engine) | **PASS** | Verified standalone V12 replay, `--synctest`, `--perf-profile`, and 4s Wayland RTX 3050 Vulkan boot (`21/21` textures loaded) |

---

## 3. Scope Closure & Pending External Acceptance

- **Phase 6B-1 Full Stage Port (`19 / 19` Playable + `Random Stage`)**: **COMPLETE** in asset pipeline, simulation, lazy loading, Stage Selection UI, and localhost networking.
- **Pending Beyond Phase 6B-1**: Phase 6B-2 (`35` remaining assists), Phase 6B-3 (`moreFighter` interactive Character Selection tray), manual Wayland/Niri multi-window interactive GUI check, Windows `x86_64` MSVC build verification, physical 2-machine LAN & 2-network Internet P2P acceptance, and Flash visual/runtime comparison (prohibited at runtime under `AGENTS.md`).
