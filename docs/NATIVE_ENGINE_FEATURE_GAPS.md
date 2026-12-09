# BVN Native Online — Native Engine Feature Gaps & Scalability Audit

Architectural gap analysis between BVN 3.5 original AS3 (`exported/main/scripts/`) and the native Rust/Bevy engine (`src/`), plus UI/memory/rollback impacts for scaling from `5` to `65+` character variants.

---

## 1. Combat Simulation Feature Gaps (`src/animation/mod.rs` & `src/simulation/mod.rs`)

| AS3 Feature / API | Variants Affected | Current Native State | Required Native Architecture Change |
| --- | ---: | --- | --- |
| `setSkill1` / `setSkill2` | **55 / 61** | **Implemented (Phase 6A-2)** | `CancelWindows::skill1` (`S+J`) & `skill2` (`W+J`) wired across ground startup & cancel windows (`src/simulation/mod.rs`). |
| `slowDown` (`GameCtrl.slow`) | **45** | **Implemented (Phase 6A-2)** | Deterministic `slow_down_ticks` & `slow_down_rate_fp` (`384` Q24.8, scaling `SPEED_PLUS` to `85` & animation to `3` ticks/frame) on unguarded `SkillDef::slow_down_ms` hits and `$effect_ctrler.slowDown`. |
| `justHit` / `justHitToPlay` | **24 / 24** | **Implemented (Phase 6A-2 / 6A-4.1)** | `justHitToPlay` (6A-2) + `ConditionExpr::JustHit` (`eval_just_hit`, 6A-4.1) check opponent `last_hurt_hit_id`/`last_defense_hit_id` cleanly. |
| `getTargetState` / `targetInRange` | **11 / 9** | **Implemented (Phase 6A-4.1)** | `FighterSimState::as3_action_state()` + `eval_target_in_range` + structured AS3 AST `ConditionExpr` (`MAX_CONDITION_EVAL_DEPTH = 16`). |
| `setBishaAIR` (`空中必杀` / `跳必杀`) | **31** | **Implemented (Phase 6A-4.1)** | `CancelWindows::bisha_air`, `TypedAnimationEvent::SetBishaAir`, and `render_air_action` trigger (`100` Qi). |
| `addAttacker` / `getAttacker` | **40 / 12** | **`getAttacker` Implemented (Phase 6A-5.2)**; `addAttacker` stays honest `Partial` for missing SWF `*atm` shapes | Team-isolated `HasAttacker`, `BindAttackerAlias`, and `AttackerControl` across `FighterSimState::attacker_aliases` & `SkillEntityState`. |
| `setHitTarget` (`*ckm` probes) | **40** (3 with `*ckm`) | **Implemented (Phase 6A-4.3)** | Extracts `*ckm` `FrameCollision::check_rects` and attacker `AttackerDef::check_rects_by_frame` into `collision.json` and evaluates non-damaging sensor probes deterministically. |
| `moveOnce` | **13** | **Implemented (Phase 6A-2 & 6A-5.2)** | `TypedAnimationEvent::MoveOnce` + `MoveOnceScaledVar` (`dist * num / den` integer arithmetic) apply facing-aware Q24.8 instant offsets clamped to stage walls. |
| `setHurtAction` (Counters) | **8** | **Implemented (Phase 6A-5.1)** | Counter-stance state (`FighterActionState = 16`, `hurt_action_clip`) checked before normal hurt when hit is not an unblockable catch. |
| `HitType` & `doCatch` nuances | Global | **Implemented (Phase 6A-5.1)** | `setCatch1`/`setCatch2` + `allowCatch` (`hitType == 11 && isBreakDef`) guard/counter bypass & grab follow-up state machine implemented. |
| `EndAct` state reset | Global | **Implemented (Phase 6A-2 / 6A-5.1)** | Clears `cancel_windows`, `is_steel_body`, `is_super_steel_body`, `hurt_action_clip`, pending `hit_target_*` / `touch_floor_*`, and restores `MoveTarget` `is_apply_g`. |
| `addHpPercent` / `loseHp` | **2 / 1** | **Implemented (Phase 6A-5.1)** | Deterministic integer percent HP heal (`orihime`), self-HP drain (`lee`), and `ConditionExpr::FighterHpCmp` (`$fighter_ctrler.hp`). |
| `loseEnergy` / `main_mc_gotoAndStop` | **1 / 2** | **Implemented (`6A-5.1`–`6A-5.3`)** | `AddEnergy`/`LoseEnergy`/`FighterEnergyCmp`/`FighterEnergyOverload` + `SwitchInternalStance` (`InternalStanceDef` & `internal_stances.json`) switching `sasuke_susanoo` (`2 <-> 3`) while preserving HP/Qi/position/entity ID. |
| `setDefense` / `setMove` / `setBeHit` | **Global / 1–2** | **Implemented (Phase 6A-5.3)** | `CancelWindows::{defense, move_cancel}` (`SetDefense`, `SetMove` for `itachi::招2`) + `FighterSimState::stance_be_hit` (`SetBeHitFlag`). |
| `setTargetVelocity` / `setTargetDamping` | **2** | **Implemented (Phase 6A-5.2)** | Non-facing world-space velocity & damping overrides on victim (`BaseGameSprite.setVelocity`/`setDamping`). |
| `setCrossMap`, `stopFollowTarget`, `speedUp`, `setAllAct`, `hurtFly` | **1–3 each** | **Implemented (Phase 6A-5.2)** | Attacker cross-map flags & follow-detach, 60Hz `speedUp`, bulk cancel `setAllAct`, and forced `HurtFly` launch (`naruto` parity fix included). |

---

## 2. Architecture, Rollback, UI & Memory Scaling Gaps (`5 -> 64` Native Fighters)

1. **Rollback & `MATCH_STATE_VERSION` Stability (`src/simulation/mod.rs`)**:
   - Currently at **`MATCH_STATE_VERSION = 11`** (Phase 6A-5.3 adds `active_stance_frame`, `stance_be_hit`, `CancelWindows::{defense, move_cancel}`, `SkillEntityState::owner_stance_frame`, and `CharacterData::internal_stances` fingerprint closure; [tests/fixtures/bvn_3600f_replay_fixture_v11.json](../tests/fixtures/bvn_3600f_replay_fixture_v11.json), keeping historical `v3..v10` untouched).
2. **Character Select UI (`select.xml`) & Missing `moreFighter` Tray (`src/app_state.rs`, `src/config/mod.rs`, `src/ui/menus.rs`)**:
   - Classifies all **`64`** converted playable variants authentically via `select.xml` (`RosterSelectRole` inside `CharSelectScrollContainer`); **`19/19` `doWanKai`** + **`2/2` internal stance** chains active; interactive `moreFighter` sub-tray modal stays queued for Phase 6B.
3. **Asset Loading & VRAM Budget (`src/character/mod.rs`, `src/app_state.rs`)**:
   - `CharacterRegistry::discover_metadata_only` (`3.22 ms` / `1.69 ms` metadata) + `ensure_loaded_closure` lazy loading (`9.75 ms` for `sasuke_susanoo` + `starrk` closure); worst-case RTX 3050 Vulkan match (`sasuke_susanoo` + stance `3` + `aizen`) peaks at `1,432 MiB` VRAM (`34.9%` / `4096 MiB`).
4. **Hardcoded Asset Pipeline (`tools/extract_animations.py`, `tools/build_atlas.py`, `tools/build_pipeline.py`)**:
   - Catalog-driven pipeline updated to **`PIPELINE_VERSION = "6A-5.3"`** (`45` Supported / `1` Partial / `0` Unsupported = `46` APIs).
