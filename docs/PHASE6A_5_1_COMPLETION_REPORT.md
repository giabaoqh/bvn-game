# BVN Native Online — Phase 6A-5.1 Completion Report

**Phase**: `Phase 6A-5.1 — Tier 4 Special Combat Mechanics Foundation, Counter, Catch & Resource Systems`  
**Preview Bundle Version**: `0.1.0-phase6a5.1`  
**Asset Pipeline Version**: `PIPELINE_VERSION = "6A-5.1"`  
**Rollback State Version**: `MATCH_STATE_VERSION = 9`

---

## 1. Executive Summary & Tier 4 Reconciliation

Phase 6A-5.1 audited all `25` Tier-4 action forms (`65` original playable entries / `67` audited forms), fixed Phase 6A-4.3 `MoveTarget` `is_apply_g` ownership and snapshot byte accounting issues, built generic deterministic AS3-accurate subsystems for counters, unblockable throws/catches, healing/HP gates, and energy drain, and converted the **first Batch of 7 Tier-4 playable variants (`43 -> 50` native variants)**:
- `aizen` (`RootGrid`)
- `byakuya_bankai` (`DualListed`)
- `ichigo_vizored_half` (`SubmenuOnly`)
- `itachi_old` (`LegacyOldVariant`)
- `kenpachi` (`RootGrid`)
- `lee` (`RootGrid`)
- `orihime` (`RootGrid`)

Combined with `naruto` (already native), **`8 / 25`** Tier-4 forms are now native (`17 / 19` `doWanKai` transformation edges complete; `35 / 35` Tier-3 complete). Non-roster entries (`minato` unlinked SWF, `sasuke_susanoo::form_susanoo` internal stance) remain strictly `ExcludedInternal`.

Tier 4 scheduling was normalized cleanly to **`6A-5.1` – `6A-5.4`** (see [TIER4_DEPENDENCY_ROADMAP.md](./TIER4_DEPENDENCY_ROADMAP.md)), preserving **Phase 6B** exclusively for Full Maps (`20`) & Assists (`37`).

---

## 2. Core Engineering & Simulation Deliverables

1. **Generic Counter Mechanics ([docs/COUNTER_MECHANICS.md](./COUNTER_MECHANICS.md))**:
   - `TypedAnimationEvent::SetHurtAction` (`actionState = 16`), `FighterSimState::hurt_action: Option<String>` mixed into `state_hash()`.
   - Intercepts non-catch hits inside `apply_be_hit` (`0` HP damage while preserving AS3 Qi reaction semantics), clears properly on consumption, `EndAct`, `idle`, or `Hurt`, and respects unblockable catch bypass.
2. **Catch / Grab State Machine ([docs/CATCH_STATE_MACHINE.md](./CATCH_STATE_MACHINE.md))**:
   - `CancelWindows::{catch1, catch2}` + `check_allow_catch()` implementing `FighterMcCtrler.allowCatch` (`hitType == 11`, `isBreakDef == true`) to bypass guard, steel body, and counters deterministically.
   - Added `TypedAnimationEvent::SetTargetApplyG(bool)` and fixed `MoveTarget` `prev_target_apply_g` restoration across `apply_be_hit`, `JustHitToPlay { else_idle: true }`, `EndWanKai`, and `check_ko` (`Dead`) so prior gravity state is never overwritten blindly.
3. **HP / Energy Resource Systems & Transformation Input ([docs/RESOURCE_MECHANICS.md](./RESOURCE_MECHANICS.md), [docs/SPECIAL_COMBAT_EVENT_EXTRACTION.md](./SPECIAL_COMBAT_EVENT_EXTRACTION.md))**:
   - Implemented `TypedAnimationEvent::{AddHpPercent, LoseHp, LoseEnergy}`, `ConditionExpr::FighterHpCmp` (`$fighter_ctrler.hp`), and `"万解W"` / `"万解S"` (`FighterKeyCtrl.as:179-192`), enabling `ichigo -[万解S]-> ichigo_vizored_half` and `lee` `超必杀` (`hp >= 300` gate -> `200` HP cost).
   - **Combat API Coverage (`tools/audit_character_mechanics.py`)**: Improved from `29` Supported / `2` Partial / `15` Unsupported (`46` total) to **`33` Supported / `2` Partial (`addAttacker`, `moveToTarget`) / `11` Unsupported**.
4. **Asset Pipeline & Snapshot Accounting**:
   - Parallelized frame trim/RGBA pass in `tools/build_atlas.py` (`_decode_frames_parallel`), allowing `aizen`'s `1,730`-frame atlas (`82` pages, `457` unique sprites) to build `100%` SHA-256 bit-identically across `--force` runs.
   - Added `estimate_snapshot_heap_bytes(&RollbackSnapshot)` in `src/netcode/session.rs` separating `size_of` (`1,792` B) from dynamic heap (`153–340` B) and JSON serialized footprint (`4,132–4,675` B).

---

## 3. Verification Matrix Summary

| Check | Result | Scope / Key Output |
| --- | --- | --- |
| `cargo fmt --check` | **PASS** | Zero formatting diffs |
| `cargo clippy --all-targets -j 1 -- -D warnings` | **PASS** | Zero warnings |
| `cargo test -j 1` | **PASS (`186 / 186`)** | `0` failed, `0` ignored (includes `phase6a5_1_{counter,catch,resources,character_batch,rollback}.rs`) |
| `cargo build --release --locked -j 1` | **PASS** | `167,002,624` B Release binary |
| `.venv/bin/python -m unittest discover -s tools -v` | **PASS (`34 / 34`)** | Python AST extraction, roster/tier/mechanics audits |
| `.venv/bin/python tools/validate_native_assets.py` | **PASS (`56 / 56`)** | `50` characters + audio + `2` stages + `2` assists + UI |
| `audit_character_roster.py --strict` | **PASS** | `65` playable, `17/19` `doWanKai` native |
| `v9` Replay Fixture & `v3..v8` Integrity | **PASS** | `0xbcba4384925d5a7a` / `0x1d22190d2d1d76284dd3e1eb032da24b`; `v3..v8` untouched & rejected |
| Release Dual-Process 3600f (LAN + `Noise_XX` Invite/Reply) | **PASS (`5 / 5`)** | `0` desyncs across all `7` Batch-1 fighters (`orihime vs aizen` matched `0x81fa4a1180b09bc4` across both) |
| Full Python Dual-Process Matrix (`5` scripts) | **PASS (`34 / 34`)** | `14` LAN + `5` Noise + `5` ICE + `5` Invite/Reply + `5` Fallback, `0` desyncs |
| Portable Linux Bundle `0.1.0-phase6a5.1` (`699M`) | **PASS** | `--verify-replay-fixture`, `--synctest`, `--rollback-test`, `--internet-invite-test`, `--internet-fallback-test`, `--perf-profile`, 4s Wayland RTX 3050 Vulkan boot |

*(Detailed per-character port notes: [TIER4_CHARACTER_BATCH_1.md](./TIER4_CHARACTER_BATCH_1.md). Pending external/hardware/manual acceptances: physical 2-machine LAN, real 2-network Internet P2P, manual 2-window Wayland walkthrough, Windows `x86_64` MSVC native build, and Original Flash Runtime Comparison.)*
