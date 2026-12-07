# BVN Native Online — Phase 6A-4.1 Advanced Combat Mechanics

AS3-verified deterministic implementation of the **4 core Tier-3 combat APIs** plus `HitVoOverride` in [src/simulation/mod.rs](../src/simulation/mod.rs), [src/animation/mod.rs](../src/animation/mod.rs), and [src/assets.rs](../src/assets.rs) (`27` Supported / `3` Partial / `15` Unsupported).

---

## 1. Promoted Combat Mechanics

| AS3 API | Native Representation | Deterministic Semantics |
| --- | --- | --- |
| **`setBishaAIR()`** | `CancelWindows::bisha_air: Option<String>` + `TypedAnimationEvent::SetBishaAir` | Opens aerial Bisha cancel window (default `"空中必杀"`), deducting `100` Qi inside `render_air_action` and resetting damping/velocity on transition. Included cleanly in `state_hash()` & round resets. |
| **`justHit(id, play?, includeDef?)`** | `ConditionExpr::JustHit { hit_id, include_defense }` (`eval_just_hit`) | Matches opponent's `last_hurt_hit_id` (or `last_defense_hit_id` when `include_defense == true`), matching exact `FighterCtrler.justHit` branch semantics without mutating rollback outside deterministic sim state. |
| **`getTargetState()`** | `ConditionExpr::TargetStateCmp { op, value }` (`FighterSimState::as3_action_state()`) | Maps native `CharacterMoveState` cleanly to AS3 `FighterActionState` constants (`FREE=0`, `DEFENCE=20`, `HURT=21`, `HURT_FLYING=22`, `HURT_DOWN=23`, `WAN_KAI=31`, `DEAD=40`, etc.) and evaluates `Eq`/`Ne`/`Gt`/`Ge`/`Lt`/`Le`. |
| **`targetInRange(rx, ry)`** | `ConditionExpr::TargetInRange { x_min_fp, x_max_fp, y_min_fp, y_max_fp }` | Evaluates fixed-point Q24.8 facing-aware `dx_fp = facing * (target.x_fp - self.x_fp)` and vertical `dy_fp = target.y_fp - self.y_fp` strictly without floats (`eval_target_in_range`). |
| **`hitModel.getHitVO(...).hurtType/isBreakDef`** | `HitVoOverride` + `TypedAnimationEvent::SetHitVoField` | Stores deterministic per-clip `hit_id` overrides on `FighterSimState::hit_vo_overrides` (mixed into `state_hash()` and cleared at round reset). |

---

## 2. Snapshot Versioning & Compatibility (`MATCH_STATE_VERSION = 6`)

- Adding `CancelWindows::bisha_air`, `hit_vo_overrides` to `state_hash()`, and typed conditional timeline events across `naruto` (`bs1`, `sbs`), `ichigo_bankai`, and Tier-3 characters legitimately updates simulation tick hashes (`MATCH_STATE_VERSION = 6`).
- Historical `v3` (`tests/fixtures/bvn_3600f_replay_fixture.json`), `v4` (`_v4.json`), and `v5` (`_v5.json`) fixtures remain preserved untouched on disk and are strictly rejected on restore/handshake; `tests/fixtures/bvn_3600f_replay_fixture_v6.json` locks the verified `v6` baseline (`final_sim_hash = 0xf706d3b285be6c58`, `final_checksum = 0xb1fccf908b4218acc838aad5601c05fc`).
