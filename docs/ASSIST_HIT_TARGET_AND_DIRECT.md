# Assist `setHitTarget` & `setDirectToTarget` Mechanics

Evidence: [exported/main/scripts/net/play5d/game/bvn/fighter/ctrler/AssisiterCtrler.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/fighter/ctrler/AssisiterCtrler.as#L173-L181) and [L251-L352](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/fighter/ctrler/AssisiterCtrler.as#L251-L352), [exported/main/scripts/net/play5d/game/bvn/fighter/Assister.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/fighter/Assister.as#L201-L253).

## Original AS3 Semantics
- **`setHitTarget(checker, action)`**: registers `hitTargetChecker = checker`, `hitTargetAction = action`. Every `Assister.render()` (`60 Hz`), `renderCheckTargetHit()` looks up `_assister.getHitCheckRect(hitTargetChecker)` (direct named child of `main_mc` on the current frame, e.g. `"atm0"` — sensor only, never damage) and checks `Rectangle.intersects(target.getBodyArea())`. On match, `gotoAndPlay(hitTargetAction)` jumps to the follow-up label (`"攻击2"`, `"动作2"`, `"hit"`, `"attack2"`).
- **`setDirectToTarget()`**: reads `_loc1_ = getTarget()` and sets `_assister.direct = _assister.x < _loc1_.x ? 1 : -1;`. Does NOT alter `(x, y)` coordinates.

## Native Implementation
- [tools/extract_assists.py](file:///home/giabaoqh/Projects/bvn-native/tools/extract_assists.py): `_hitboxes_and_checks` extracts direct named child sensors (`"atm0"`, etc., excluding `"bdmn"` and HitVOs) into `check_rects_by_frame` (included in `gameplay_fingerprint_sha256` when non-empty) and validates both `checker` and target label/frame.
- [src/assist/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/assist/mod.rs): `AssistDef::check_rects_by_frame` + strict `setHitTarget` load-time validation.
- [src/simulation/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/simulation/mod.rs): `AssistEntityState::{hit_target_checker, hit_target_action}` included in `state_hash()`. `check_assist_hit_target_sensor` runs at `60 Hz` in `step_assists` against alive opponent hurtboxes (`resolve_fighter_hurtboxes`), clears `hit_target_checker` / `hit_target_action` on trigger, and resets `anim_tick = 0` at `target_f`. `"setDirectToTarget"` updates `a.facing_right = a.x_fp < opp_x` only.

## Affected Batch-2a Assists
- `setHitTarget`: `yachiru`, `nemu`, `kimimaro`, `sakura`, `shishio`.
- `setDirectToTarget`: `yachiru`, `nemu`.
