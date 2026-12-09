# BVN Native Online — Phase 6A-5.3 Completion Report

**Phase**: `Phase 6A-5.3 — Internal Stance System, Energy Overload & Final Character Expansion`  
**Portable Linux Preview Bundle**: `0.1.0-phase6a5.3` (`807M` at `/tmp/bvn-native-0.1.0-phase6a5.3`)  
**Asset Pipeline Version**: `PIPELINE_VERSION = "6A-5.3"`  
**Rollback State Version**: `MATCH_STATE_VERSION = 11`

---

## 1. Executive Summary & Roster Milestone (`55 -> 64` Native Playable Variants, `21/21` Form Edges)

Phase 6A-5.3 implemented deterministic `getEnergy()`, `getEnergyOverload()`, `main_mc::gotoAndStop` (`SwitchInternalStance`), data-driven `InternalStanceDef` + `internal_stances.json` assets/rendering/compatibility closures (`sasuke_susanoo` `main_mc` frames `2 <-> 3`, sprite `807`), `SetBeHitFlag`, `SetDefense`, `SetMove` (`CancelWindows::move_cancel` for `itachi::招2`), AST predicates (`FighterIsInAir`, `FighterSpeedCmp`, `FighterBeHit`, `OwnerActionStateCmp`), obfuscated `addAttacker` argument extraction, and converted all **9 Batch-3 playable variants**:
- `soifon`, `starrk`, `temari`, `jiraiya`, `mayuri`, `juggo`, `itachi`, `sasuke_susanoo` (`RootGrid`), and `gaara_old` (`LegacyOldVariant`).

This brings the native roster to **`64 / 65` playable entries** (`22 / 25` Tier-4 forms audited; `35 / 35` Tier-3 complete; **`19 / 19` `doWanKai` DAG edges** and **`2 / 2` internal stance edges** native), leaving ONLY **`gaara`** (`sandMc_entity`) queued for **Phase 6A-5.4** while keeping `minato` and standalone `sasuke_susanoo::form_susanoo` excluded from playable selection and `Random`.

**Combat API Coverage (`46` Tracked APIs)**: **`45 Supported / 1 Partial (`addAttacker` missing SWF attacker shapes) / 0 Unsupported`** (`moveToTarget`, `getEnergy`, `getEnergyOverload`, `main_mc_gotoAndStop` all promoted to `Supported`).

---

## 2. Release Performance, Snapshot Accounting & RTX 3050 Vulkan Profiling

Measured on `cargo build --release --locked -j 1` (Arch Linux Wayland, NVIDIA GeForce RTX 3050 Laptop GPU `4096 MiB` VRAM, Vulkan `620.73.04`):
- **Headless `--perf-profile --p1 sasuke_susanoo --p2 starrk --stage shuangji`** (`64` variants / `1,595` audio cues):
  - `catalog_discovery_ms`: `3.22 ms` | `metadata_only_ms`: `1.69 ms` | `lazy_closure_2_chars_ms`: `9.75 ms` | `eager_load_all_chars_ms`: `185.31 ms`
  - `sim_3600f_ns_avg`: `878 ns/tick` (`median 0 us / p95 1 us / max 16 us`) | `char_switch_soak_ms` (`128` switches): `7.54 ms` | `synctest_1200f_dist2_ms`: `11.43 ms`
  - `RollbackSnapshot` accounting: `snap_struct_bytes = 1904 B`, `snap_heap_est_bytes = 153 B` (`340 B` during active `--synctest`), `snap_serialized_json_bytes = 4529 B` (`5160 B` `--synctest`)
  - 3-cycle encrypted P2P soak (`Invite/Reply -> Rematch -> ReturnToRoom -> Match 3`): `noise_connect_ms = 255.96 ms`, `0` desyncs (`0x09021b2b49b8909f` across all 3 cycles), `fds = 21 -> 21`, `rss_end = 306,536 KiB`.
- **Live Vulkan GUI Memory (`nvidia-smi` + `/proc/<pid>/status`)**:
  - `kakashi vs karin @ shuangji`: peak GPU VRAM `599 MiB`, `VmRSS = 651,536 KiB`, `open_fds = 104`
  - `sasuke_susanoo vs starrk @ shuangji`: peak GPU VRAM `917 MiB`, `VmRSS = 1,021,116 KiB`, `open_fds = 104`
  - `sasuke_susanoo vs aizen @ shuangji`: peak GPU VRAM **`1,432 MiB`** (`34.9%` of `4096 MiB`), `VmRSS = 1,586,932 KiB`, `open_fds = 104`
  - `aizen vs aizen @ shuangji`: peak GPU VRAM `1,176 MiB`, `VmRSS = 1,290,984 KiB`, `open_fds = 105`.

---

## 3. Verification Matrix Summary

| Check | Result | Scope / Key Output |
| --- | --- | --- |
| `cargo fmt --check` | **PASS** | Zero diffs |
| `cargo clippy --all-targets -j 1 -- -D warnings` | **PASS** | Zero warnings across all 65 targets |
| `cargo test -j 1` | **PASS (`213 / 213`)** | `65` targets incl. `7` new `phase6a5_3_*.rs` suites, `64`-variant smoke, and `sasuke_susanoo` stance rollback |
| `cargo build --locked -j 1` & `--release --locked -j 1` | **PASS** | Clean debug + release binaries |
| `.venv/bin/python -m unittest` (`10` suites) | **PASS (`39 / 39`)** | Includes `test_phase4e` full `64`-variant rebuild sync & `test_phase6a5_3` |
| `.venv/bin/python tools/validate_native_assets.py` | **PASS (`70 / 70`)** | `64` chars + `audio/manifest` + `2` stages + `2` assists + `ui` |
| `audit_character_roster.py --strict` | **PASS** | `65` playable, `21/21` supported form edges (`19` `doWanKai` + `2` internal swap) |
| Canonical Replay Compatibility | **PASS** | `V11` verified (`0x7163aa056e92f1e2` / `0xc08c049d8ab3d060942780789829523d`); `v3..v10` untouched & rejected |
| Release `--synctest` & `--rollback-test` | **PASS** | Distances `2, 4, 6, 8` converged (`0x95522eb28e448a04`) |
| Dual-Process Python Network Matrix (`5` scripts) | **PASS (`34 / 34`)** | `14` LAN + `5` Noise + `5` ICE + `5` Invite + `5` Fallback, `0` desyncs |
| Release Batch-3 UDP LAN (`3x 3600f`), `Noise_XX` Invite (`3x 3600f`) & Fallback | **PASS (`7 / 7`)** | `0` desyncs; `sasuke_susanoo` exercised stance `3` across UDP LAN (`1731` ticks, `335` rb) & `Noise_XX` (`2031` ticks, `308` rb) |
| Portable Linux Bundle `0.1.0-phase6a5.3` (`807M`) | **PASS** | Verified `v11`, `--synctest`, `--internet-invite-test` (`p1_s3=145`), and 4s Wayland RTX 3050 Vulkan launch |

*(Pending manual/external acceptances unchanged: physical 2-machine LAN, real 2-network Internet P2P, manual 2-window Wayland walkthrough, Windows `x86_64` MSVC native build, and Original Flash Runtime Comparison.)*
