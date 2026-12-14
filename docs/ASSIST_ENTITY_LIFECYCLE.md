# Assist Entity Lifecycle and Ownership

Evidence: `Assister.as`, `AssisiterCtrler.as`, `FighterEventCtrl.addAssister`, `GameMainLogicCtrler`.

1. **Spawn**: `x = owner.x - 30*direct`, `y = owner.y`, facing = owner. `goFight()` = `gotoAndPlay(2)`, so the first simulated frame is 2. Entity id comes from the deterministic `next_entity_id` counter in `MatchState`.
2. **Animate**: every 30 FPS animate tick, `nextFrame()`, then run the frame script events of the new frame (gameplay arms in `tick_assists`).
3. **Implicit end**: after advancing, if `currentFrame == totalFrames - 1` → `finish(true)`. Native: `anim_frame + 1 >= total_frames` → `remove_requested`. Explicit `finish`/`removeSelf` events end earlier when they occur first.
4. **Remove**: entity is dropped from `MatchState.assists` at the end of the tick. No orphan state stays (no child attackers in batch 1).
5. **Ownership**: `owner_fighter_id` decides team for hits (`Assister.hit` → owner qi `power*0.15`), the target for `moveToTarget`, and the owner for `attackUp`.
6. **Freeze**: `bisha` starts a global freeze that the assist itself ignores (as the original `isBisha` owner); `endBisha` ends it.
7. **Rollback**: the whole `AssistEntityState` is serde + `Clone`; snapshot/restore mid-activation is tested (JSON and clone) in `tests/phase6b2_1_assists.rs`.

## Not in batch 1
Child attackers (`addAttacker`), `gotoAndPlay` jumps, hit reactions (`justHit`, `checkHitOwner`) and runtime conditionals are blocked and listed in `PHASE6B_2_2_PLAN.md`.
