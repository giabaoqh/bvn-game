# Assist `justHit` & Per-Activation Hit Memory

Evidence: [exported/main/scripts/net/play5d/game/bvn/fighter/ctrler/AssisiterCtrler.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/fighter/ctrler/AssisiterCtrler.as#L213-L249), [exported/main/scripts/net/play5d/game/bvn/fighter/ctrler/FighterMcCtrler.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/fighter/ctrler/FighterMcCtrler.as#L1699-L2045).

## Original AS3 Semantics
- `justHit(hit_id, play_action = null, check_def = false)`: checks `isJustHit(hit_id, check_def)`.
  - Reads `_loc4_ = (_assister.getOwner() as FighterMain).getCurrentTarget()`.
  - If `target.hurtHit != null`, returns `target.hurtHit.id == hit_id` (does NOT fall back to `defenseHit`).
  - Else if `check_def` and `target.defenseHit != null`, returns `target.defenseHit.id == hit_id`.
  - When `true` and `play_action != null`, invokes `gotoAndPlay(play_action)`.
- Note: in `FighterMcCtrler.doDefenseHit`, `_fighter.defenseHit = param1` is written before checking guard energy; guard breaks (`doBreakDefense`) leave `defenseHit` set rather than `hurtHit`.

## Native Per-Activation Hit Memory Design
- `AssistEntityState::hit_records: Vec<AssistHitRecord>` stores `(target_fighter_id: u8, hit_vo_id: String, guarded: bool)` per assist activation (`entity_id`), included in `RollbackSnapshot` and mixed into `MatchSimState::state_hash()` plus `estimate_snapshot_heap_bytes`.
- `MatchSimState::resolve_combat_hits` records `record_hit` cleanly per `HitSource::Assist(a_idx)` (`Guarded | GuardBroken` => `guarded = true`, `Hurt | HurtFlying | SteelBodyAbsorbed` => `guarded = false`, `HurtActionTriggered` => ignored). `apply_be_hit` returns distinct `BeHitOutcome::GuardBroken` so guard-break hits match `defenseHit` semantics.
- Evaluating `justHit` requires BOTH per-activation proof (`a.hit_records` matches `(defender.id, hit_id, guarded)`) AND active target hit state (`defender.last_hurt_hit_id` or `check_defense && last_hurt_hit_id.is_none() && last_defense_hit_id`), isolating P1 vs P2 summons and preventing stale hit history from leaking across summons.

## Affected Batch-2a Assists & Remaining Partial Disclosure
- `ikkaku` (f43 `justHit("atm2", "攻击2", false)` -> frame `58` or miss -> f57 `finish()`)
- `minato` (f50 `justHit("atm2", "attack2", false)` -> frame `62` or miss -> f60 `gotoAndPlay("atm")` -> frame `128`)
- Retained `Partial`: `hit_cooldown = 6` re-hit throttle remains on `Assister` alongside `hit_records`.
