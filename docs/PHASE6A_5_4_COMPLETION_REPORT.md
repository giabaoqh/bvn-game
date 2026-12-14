# BVN Native Online — Phase 6A-5.4 Completion Report

**Phase**: `Phase 6A-5.4 — Gaara Sand Entity System, Final Character Port & Full Roster Verification`  
**Portable Linux Preview Bundle**: `0.1.0-phase6a5.4` (`792M` full local test preview at `/tmp/bvn-native-0.1.0-phase6a5.4`; `160M` engine-only stage at `/tmp/bvn-native-0.1.0-phase6a5.4-engine`)  
**Asset Pipeline Version**: `PIPELINE_VERSION = "6A-5.4"`  
**Rollback State Version**: `MATCH_STATE_VERSION = 12`

---

## 1. Executive Summary & Full Roster Milestone (`64 -> 65 / 65` Playable Fighters)

Phase 6A-5.4 completes the final playable fighter port (**`gaara`** / 我爱罗) along with full deterministic `sandMc` / `flyMode` / attacker `setTouchFloor` mechanics, lifting the native roster to **`65 / 65` (`100%`) original playable fighter entries** (`23 / 23` playable Tier-4 / `25` audited Tier-4 forms including the 2 internal entries, `35 / 35` Tier-3, **`19 / 19` `doWanKai` DAG edges** + **`2 / 2` internal stance swap edges (`21 / 21`)**):

- **Gaara Deterministic Mechanics & Conversion** ([docs/GAARA_NATIVE_PORT.md](file:///home/giabaoqh/Projects/bvn-native/docs/GAARA_NATIVE_PORT.md)):
  - Implemented `AnimationPlayerState::pending_stopped_entry` (`src/animation/mod.rs`) replacing the stale `elapsed_ticks == 0` guard in `src/simulation/mod.rs` so `stopped_entry_frames` (`[56]` for `"落"`) fires cleanly mid-match on `enter_fall` -> `go_frame(..., false, true)`, evaluating `flyMode == 1` (`VarCmp`) and spawning `sandMc#155` deterministically.
  - Implemented `FighterAttackerCtrler::setTouchFloor` on `SkillEntityState` (`is_touch_floor: bool`, `touch_floor_action: Option<String>` in `src/simulation/mod.rs`, hashed in `state_hash()` and accounted in `estimate_snapshot_heap_bytes`) so `gaara`'s `sbs` (`748`) and `sbs2` (`913`) attackers transition from `stop()` at frame `3` into `"floor"` (frame `4+`) on ground contact (`sbs1atm`/`sbs2atm`/`sbsatm`).
  - Lifted the `sandMc_entity` block in `tools/extract_animations.py`, bumped `PIPELINE_VERSION = "6A-5.4"`, converted and promoted **`gaara`** (`10,291,521` B, `16` files, bit-identical SHA-256 across two `--force --workers 1` builds, incremental skip `"built": []`), enabling `gaara` (`RootGrid`) -> `gaara_old` (`LegacyOldVariant`).
  - Kept **`minato`** (`fighter/minato.swf`, `unused_fighter_swfs_count = 1`) and **`sasuke_susanoo::form_susanoo`** (`ExcludedInternal`) strictly outside playable roster & `Random`.
- **Parity Completeness & Honest `Partial` Disclosures**:
  - Generated parity reports & test cases for **`gaara`** (`95` checks, `0` unsupported events) plus the `4` previously ungenerated legacy reports (`ichigo`, `ichigo_bankai`, `ichigo_vizored`, `naruto_oneTail`), bringing missing character parity reports to **`0`**.
  - **Combat API Coverage (`46` Tracked APIs)**: **`45 Supported / 1 Partial (`addAttacker`) / 0 Unsupported`**. Missing hitbox definitions on empty SWF visual/mount/sensor attackers (plus `sbsHandle` / `sandWall::wallHandle` `ENTER_FRAME` helpers) stay disclosed cleanly in [docs/ATTACKER_PARTIAL_CASES_FINAL_AUDIT.md](file:///home/giabaoqh/Projects/bvn-native/docs/ATTACKER_PARTIAL_CASES_FINAL_AUDIT.md).

---

## 2. Full `65 × 65` Matchup Matrix & Release Performance (`MATCH_STATE_VERSION = 12`)

- **Ordered Headless Matchup Matrix** ([examples/roster_matchups.rs](file:///home/giabaoqh/Projects/bvn-native/examples/roster_matchups.rs), [docs/FULL_ROSTER_MATCHUP_MATRIX.md](file:///home/giabaoqh/Projects/bvn-native/docs/FULL_ROSTER_MATCHUP_MATRIX.md)):
  - `300` frames: **`4,225 / 4,225 PASS`**, `0 FAIL`, `0 SKIPPED`, `0 NOT_RUN` (`--jobs 1` & `--jobs 4` bit-identical SHA-256 `02c7e43f4f6e6d9d1b23e7d7d139ae861e54f6ba369147753bdca7c5c9317ea1`).
  - `1,800` frames: **`4,225 / 4,225 PASS`**, `0 FAIL`, `0 SKIPPED`, `0 NOT_RUN`.
  - `3,600` frames: **`4,225 / 4,225 PASS`**, `0 FAIL`, `0 SKIPPED`, `0 NOT_RUN`.
- **Canonical Replay V12 & Historical V3–V11**:
  - Exported and verified [tests/fixtures/bvn_3600f_replay_fixture_v12.json](file:///home/giabaoqh/Projects/bvn-native/tests/fixtures/bvn_3600f_replay_fixture_v12.json): **`final_sim_hash = 0x2071d8acc4e5fbf1`**, **`final_checksum = 0x17f43e2b74a38e1a6e144e7e4e2c935b`** (`12` checkpoints).
  - Kept `v3..v11` untouched and verified version mismatch rejection across snapshots, `MatchConfig`, LAN Handshake, `PeerConnectionDescriptor`, `LanDiscoveryPacket`, `LobbyEnvelope`, and `Noise_XX` prologue.
- **Release `--perf-profile`** (`65` variants, `1,616` audio cues, [docs/FULL_ROSTER_PERFORMANCE_REPORT.md](file:///home/giabaoqh/Projects/bvn-native/docs/FULL_ROSTER_PERFORMANCE_REPORT.md)):
  - `catalog_discovery_ms = 2.34 ms`, `metadata_only_ms = 1.13 ms`, `lazy_closure_2_chars_ms = 9.08 ms`, `eager_load_all_chars_ms = 163.05 ms`, `sim_3600f_ns_avg = 976 ns/tick`, `snap_struct_bytes = 1904 B` / `snap_heap_est_bytes = 153 B` (`364 B` during SyncTest) / `snap_serialized_json_bytes = 4590 B`, `fds = 30 -> 30`, `encrypted_p2p_3match_soak desyncs = 0` (`0x6c260ea80c76fa7a`).

---

## 3. Final Verification Matrix

| Check | Result | Scope / Key Output |
| --- | --- | --- |
| `cargo fmt --check` | **PASS** | Zero diffs |
| `cargo clippy --all-targets -j 1 -- -D warnings` | **PASS** | Zero warnings across all workspace targets |
| `cargo test -j 1` | **PASS (`217 / 217`)** | `66` binaries incl. [tests/phase6a5_4_gaara.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_4_gaara.rs), `19` `doWanKai` + `2` internal stance transitions, `65/65` roster |
| Python non-mutating `unittest` suites (`12` modules) | **PASS (`49 / 49`)** | `test_phase2`, `test_phase4c`, `test_phase4d`, `test_tools`, `test_phase6a1/6a2/6a4_1/6a5_2/6a5_3/6a5_4`, `test_package_linux_bundle`, `test_release_completeness` *(excluding `test_phase4e`'s global rebuild test)* |
| `validate_native_assets.py` | **PASS (`71 / 71`)** | `65` chars + `audio/manifest` + `2` stages + `2` assists + `ui` |
| `validate_native_assets.py --check-completeness` | **65/65 chars, 0 missing reports** | `55/65` clean reports, `10/65` open `attacker_hitbox_integrity` (`PARTIAL`), `2/19` stages, `2/37` assists |
| `audit_character_roster.py --strict` | **PASS** | `65` playable, `11` NPCs, `37` assists, `19` `doWanKai` + `2` swap edges |
| Release `--synctest 2,4,6,8` & `--rollback-test` | **PASS** | `1800f` all distances converged identically (`0x7e39dff817d025c9`) |
| Dual-Process Python Network Matrix (`5` scripts) | **PASS (`34 / 34`)** | `14` UDP LAN + `5` Noise + `5` STUN/ICE + `5` Invite/Reply + `5` Fallback (`0` desyncs) |
| Release Gaara `3600f` UDP LAN / `Noise_XX` Invite / Fallback / Rematch | **PASS (`6 / 6`)** | `gaara vs sasuke_susanoo @ desert` (`0x9999f9fdc06ff948` LAN & Invite), `gaara vs gaara_old @ shuangji` (`0x1da077398b7a77bb` LAN & Invite), Fallback `3600f` (`0x90f4c9969c8474c5`), 3-match Rematch soak (`0x6c260ea80c76fa7a`), `0` desyncs |
| Portable Preview `0.1.0-phase6a5.4` (`792M` / `160M` engine) | **PASS** | Verified `--asset-root` V12 replay, `--synctest 2,4`, `--internet-invite-test`, and 4s Wayland RTX 3050 Vulkan launch (`driver 620.85.02`) |

---

## 4. Phase 6A Closure Status & Handoff to Phase 6B

- **Phase 6A Character Porting Scope (`65 / 65` Playable Variants, `21 / 21` Form Edges)**: **COMPLETE** in deterministic Rust simulation + asset pipeline + headless rollback + localhost networking.
- **Honest External/Remaining Acceptances** (carried explicitly): interactive GUI walkthrough on Wayland/Niri (2 windows), per-move manual/runtime Flash comparison (Flash runtime forbidden per `AGENTS.md`), physical 2-machine LAN, real 2-network Internet P2P ([REAL_INTERNET_ACCEPTANCE.md](file:///home/giabaoqh/Projects/bvn-native/docs/REAL_INTERNET_ACCEPTANCE.md)), and Windows `x86_64` MSVC native verification.
- **Next Milestone**: [docs/PHASE6B_MAPS_AND_ASSISTS_PLAN.md](file:///home/giabaoqh/Projects/bvn-native/docs/PHASE6B_MAPS_AND_ASSISTS_PLAN.md) (`17` remaining stages -> `19` + `Random`, `35` remaining assists -> `37`, and interactive `moreFighter` submenu tray UX).
