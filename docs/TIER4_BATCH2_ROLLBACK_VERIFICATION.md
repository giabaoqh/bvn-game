# BVN Native Online — Tier 4 Batch 2 Rollback, Network & Bundle Verification (`Phase 6A-5.2`)

Deterministic rollback, snapshot accounting, 2-process UDP LAN, encrypted `Noise_XX` + STUN + ICE Invite/Reply, and portable bundle verification for the **5 Tier-4 Batch-2 fighters** (`kakashi`, `kakashi_kamui`, `karin`, `uryuu_ginreigojiaku`, `yoruichi`) plus updated `naruto`, bringing the native roster from `50` to **`55`** variants (`19/19` `doWanKai` transformation chains complete) under `MATCH_STATE_VERSION = 10` and `PIPELINE_VERSION = "6A-5.2"`.

---

## 1. Snapshot Memory & Accounting Audit (`src/netcode/session.rs`, `src/simulation/mod.rs`)

Phase 6A-5.2 expands `RollbackSnapshot` & `MatchSimState::state_hash()` deterministically with attacker entity bindings (`attacker_aliases`), `SkillEntityState::{playing, allow_cross_x, allow_cross_bottom}`, `FighterSimState::{speed_buff_rate_fp, speed_buff_ticks, timeline_vars, hit_vo_overrides}` and reports exact Release telemetry via `--synctest`, `--rollback-test`, and `--perf-profile`:

| Measurement | `--synctest` / `--rollback-test` (`1800f`) | `--perf-profile` (`Release`, `1200f`) | Portable `--perf-profile` (`1200f`) | Notes |
| --- | ---: | ---: | ---: | --- |
| `snap_struct_bytes` (`size_of::<RollbackSnapshot>()`) | `1,904` B | `1,904` B | `1,904` B | Inline struct layout (`+112` B over `v9`) |
| `snap_bytes` (telemetry formula) | `2,200` B | `2,000` B | `2,000` B | Baseline snapshot accounting metric |
| `snap_heap_est_bytes` (`estimate_snapshot_heap_bytes`) | `340` B | `153` B | `153` B | Dynamic `Vec` / `String` / `BTreeMap` capacities |
| `snap_serialized_json_bytes` (`snap_json`) | `4,974` B | `4,367` B | `4,367` B | Canonical JSON serialization footprint |

---

## 2. Canonical Replay Versioning (`v3..v9` Preserved, `v10` Locked)

- **Reason for `MATCH_STATE_VERSION = 9 -> 10`**: Added `ConditionExpr::HasAttacker`, `BindAttackerAlias`, `AttackerControl`, `SkillEntityState::{playing, allow_cross_x, allow_cross_bottom}`, `SetTargetVelocity`/`SetTargetDamping`, `HurtFly` (`as3_action_state = 22` + upward `vy_fp < 0` floor detachment), `SetAllAct`, `SpeedUp` (`60 Hz` timer), `AddTargetQi`/`TransferTargetQiToSelf`, `DefineHitVo`, `MoveOnceScaledVar` (`yh`/`dist`/`loops`/`Loop_num`), `TargetIsInAir`, `FighterEnergyCmp`/`AddEnergy`, complete `19/19` `doWanKai` closure hashes (`kakashi -> kakashi_kamui`, `uryuu -> uryuu_ginreigojiaku`), and `PIPELINE_VERSION = "6A-5.2"` synced character bundles.
- **Canonical `v10` Baseline ([tests/fixtures/bvn_3600f_replay_fixture_v10.json](../tests/fixtures/bvn_3600f_replay_fixture_v10.json))**:
  - `frames`: `3600` (`12` checkpoints)
  - `final_sim_hash`: `0x2e4c33e3fab5bc70`
  - `final_checksum`: `0x307b27174cbc678490e95ef6cc7b0276`
  - `features`: `["assist_summon", "bisha_freeze", "projectile_active", "round_transition_2"]`
- **Historical Compatibility**: `v3`–`v9` replay fixtures (`v9` = `0xbcba4384925d5a7a` / `0x1d22190d2d1d76284dd3e1eb032da24b`) remain completely unmodified and reject cleanly on version mismatch (`v10` vs `v3..v9`).

---

## 3. Rollback, Dual-Process LAN & `Noise_XX` Invite/Reply Verification (`Release`)

All runs below executed directly against `./target/release/bvn-native` with `input_delay = 2`, `3600` frames:

| Transport | Matchup | Stage | Host / Guest Hash | Confirmed | Rollbacks | Desyncs | `dup_entities` |
| --- | --- | --- | --- | --- | --- | ---: | --- |
| UDP LAN | `kakashi` vs `karin` | `desert` | `0x9c83e77ef0b26bba` | `3601, 3601` | — | `0` | `false` |
| UDP LAN | `uryuu_ginreigojiaku` vs `kakashi_kamui` | `shuangji` | `0x64262ef58696ac4c` | `3601, 3601` | — | `0` | `false` |
| UDP LAN | `yoruichi` vs `karin` | `shuangji` | `0xbcbfabc80079233e` | `3601, 3601` | `0` (`host`) | `0` | `false` |
| `Noise_XX` Invite/Reply | `kakashi_kamui` vs `uryuu_ginreigojiaku` | `desert` | `0x8c4d7e7e0f3e5ea4` | `3601, 3601` | `0` (`host`) | `0` | `false` |
| `Noise_XX` Invite/Reply | `kakashi` vs `aizen` | `shuangji` | `0x03112c8ebfa07ed9` | `3601, 3601` | `0` (`host`) | `0` | `false` |
| `Noise_XX` Invite/Reply | `yoruichi` vs `karin` | `shuangji` | `0xbcbfabc80079233e` | `3601, 3601` | `0` (`host`) | `0` | `false` |

- Notice `yoruichi vs karin @ shuangji` produced **bit-identical `0xbcbfabc80079233e`** across both UDP LAN and encrypted `Noise_XX` STUN/ICE Invite/Reply (`path=IceHolePunched`) after all `6A-5.2` edits!
- **Full Python Dual-Process Network Suites (`34` matrix runs + fallback checks)**:
  - `test_lan_dual_process.py`: **14/14 PASS** (`total_rollbacks=117`, `0` desyncs)
  - `test_internet_dual_process.py`: **5/5 PASS** (`0` desyncs)
  - `test_internet_ice_dual_process.py`: **5/5 PASS** (`0` desyncs)
  - `test_internet_invite_dual_process.py`: **5/5 PASS** (`0` desyncs + failure checks)
  - `test_internet_fallback.py`: **5/5 PASS** (`total_rollbacks=17`, `0` desyncs + `[fallback-unconfirmed]` + `[internet-fallback-test]`)

---

## 4. Portable Linux Bundle (`0.1.0-phase6a5.2`) & Performance Telemetry

Packaged cleanly to `/tmp/bvn-native-0.1.0-phase6a5.2` (`723M`, binary `167,063,552` B) and verified from outside the source workspace:
- `--verify-replay-fixture bvn_3600f_replay_fixture_v10.json`: **PASS** (`0x2e4c33e3fab5bc70` / `0x307b27174cbc678490e95ef6cc7b0276`).
- `--synctest` & `--rollback-test` (`dist = 2, 4, 6, 8`, `1800f`): **PASS** (`0x4b23af219f6c5a92`).
- `--internet-invite-test --frames 300`: **PASS** (`0x8eb63c0a83103a5b`).
- `--internet-fallback-test --frames 300`: **PASS** (`0x8eb63c0a83103a5b`, `path=Secure Virtual LAN`).
- `--perf-profile` (portable bundle, `55` variants / `1,365` audio cues):
  - `catalog_discovery_ms`: `1.22 ms` | `metadata_only_ms`: `0.84 ms` | `lazy_closure_2_chars_ms`: `7.65 ms` (`4` closure variants) | `eager_load_all_chars_ms`: `112.02 ms` (`55` variants)
  - `sim_3600f_ns_avg`: `667 ns` (`median=0us, p95=1us, max=20us`) | `synctest_1200f_dist2_ms`: `10.19 ms`
  - `3-match Noise_XX soak`: `noise_connect_ms=257.21 ms`, `desyncs=0` (`0x3409e7d1247addb5`)
  - `VmRSS`: `36,848 -> 95,312 -> 266,612 KiB`, `fds: 21 -> 21` (`0` leak)
  - `ui_ecs_headless_soak`: `101 -> 331 -> 102` entities, `median=75us, p95=899us, max=2453us`
- **4s Wayland GUI Boot Smoke Test**: Initialized Wayland window (`BVN Native Online`) on Arch Linux + NVIDIA GeForce RTX 3050 Laptop GPU (`driver 620.73.04`, `Vulkan`) cleanly. Interactive 2-window GUI walkthrough, physical LAN 2-machine, real 2-network Internet P2P, Windows `x86_64` MSVC native build, and Original Flash Runtime Comparison remain `Pending`.
