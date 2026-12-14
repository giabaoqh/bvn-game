# Assist Combat and Collision

Evidence: `Assister.getCurrentHits`, `findHitArea`, `McAreaCacher`, `GameMainLogicCtrler.checkHit/getHitObj`, `GameLogic.isInAir`.

## Hit areas
- Hit areas are direct children of `main_mc` whose instance name equals a `defineAction` HitVO id (`atm1`, `atm2`, ...). Bounds are read per frame (McAreaCacher keys by name + x,y,w,h,rotation).
- The converter stores them as `hitboxes_by_frame`. A hitbox with no HitVO is a load error; there is no fallback to the first HitVO (removed in v13).
- No placeholder or image-guessed boxes exist.

## Hit resolution
- First intersecting HitVO wins (`getHitObj`), same ordering as the original loop.
- On hit: target receives HitVO power/hitType/hurtTime/hurtType/isBreakDef through the normal fighter hit path; owner gains `power*0.15` qi.
- `hitx/hity` are the knockback vector, mirrored by assist facing.

## Native deviations (Partial)
- `hit_cooldown = 6` and the `is_attacking` gate throttle re-hits. The original `getCurrentHits` has no `isAttacking` gate and relies on the fighter's own hurt state. Kept to avoid multi-hit on consecutive frames until per-target hit tracking is ported.
- Ground contact uses `playerBottom` only. Original `GameLogic.isInAir` also tests `FloorVO` platforms, so an assist on a stage with platforms can land differently.
