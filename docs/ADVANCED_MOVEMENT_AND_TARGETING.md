# BVN Native Online — Advanced Movement, Targeting (`moveTarget`), `SetActionSlot`, & Phase 6A-5.2 Attacker/Target Control

Deterministic simulation specification for movement, targeting, dynamic cancel slot mutation, attacker lifecycle/queries, and target physics (`MATCH_STATE_VERSION = 7 -> 10`).

---

## 1. `FighterMcCtrler.moveTarget` & `MoveTargetParamVO`

Verified directly against `FighterMcCtrler.as:679, 1087` and `MoveTargetParamVO.as:28-64`:
- **Follow Anchor Extraction (`FollowAnchorSample`)**: [tools/extract_animations.py](../tools/extract_animations.py) extracts `clip.follow_anchors` (`BTreeMap<String, Vec<FollowAnchorSample>>`) per source frame from child `DisplayEntry` placements so named anchors (`ogihci` `kj10`, `kenshin` `zh10`, `kenshin_slash` `move_mc`, `sasuke_mantra` `kj10`) mirror accurately on left/right facing (`x_fp + dx_fp * dir`).
- **Continuous Movement & Gravity Suspension**:
  - Activating `TypedAnimationEvent::MoveTarget` zeroes opponent `vx_fp` / `vy_fp`, sets `fighters[target_idx].is_apply_g = false` (`MoveTargetParamVO.setTarget`), and stores deterministic `MoveTargetState` (hashed in `MatchSimState::state_hash()` and cloned inside `RollbackSnapshot`).
  - `render_move_target_for_fighter` executes every 60 Hz tick while active, supporting independent `sx > 0` and `sy > 0` approach speeds (`speed_plus_fp` Q24.8 fixed-point), instant snap when `has_speed == false`, and wall/floor clamping.
  - `ClearMoveTarget` (`moveTarget(null)`), `EndAct`, `enter_idle`, `do_hurt`, and `DoWanKai` clear `move_target` and restore opponent `is_apply_g = true`.

---

## 2. `SetActionSlot` (`getAction().<slot> = <val|null>`)

- Extracted cleanly from AS3 expressions (`parent.$mc_ctrler.getAction().zhao2 = null`, `§§pop().getAction().bishaUP = null`, etc.) without emitting raw `mc_ctrler.getAction()` events.
- Mutates `CancelWindows` fields (`attack`, `skill1`, `skill2`, `zhao1`, `zhao2`, `zhao3`, `bisha`, `bishaUP`, `bishaSUPER`, `attackAIR`, `skillAIR`, `dash`, `jump`, `airMove`) deterministically mid-clip (`sasuke` `砍技1@277`, `招1x@390`, `招23x@1298`, `招21@1320`).

---

## 3. `AttackerSpawnParams` Range, `followTarget`, & `*ckm` Probes

- **`range_x` / `range_y`**: Extracted into `AttackerSpawnParams` ([src/assets.rs](../src/assets.rs)) and clamped relative to caster position in `spawn_attacker_from_event` (`toushirou::超必杀` `[0,400]` / `[-200,200]`, `toushirou_bankai::超必杀` `[0,500]` / `[-250,250]`).
- **`followTarget` & Attacker Timeline**: `SkillEntityState` tracks `follow_target_x/y` and `spawn_offset_x_fp/y_fp`, reacting to `"stopFollowTarget"` and `"moveToTarget"` in `step_projectiles`.
- **`*ckm` Check Rects (`FrameCollision::check_rects`)**: Non-damaging `*ckm` sensor boxes are extracted into `collision.json` (`check_rects`) and queried by `FighterCtrler.setHitTarget` (`check_hit_target_sensor`) without ever triggering damage collision against `hurtboxes`.

---

## 4. Phase 6A-5.2 Extensions (`MATCH_STATE_VERSION = 10`)

- **Attacker Queries & Control**: `ConditionExpr::HasAttacker` (`getAttacker(name)`), `BindAttackerAlias`, and `AttackerControl` (`gotoAndPlay` / `gotoAndStop` / `stop` / `setCrossMap` / `stopFollowTarget` / `removeSelf` / `moveToTarget`) documented in [ATTACKER_QUERY_SYSTEM.md](./ATTACKER_QUERY_SYSTEM.md) and [ATTACKER_LIFECYCLE_AND_OWNERSHIP.md](./ATTACKER_LIFECYCLE_AND_OWNERSHIP.md).
- **Target Physics, `HurtFly` & Special Movement**: `SetTargetVelocity`, `SetTargetDamping`, `HurtFly` (`as3_action_state = 22` + upward `vy_fp < 0` floor detachment), `SetAllAct`, `SpeedUp`, `AddTargetQi` / `TransferTargetQiToSelf`, `DefineHitVo`, `MoveOnceScaledVar` (`yh` / `dist` / `loops` / `Loop_num`), and `TargetIsInAir` documented in [TARGET_VELOCITY_AND_DAMPING_MECHANICS.md](./TARGET_VELOCITY_AND_DAMPING_MECHANICS.md) and [SPECIAL_MOVEMENT_AND_BOUNDARY_SYSTEM.md](./SPECIAL_MOVEMENT_AND_BOUNDARY_SYSTEM.md).
