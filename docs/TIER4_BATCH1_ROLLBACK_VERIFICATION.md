# BVN Native Online — Tier 4 Batch 1 Rollback, Network & Bundle Verification (`Phase 6A-5.1`)

Deterministic rollback, snapshot accounting, 2-process UDP LAN, encrypted `Noise_XX` + STUN + ICE Invite/Reply, and portable bundle verification for the **7 Tier-4 Batch-1 fighters** (`aizen`, `byakuya_bankai`, `ichigo_vizored_half`, `itachi_old`, `kenpachi`, `lee`, `orihime`), bringing the native roster from `43` to **`50`** variants under `MATCH_STATE_VERSION = 9` and `PIPELINE_VERSION = "6A-5.1"`.

---

## 1. Snapshot Memory & Accounting Audit (`src/netcode/session.rs`, `src/simulation/mod.rs`)

Phase 6A-5.1 distinguishes static Rust struct size from dynamic heap allocations (`Vec`, `String`, `BTreeMap`, `SkillEntityState` entries) via `estimate_snapshot_heap_bytes(&RollbackSnapshot)` (`src/netcode/session.rs:59`) instead of treating `size_of::<RollbackSnapshot>()` as total memory:

| Measurement | `--synctest` / `--rollback-test` (`1800f`) | `--perf-profile` (`Release`, `1200f`) | Notes |
| --- | ---: | ---: | --- |
| `snap_struct_bytes` (`size_of::<RollbackSnapshot>()`) | `1,792` B | `1,792` B | Fixed inline stack/struct layout |
| `snap_bytes` (legacy struct+baseline formula) | `2,088` B | `1,888` B | Base snapshot telemetry |
| `snap_heap_est_bytes` (`estimate_snapshot_heap_bytes`) | `340` B | `153` B | Dynamic `Vec` / `String` / `BTreeMap` capacities |
| `snap_serialized_json_bytes` (`snap_json`) | `4,675` B | `4,132` B | Canonical JSON serialization footprint |

- All counter (`hurt_action`), grab (`cancel_windows.catch1`/`catch2`), `MoveTargetState::prev_target_apply_g`, and `HitVoOverride` fields are deterministically mixed into `MatchSimState::state_hash()` and cloned on every GGRS `SaveGameState` / `LoadGameState`.

---

## 2. Canonical Replay Versioning (`v3..v8` Preserved, `v9` Locked)

- **Reason for `MATCH_STATE_VERSION = 8 -> 9`**: Added counter intercept (`setHurtAction`), grab priority (`setCatch1`/`setCatch2` + `allowCatch`), resource mutations (`addHpPercent`/`loseHp`/`loseEnergy` + `FighterHpCmp`), `SetTargetApplyG`, `MoveTarget` `prev_target_apply_g` ownership fixes across `apply_be_hit`/`JustHitToPlay`/`EndWanKai`/`Dead`, `"万解W"`/`"万解S"` input routing, and added `ichigo_vizored_half` into the `ichigo` closure fingerprint.
- **Canonical `v9` Baseline (`tests/fixtures/bvn_3600f_replay_fixture_v9.json`)**:
  - `frames`: `3600` (`12` checkpoints)
  - `final_sim_hash`: `0xbcba4384925d5a7a`
  - `final_checksum`: `0x1d22190d2d1d76284dd3e1eb032da24b`
  - `features`: `["assist_summon", "bisha_freeze", "projectile_active", "round_transition_2"]`
- **Historical Compatibility**: `v3`, `v4`, `v5`, `v6`, `v7`, and `v8` replay fixtures (`0x855fa986a962b0a8` / `0x059671026905dff03f5e56cd5cbfc933`) remain completely unmodified and reject cleanly on version mismatch (`fixture sim_version 8 != local 9`).

---

## 3. Rollback, Dual-Process LAN & `Noise_XX` Invite/Reply Verification (`Release`)

All runs below executed directly against `./target/release/bvn-native` with `input_delay = 2`, `3600` frames:

| Transport | Matchup | Stage | Host / Guest / `--lan-ref` Hash | Confirmed | Rollbacks | Desyncs | `dup_entities` |
| --- | --- | --- | --- | --- | --- | ---: | --- |
| UDP LAN | `orihime` vs `aizen` | `desert` | `0x81fa4a1180b09bc4` | `3601, 3601` | `0, 7` | `0` | `false` |
| UDP LAN | `lee` vs `kenpachi` | `shuangji` | `0xb3cf57e5124c3622` | `3601, 3601` | `0, 7` | `0` | `false` |
| `Noise_XX` Invite/Reply | `orihime` vs `aizen` | `desert` | `0x81fa4a1180b09bc4` | `3601, 3601` | `0, 0` | `0` | `false` |
| `Noise_XX` Invite/Reply | `byakuya_bankai` vs `itachi_old` | `shuangji` | `0x2a04cf152e9d33d4` | `3601, 3601` | `0, 0` | `0` | `false` |
| `Noise_XX` Invite/Reply | `ichigo_vizored_half` vs `orihime` | `desert` | `0x76d19ebe2fddd91c` | `3601, 3601` | `0, 0` | `0` | `false` |

- Notice `orihime vs aizen @ desert` produced **bit-identical `0x81fa4a1180b09bc4`** across `--lan-ref`, dual-process UDP LAN (with `7` rollbacks), and encrypted `Noise_XX` STUN/ICE Invite/Reply!
- **Full Python Dual-Process Network Suites (`34` matrix runs + fallback checks)**:
  - `test_lan_dual_process.py`: **14/14 PASS** (`117` rollbacks, `0` desyncs)
  - `test_internet_dual_process.py`: **5/5 PASS** (`0` desyncs)
  - `test_internet_ice_dual_process.py`: **5/5 PASS** (`0` desyncs)
  - `test_internet_invite_dual_process.py`: **5/5 PASS** (`0` desyncs + failure checks)
  - `test_internet_fallback.py`: **5/5 PASS** (`22` rollbacks, `0` desyncs + `[fallback-unconfirmed]` + `[internet-fallback-test]`)

---

## 4. Portable Linux Bundle (`0.1.0-phase6a5.1`) & Performance Telemetry

Packaged cleanly to `/tmp/bvn-native-0.1.0-phase6a5.1` (`699M`, binary `167,002,624` B) and verified from outside the source workspace:
- `--verify-replay-fixture bvn_3600f_replay_fixture_v9.json`: **PASS** (`0xbcba4384925d5a7a` / `0x1d22190d2d1d76284dd3e1eb032da24b`).
- `--synctest` & `--rollback-test` (`dist = 2, 4, 6, 8`, `1800f`): **PASS** (`0x8e7d4a76c3fa27fa`).
- `--internet-invite-test --frames 300`: **PASS** (`0xbda71a57dfa27dd8`).
- `--internet-fallback-test --frames 300`: **PASS** (`0xbda71a57dfa27dd8`, `path=Secure Virtual LAN`).
- `--perf-profile` (portable bundle):
  - `catalog_discovery_ms`: `2.07 ms` | `metadata_only_ms`: `1.25 ms` | `lazy_closure_2_chars_ms`: `9.77 ms` (`4` closure variants) | `eager_load_all_chars_ms`: `108.59 ms` (`50` variants)
  - `sim_3600f_ns_avg`: `648 ns` (`median=0us, p95=1us, max=10us`) | `synctest_1200f_dist2_ms`: `9.70 ms`
  - `3-match Noise_XX soak`: `noise_connect_ms=256.96 ms`, `desyncs=0` (`0xd55fb30faab3681c`)
  - `VmRSS`: `36,752 -> 89,660 -> 245,560 KiB`, `fds: 25 -> 25` (`0` leak)
  - `ui_ecs_headless_soak`: `101 -> 311 -> 102` entities, `median=86us, p95=977us, max=2614us`
- **4s Wayland GUI Boot Smoke Test**: Initialized Wayland window (`BVN Native Online`) on Arch Linux + NVIDIA GeForce RTX 3050 Laptop GPU (`driver 620.73.04`, `Vulkan`) cleanly. Interactive 2-window GUI walkthrough, physical LAN 2-machine, real 2-network Internet P2P, Windows `x86_64` MSVC native build, and Original Flash Runtime Comparison remain `Pending`.
