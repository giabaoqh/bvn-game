# Assist `addHp` & `defenseUp` Resource / Buff Mechanics

Evidence: [exported/main/scripts/net/play5d/game/bvn/interfaces/BaseGameSprite.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/interfaces/BaseGameSprite.as#L510-L544), [exported/main/scripts/net/play5d/game/bvn/fighter/ctrler/FighterBuffCtrler.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/fighter/ctrler/FighterBuffCtrler.as#L51-L116), [exported/main/scripts/net/play5d/game/bvn/fighter/vos/FighterBuffVO.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/fighter/vos/FighterBuffVO.as#L1-L45).

## `addHp(amount)`
- **Original Semantics**: `BaseGameSprite.addHp` adds an absolute `Number` amount (`hp += param1`, clamped to `hpMax`) — NOT a percentage (`addHpPercent`). On `tsunate.swf`, instance const `ADD_HP = 7.5` resolves cleanly via AVM2 `Trait_Const` parsing in [tools/assist_abc.py](file:///home/giabaoqh/Projects/bvn-native/tools/assist_abc.py) across `8` heal pulses (`f7, f10, f13, f16, f19, f22, f25, f28`, total `8 × 7.5 = 60` HP out of `DEFAULT_HP_MAX = 1000`).
- **Native Deterministic Implementation**:
  - `FighterSimState::hp_frac_fp: u16` tracks Q24.8 fractional HP remainder (`0..255`), hashed in `state_hash()` and cleared on `round_reset`.
  - `FighterSimState::add_hp_fp(amount_fp)` accumulates `amount_fp + hp_frac_fp`, carries whole HP (`>> 8`), clamps to `hp_max`, clears remainder when full, and refuses dead/KO'd fighters (`hp <= 0 || state == Dead`) or non-`Fighting` match phases.

## `defenseUp(rate, seconds)`
- **Original Semantics**: `FighterBuffCtrler.defenseUp(rate = 0, seconds = 5)` registers `"defenseRate"` on `FighterBuffVO` (`hold = seconds * GameConfig.FPS_GAME`, default `300` ticks). `BaseGameSprite.defenseRate` defaults to `1.0`; `addBuff` sets `defenseRate = resumeValue + rate` (`1.0 + 0.3 = 1.3`) and refreshes duration on repeat without stacking beyond `resumeValue + rate`. `BaseGameSprite.loseHp` multiplies incoming damage by `(2.0 - defenseRate).clamp(0.1, 1.0)`.
- **Native Deterministic Implementation**:
  - `FighterSimState::{buff_defense_bonus_pct, buff_defense_ticks_left}` (Q24.8-free integer `%` + 60 Hz countdown) hashed in `state_hash()`, decremented per tick cleanly (`0` restores base `100%`), cleared in `reset_sim_for_next_round`, and applied in `apply_be_hit` (`def_mult_pct = (100 - bonus_pct).clamp(10, 100)`).
  - Triggered cleanly by `tsuchikage` f33 (`defenseUp(0.3, 5)` -> `30%`, `300` ticks) and `yachiru` f60 miss path (`defenseUp(0.3, 4)` -> `30%`, `240` ticks).
