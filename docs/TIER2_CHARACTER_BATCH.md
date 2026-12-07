# BVN Native Online — Phase 6A-3 Tier 2 Character Batch Conversion Summary

Consolidated overview of the five Tier-2 playable character variants converted and verified in Phase 6A-3, expanding the native roster from 6 to **11 variants** across **8** `select.xml` root/dual-listed characters, **2** submenu transformation variants, and **1** legacy `_old` variant.

---

## 1. Converted Batch Roster & Bundle Metrics

| Variant ID | Comic | `select.xml` Role | SWF / Sprite | Clips / Skills | Projectiles / Attackers | Bundle Files / Bytes | Parity Doc |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `naruto_fourTail` | Naruto | `SubmenuOnly` (`naruto`, `naruto_oneTail`) | `naruto.swf` / `1877` | `38` / `23` | `zh1atm`, `bsatm`, `bs1atm` / `shou`, `zhua` | `15` / `5,118,259` B | [NARUTO_FOURTAIL_NATIVE_PORT.md](./NARUTO_FOURTAIL_NATIVE_PORT.md) |
| `chad` | Bleach | `RootGrid` | `chad.swf` / `111` | `42` / `23` | `bsatm` / `—` | `14` / `4,137,156` B | [CHAD_NATIVE_PORT.md](./CHAD_NATIVE_PORT.md) |
| `deidara_old` | Naruto | `LegacyOldVariant` (`deidara`) | `deidara_old.swf` / `14` | `37` / `23` | `tzatm`, `zh1atm`, `zh3atm` / `—` | `17` / `9,300,277` B | [DEIDARA_OLD_NATIVE_PORT.md](./DEIDARA_OLD_NATIVE_PORT.md) |
| `killerbee` | Naruto | `RootGrid` | `killerbee.swf` / `543` | `41` / `25` | `zh3atm` / `—` | `21` / `13,945,756` B | [KILLERBEE_NATIVE_PORT.md](./KILLERBEE_NATIVE_PORT.md) |
| `orochimaru` | Naruto | `RootGrid` | `orochimaru.swf` / `463` | `43` / `26` | `zh1atm` / `zzz1`, `snake` | `15` / `4,852,691` B | [OROCHIMARU_NATIVE_PORT.md](./OROCHIMARU_NATIVE_PORT.md) |

All 5 bundles produced **bit-identical** SHA-256 checksums across two independent `--force` rebuilds and pass `tools/validate_native_assets.py` cleanly (`17/17 OK` total across `11` variants, `2` stages, `2` assists, `audio`, and `ui`).

---

## 2. Engine Fixes Landed Alongside Tier 2 Conversion

1. **AS3 `extract_animations.py` Obfuscation & `Bullet.as` Bounds**:
   - Fixed `_resolve_obfuscated_raw_args()` for `var _temp_N:* = §§pop()` (`chad` frame 441 `damping(1, 1)`), trailing literals before `§§pop().method(...)` (`orochimaru` frame 390 `addQi(10)`), and `fire(§§pop(), null)` preceded by stacked key/value `§§push` pairs (`orochimaru` `zh1atm`, `naruto_fourTail` `zh1atm`).
   - Added `has_offset_x`, `has_offset_y`, `follow_target_x`, and `follow_target_y` to `AttackerSpawnParams` so explicit `offset: 0` cleanly overrides `default_spawn_offset` (`FighterAttacker.as:90-100`).
   - Implemented AS3 `Bullet.as:246-256` fallback (`frame_visual_bounds["1"]`) when a projectile lacks a named `"main"` child (`orochimaru` `zh1atm`: `{x:0, y:0, w:57, h:8}`).
2. **Simulation Accuracy & Load-Order Invariance (`MATCH_STATE_VERSION = 5`)**:
   - Fixed `FighterMcCtrler::renderCheckTargetHit()` -> `doAction()` semantics (`vx_fp = 0, vy_fp = 0, damping = 0, cancel_windows.clear()`) enabling `chad` `cbs0atm -> 超必杀1` and `orochimaru` `bs0atm -> 必杀1` follow-ups.
   - Fixed `AnimationPlayerState::pending_enter_frame0` so timeline events on a clip's `start_frame` (`cursor == 0`) dispatch cleanly (`ichigo_vizored` `招12` `slowDown(0.5)`, `orochimaru` `必杀1`, etc.).
   - Fixed `MoveToTarget` wall-flip (`dx > 0`) + `fix_side` facing and extended `slowDown` (`speed_plus_fp` / cadence) to `step_projectiles` & `step_assists`.
   - Replaced ephemeral `variant_index` in `MatchSimState::state_hash()` with deterministic `variant_id_hash: u64`, eliminating cross-roster hash drift when adding characters like `chad` or `deidara_old` alphabetically before `ichigo` / `naruto`.
3. **Roster Selection Architecture (`select.xml`)**:
   - Decoupled menu visibility and `Random` picking from the `doWanKai` transformation graph via [ROSTER_SELECTION_ARCHITECTURE.md](./ROSTER_SELECTION_ARCHITECTURE.md).
