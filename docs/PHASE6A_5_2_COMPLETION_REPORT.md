# BVN Native Online — Phase 6A-5.2 Completion Report

**Phase**: `Phase 6A-5.2 — Advanced Attacker System, Target Control & Special Movement Mechanics`  
**Preview Bundle Version**: `0.1.0-phase6a5.2`  
**Asset Pipeline Version**: `PIPELINE_VERSION = "6A-5.2"`  
**Rollback State Version**: `MATCH_STATE_VERSION = 10`

---

## 1. Executive Summary & Roster Milestone (`50 -> 55` Native, `19/19` `doWanKai`)

Phase 6A-5.2 audited Phase 6A-5.1 baseline invariants, built generic deterministic systems for attacker handle lookup/binding/control, target velocity/damping hijack, `HurtFly` floor detachment, `SetAllAct`, `SpeedUp`, Qi steal/drain (`AddTargetQi`/`TransferTargetQiToSelf`/`DefineHitVo`), timeline loop/scale variables, `TargetIsInAir`, and `FighterEnergyCmp`/`AddEnergy`, optimized `aizen`'s tall atlas pages (`82 -> 62`), fixed `naruto::hurtFly` parity, and converted **5 unported Tier-4 Batch-2 playable variants**:
- `kakashi` (`RootGrid`) — completes `kakashi -> kakashi_kamui`
- `kakashi_kamui` (`SubmenuOnly`)
- `karin` (`RootGrid`)
- `uryuu_ginreigojiaku` (`SubmenuOnly`) — completes `uryuu -> uryuu_ginreigojiaku`
- `yoruichi` (`RootGrid`)

Combined with `naruto` and Batch 1 (`7`), **`13 / 25`** Tier-4 forms are now native (`55 / 65` playable roster entries, `35 / 35` Tier-3 complete, and **`19 / 19` (100%) `doWanKai` transformation chains active**). Non-roster entries (`minato` unlinked SWF, `sasuke_susanoo::form_susanoo` internal stance) remain strictly excluded.

---

## 2. Core Engineering & Optimization Deliverables

1. **Generic Attacker Query, Alias Binding & Lifecycle ([docs/ATTACKER_QUERY_SYSTEM.md](./ATTACKER_QUERY_SYSTEM.md), [docs/ATTACKER_LIFECYCLE_AND_OWNERSHIP.md](./ATTACKER_LIFECYCLE_AND_OWNERSHIP.md))**:
   - Implemented team-isolated `ConditionExpr::HasAttacker`, `BindAttackerAlias`, and `AttackerControl` (`gotoAndPlay`/`gotoAndStop`/`stop`/`removeSelf`/`stopFollowTarget`/`setCrossMap`/`moveToTarget`).
   - Extended `SkillEntityState` with `playing`, `allow_cross_x`, `allow_cross_bottom`, and `StopFollowTarget` so attacker scripts accurately control pause/looping, off-stage survival, and target detaching inside GGRS snapshots.
2. **Target Control, `HurtFly` & Special Movement ([docs/TARGET_VELOCITY_AND_DAMPING_MECHANICS.md](./TARGET_VELOCITY_AND_DAMPING_MECHANICS.md), [docs/SPECIAL_MOVEMENT_AND_BOUNDARY_SYSTEM.md](./SPECIAL_MOVEMENT_AND_BOUNDARY_SYSTEM.md))**:
   - Implemented `SetTargetVelocity`, `SetTargetDamping`, `HurtFly` (`as3_action_state = 22` + upward `vy_fp < 0` floor detachment), `SetAllAct`, `SpeedUp` (`60 Hz` timer + `movePercent` inverse scaling + `SpeedBuffActive`), `AddTargetQi`/`TransferTargetQiToSelf`, `DefineHitVo`, `MoveOnceScaledVar` (`yh`/`dist`/`loops`/`Loop_num`), `TargetIsInAir`, and `FighterEnergyCmp`/`AddEnergy`.
   - Fixed split-stack `§§push(parent.$mc_ctrler.getAction()); ... §§pop().<slot> = §§pop();` extraction (`yoruichi` frames `394`, `1145`) and bumped **Combat API Coverage** from `33 -> 41` Supported / `2` Partial (`addAttacker`, `moveToTarget`) / `3` Unsupported (`getEnergy`, `getEnergyOverload`, `main_mc_gotoAndStop`) out of `46` tracked APIs.
3. **Aizen Atlas Optimization & RTX 3050 Vulkan GPU Profiling ([docs/AIZEN_ATLAS_OPTIMIZATION.md](./AIZEN_ATLAS_OPTIMIZATION.md))**:
   - Updated `pack_sprites_shelf` (`tools/build_atlas.py`) to pack narrow tall sprites (`req_w <= 2048 && req_h > 2048`) side-by-side onto shared tall pages, reducing **`aizen` atlas pages `82 -> 62` (`-24.4%`)** with identical `gameplay_fingerprint_sha256` (`3ec0fd50...`).
   - Measured live Wayland + NVIDIA RTX 3050 (`4096 MiB` VRAM, Vulkan `620.73.04`): `kakashi vs karin` peaked at `511 MiB` (`+490 MiB`, `633.5 MiB` RSS), `aizen vs aizen` `1,085 MiB`, and `aizen vs ichigo` `1,341 MiB` (`+1,320 MiB`, `1,452.6 MiB` RSS, `81` FDs).

---

## 3. Verification Matrix Summary

| Check | Result | Scope / Key Output |
| --- | --- | --- |
| `cargo fmt --check` | **PASS** | Zero formatting diffs |
| `cargo clippy --all-targets -j 1 -- -D warnings` | **PASS** | Zero warnings |
| `cargo test -j 1` | **PASS (`200 / 200`)** | `58` suites, `0` failed, `0` ignored (includes `7` new `phase6a5_2_*.rs` suites + `55`-variant smoke + `19/19` `doWanKai`) |
| `cargo build --release --locked -j 1` | **PASS** | `167,063,552` B Release binary |
| `.venv/bin/python -m unittest ...` | **PASS (`36 / 36`)** | `39.244s`; all 9 Python test suites incl. `test_phase6a5_2.py` |
| `.venv/bin/python tools/validate_native_assets.py` | **PASS (`61 / 61`)** | `55` characters + `audio/manifest` + `2` stages + `2` assists + `ui` |
| `audit_character_roster.py --strict` | **PASS** | `65` playable, `19/19` `doWanKai` native |
| `v10` Replay Fixture & `v3..v9` Integrity | **PASS** | `0x2e4c33e3fab5bc70` / `0x307b27174cbc678490e95ef6cc7b0276`; `v3..v9` untouched & rejected |
| Release Dual-Process 3600f (LAN + `Noise_XX` Invite/Reply) | **PASS (`6 / 6`)** | `0` desyncs (`yoruichi vs karin @ shuangji` bit-identical `0xbcbfabc80079233e` across both) |
| Full Python Dual-Process Matrix (`5` scripts) | **PASS (`34 / 34`)** | `14` LAN + `5` Noise + `5` ICE + `5` Invite/Reply + `5` Fallback, `0` desyncs |
| Portable Linux Bundle `0.1.0-phase6a5.2` (`723M`) | **PASS** | `--verify-replay-fixture`, `--synctest`, `--rollback-test`, `--internet-invite-test`, `--internet-fallback-test`, `--perf-profile`, 4s Wayland RTX 3050 Vulkan boot |

*(Detailed per-character port notes: [TIER4_CHARACTER_BATCH_2.md](./TIER4_CHARACTER_BATCH_2.md). Remaining pending acceptances: physical 2-machine LAN, real 2-network Internet P2P, manual 2-window Wayland walkthrough, Windows `x86_64` MSVC native build, and Original Flash Runtime Comparison.)*
