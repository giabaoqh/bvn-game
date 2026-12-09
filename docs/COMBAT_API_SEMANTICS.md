# BVN Native Online — Verified AS3 Combat API Semantics (Phase 6A-2)

ActionScript 3 reverse-engineering reference from `exported/main/scripts/net/play5d/game/bvn/` implemented deterministically in [src/animation/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/animation/mod.rs), [src/assets.rs](file:///home/giabaoqh/Projects/bvn-native/src/assets.rs), and [src/simulation/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/simulation/mod.rs).

---

## 1. Verified AS3 -> Rust Mappings

| AS3 API / Field | Original AS3 Source | Exact Native Semantics (`MATCH_STATE_VERSION = 4`) |
| --- | --- | --- |
| `setSkill1(param1="砍技1")` | `FighterMcCtrler.as:348-355`, `FighterKeyCtrl.as:104-112` | Opens ground cancel slot `CancelWindows.skill1` triggered by `Down + Attack` (`S+J`); zero Qi cost; defaults to `"砍技1"`. |
| `setSkill2(param1="砍技2")` | `FighterMcCtrler.as:357-364`, `FighterKeyCtrl.as:104-112` | Opens ground cancel slot `CancelWindows.skill2` triggered by `Up + Attack` (`W+J`); zero Qi cost; defaults to `"砍技2"`. |
| `slowDown` (`HitVO` & `EffectCtrl`) | `HitVO`, `FighterEffectCtrl.as:189`, `EffectCtrl.as:411-414, 949-966`, `GameCtrl.as:636-650`, `BaseGameSprite.as:274-278` | Parses `SkillDef::slow_down_ms` (`u32` ms) and `TypedAnimationEvent::SlowDown { duration_ms }`. Guard blocks trigger `SkillDef::slow_down_ms` only on unguarded hits (`Hurt`/`HurtFlying`, **not** `Guarded`). Sets `slow_down_rate_fp = 384` (`1.5x` in Q24.8), `slow_down_ticks = (duration_ms * 60) / 1000`, ignoring weaker active `slowDown` (`EffectCtrl.as:951`). While active: `SPEED_PLUS` scales from `128` (`0.5`) to `85` (`~0.332`) and animation cadence switches from `2` ticks/frame (`30 FPS`) to `3` ticks/frame (`20 FPS`). |
| `endAct()` | `FighterMcCtrler.as:542-548` | Clears `cancel_windows`, resets `is_steel_body = false` and `is_super_steel_body = false`, clears `hit_target_*` and `touch_floor_*` pending actions, and disables pending attack flags (`State::Freeze` / post-active recovery until `idle`). |
| `justHitToPlay(id, clip, elseIdle, checkDef)` | `FighterMcCtrler.as:657-667`, `FighterCtrler.as:260-282` | Checks opponent's `last_hurt_hit_id == id` (or if `None` and `check_def`, `last_defense_hit_id == id`). Jumps immediately to `clip` on match, or transitions to `idle` when `else_idle == true`. Both `last_hurt_hit_id` and `last_defense_hit_id` are cleared in `FighterMcCtrler.idle()` (`FighterMcCtrler.as:190-191`) -> `enter_idle()`. |
| `moveOnce(dx, dy)` | `FighterCtrler.as:522-526` | Instantly adds facing-aware integer Q24.8 offsets `x_fp += dx * facing_sign * 256`, `y_fp += dy * 256`, clamped horizontally inside stage walls (`wall_left_fp .. wall_right_fp`). |

---

## 2. Phase 6A-4.1 Extensions (`MATCH_STATE_VERSION = 6`)

| AS3 API / Field | Original AS3 Source | Exact Native Semantics (`MATCH_STATE_VERSION = 6`) |
| --- | --- | --- |
| `setBishaAIR()` | `FighterMcCtrler.as` | Opens `CancelWindows::bisha_air` (`"空中必杀"` default), deducting `100` Qi inside `render_air_action`. |
| `justHit(id, includeDefense)` | `FighterCtrler.as` | `ConditionExpr::JustHit` (`eval_just_hit`): matches opponent's `last_hurt_hit_id` (and `last_defense_hit_id` when `include_defense == true`). |
| `getTargetState()` | `FighterCtrler.as`, `FighterActionState.as` | `ConditionExpr::TargetStateCmp` comparing `FighterSimState::as3_action_state()` (`0` Free, `20` Defence, `21` Hurt, `22` HurtFlying, `23` HurtDown, `31` WanKai, `40` Dead). |
| `targetInRange(rx, ry)` | `FighterCtrler.as` | `ConditionExpr::TargetInRange` evaluating Q24.8 facing-aware horizontal `dx_fp` and vertical `dy_fp` bounds cleanly without floats. |
| `hitModel.getHitVO(id).hurtType / isBreakDef` | `FighterHitModel.as`, `HitVO.as` | `TypedAnimationEvent::SetHitVoField` updates deterministic `HitVoOverride` entries on `FighterSimState` (mixed into `state_hash()`). |

## 3. Phase 6A-4.2 Extensions (`MATCH_STATE_VERSION = 7`)

| AS3 API / Field | Original AS3 Source | Exact Native Semantics (`MATCH_STATE_VERSION = 7`) |
| --- | --- | --- |
| `moveTarget(obj \| null)` | `FighterMcCtrler.as:679, 1087`, `MoveTargetParamVO.as:28-64` | Moves opponent (`target_idx = 1 - fighter_idx`) toward `follow_anchors[followmc]` (`caster.x + dx * dir`, `caster.y + dy`) or `(x, y)` each 60 Hz tick, suspends opponent `is_apply_g = false`, clears on `moveTarget(null)`, `endAct()`, `enter_idle()`, `do_hurt()`, or `doWanKai`. |
| `getAction().<slot> = ...` | Fighter timeline `.as` (`sasuke`, `naruto`) | Extracted as `TypedAnimationEvent::SetActionSlot` (without emitting raw `mc_ctrler.getAction()`); updates `CancelWindows` mid-clip deterministically. |
| `setBishaAIR(target, qi)` | `FighterMcCtrler.as`, `kenshin_slash::kzbs3` | Zero-cost air Bisha (`qi = 0`) cancels mid-air without consuming Qi while preserving standard 100 Qi gating when omitted. |
| `addAttacker` `range` & `followTarget` | `FighterAttacker.as`, `toushirou` | Clamps spawn offset to `[range_min, range_max]` relative to caster and updates `follow_target_x/y` / `stopFollowTarget` / `moveToTarget` in `step_projectiles`. |
| `*ckm` Check Rects | `FighterMC.as:322`, `obito.swf` | Extracted into `FrameCollision::check_rects` and queried by `check_hit_target_sensor` (never treated as hurtboxes/hitboxes). |

---

## 5. Phase 6A-5.3 Extensions (`MATCH_STATE_VERSION = 11`)

| AS3 API / Field | Original AS3 Source | Exact Native Semantics (`MATCH_STATE_VERSION = 11`) |
| --- | --- | --- |
| `getEnergy()` / `getEnergyOverload()` | `FighterCtrler.as`, `FighterMain.as` | `ConditionExpr::{FighterEnergyCmp, FighterEnergyOverload}`; `energy_overload` clears strictly when regenerated `energy_fp > 30 * FP_SCALE`. |
| `main_mc.gotoAndStop(k)` | `sasuke_susanoo.swf` frames `598`/`634`/`681`/`1038` | `TypedAnimationEvent::SwitchInternalStance { target_root_frame }` switches `active_stance_frame` in-place via `InternalStanceDef` (`internal_stances.json`) while keeping world position, HP, Qi, energy, and entity ID intact. |
| `setBeHit(flag)` | `FighterMcCtrler.as` | `TypedAnimationEvent::SetBeHitFlag(bool)` updates `FighterSimState::stance_be_hit` (`ConditionExpr::FighterBeHit`). |
| `setDefense()` / `setMove()` | `FighterMcCtrler.as:282-301` | `TypedAnimationEvent::{SetDefense, SetMove}` re-arm `CancelWindows::{defense, move_cancel}` mid-skill recovery (`sasuke_susanoo`, `itachi::招2`). |

## 4. Phase 6A-4.3 Extensions (`MATCH_STATE_VERSION = 8`) & Scope Boundaries

| AS3 API / Field | Original AS3 Source | Exact Native Semantics (`MATCH_STATE_VERSION = 8`) |
| --- | --- | --- |
| Fighter `setHitTarget` + `*ckm` | `FighterMcCtrler.as`, `FighterAction.as` | Broadened to `!is_hurting() && != Dead`; prioritizes `FrameCollision::check_rects` (`*ckm` probe rectangles) before regular hurtboxes (`obito::sbs0ckm`, `obito_trueColors::bs0ckm`) without inflicting false hitstun; cleans hit-target state across `doAction` / `start_attack_clip`. |
| Attacker `setHitTarget` + `check_rects_by_frame` | `FighterAttackerCtrler.as`, `pain.swf` | `SkillEntityState::hit_target_checker` / `hit_target_action` hashed deterministically; `check_attacker_hit_target_sensor` switches attacker clip without turning `*atm` probes into damaging projectiles (`pain::zh2` `zh20atm->hit`, `pain::zh3` `zh30atm->hit`). |
| `moveTarget(null)` cleanup | `FighterMcCtrler.as:1087`, `obito.swf` | `clear_move_target_for_fighter` always restores target `is_apply_g = true` (`EndAct` & `ClearMoveTarget`) even if `move_target` was cleared earlier. |
| `getTargetSP().actionState <op> n` | `FighterCtrler.as`, `byakuya.swf` | Extracted into `ConditionExpr::TargetStateCmp` (`21 = Hurt`) cleanly alongside `getTargetState()`. |

- **`41` Supported / `2` Partial (`addAttacker`, `moveToTarget`) / `3` Unsupported = `46` Audited APIs** ([tools/audit_character_mechanics.py](../tools/audit_character_mechanics.py)).
- **`Phase 6A-5.1` Extensions (`MATCH_STATE_VERSION = 9`)** — see [TIER4_SPECIAL_COMBAT_FOUNDATION.md](./TIER4_SPECIAL_COMBAT_FOUNDATION.md), [COUNTER_MECHANICS.md](./COUNTER_MECHANICS.md), [CATCH_STATE_MACHINE.md](./CATCH_STATE_MACHINE.md), and [RESOURCE_MECHANICS.md](./RESOURCE_MECHANICS.md):
  - `setHurtAction`, `setCatch1`/`setCatch2` + `allowCatch`, `addHpPercent`, `loseHp`, `ConditionExpr::FighterHpCmp`, `loseEnergy`, `SetTargetApplyG`, `MoveTarget` `is_apply_g` ownership restoration, and `"万解W"`/`"万解S"`.
- **`Phase 6A-5.2` Extensions (`MATCH_STATE_VERSION = 10`)** — see [ATTACKER_QUERY_SYSTEM.md](./ATTACKER_QUERY_SYSTEM.md), [ATTACKER_LIFECYCLE_AND_OWNERSHIP.md](./ATTACKER_LIFECYCLE_AND_OWNERSHIP.md), [TARGET_VELOCITY_AND_DAMPING_MECHANICS.md](./TARGET_VELOCITY_AND_DAMPING_MECHANICS.md), and [SPECIAL_MOVEMENT_AND_BOUNDARY_SYSTEM.md](./SPECIAL_MOVEMENT_AND_BOUNDARY_SYSTEM.md):
  - `getAttacker` (`HasAttacker`, `BindAttackerAlias`, `AttackerControl`), team-isolated insertion-order attacker lookup (`BaseFighterEventCtrl.as:68-78`).
  - `SkillEntityState::{playing, allow_cross_x, allow_cross_bottom}`, `gotoAndPlay`/`gotoAndStop`/`stop`/`setCrossMap`/`stopFollowTarget`.
  - `SetTargetVelocity` (world-space, damping reset), `SetTargetDamping`, `HurtFly` (`as3_action_state = 22`), `AddTargetQi`/`TransferTargetQiToSelf`, `DefineHitVo`.
  - `SetAllAct`, `SpeedUp` (`60 Hz` timer + `effective_speed_fp`), timeline vars (`yh`/`dist`/`loops`/`Loop_num`) + `MoveOnceScaledVar`, `TargetIsInAir`, `FighterEnergyCmp`/`AddEnergy`.
- Remaining **`3` Unsupported** APIs (`getEnergy`, `getEnergyOverload`, `main_mc_gotoAndStop`) stay cleanly flagged as `EventCategory::Unsupported` without silent stubs.
