# BVN Native Online — Character Mechanics Matrix (`67` Forms)

Complete mechanics frequency breakdown and per-character Porting Tier assignment generated deterministically by [tools/audit_character_mechanics.py](file:///home/giabaoqh/Projects/bvn-native/tools/audit_character_mechanics.py) into `generated/catalog/mechanics_matrix.json`.

> [!NOTE]
> Evidence comes from per-sprite-class AVM2 bytecode decoding (`tools/swf_abc.py`) plus decompiled `.as` source verification where exported scripts exist (`exported/`). Forms whose ABC contained dead-code obfuscation blocks are marked `review_required = true` in `mechanics_matrix.json` and require script export confirmation during batch conversion.

---

## 1. Engine Coverage Summary Across All `46` Tracked Combat Mechanics

- **Audited forms**: **67** (`65` playable `fighter.xml` entries + `minato` unlinked SWF + `sasuke_susanoo::form_susanoo` internal stance).
- **Supported**: **`45`** | **Partial**: **`1`** | **Unsupported**: **`0`** *(updated in Phase 6A-5.3: promoted **`moveToTarget`**, **`getEnergy`**, **`getEnergyOverload`**, and **`main_mc_gotoAndStop`** to `Supported`, plus implemented **`SetMove`**, **`SetDefense`**, **`SetBeHitFlag`**, **`FighterIsInAir`**, **`FighterSpeedCmp`**, **`OwnerActionStateCmp`**, and obfuscated **`addAttacker`** nested literals)*:

| Mechanic / API | Variants Using | Native Status | Native Mapping / Blocker |
| --- | ---: | --- | --- |
| `setAttack`, `setBisha`, `setBishaUP`, `setBishaSUPER` | **67 / 67** | Supported | `CancelWindows` (`simulation/mod.rs`) |
| `setSkillAIR`, `setZhao3` | **63 / 67** | Supported | `CancelWindows::skill_air`, `zhao3` |
| `setSkill2` | **61 / 67** | Supported | `CancelWindows::skill2` (`W+J`, Phase 6A-2) |
| `setZhao1` / `setDash` | **59 / 58** | Supported | `CancelWindows::zhao1`, `dash` |
| `setSkill1` | **55 / 67** | Supported | `CancelWindows::skill1` (`S+J`, Phase 6A-2) |
| `moveToTarget` | **50 / 67** | **Supported** | Fighter/attacker `moveToTarget`, facing mirror, `fix_side`, wall-flip, gravity ownership & conditional bounds (Phase 6A-5.3) |
| `setTouchFloor` | **47 / 67** | Supported | `FighterSimState::touch_floor_action` |
| `slowDown` | **45 / 67** | Supported | `MatchSimState::trigger_slow_down` (`GameCtrl.slow`, extended to projectiles/assists in Phase 6A-3) |
| `setSteelBody` | **43 / 67** | Supported | `is_steel_body` / `is_super_steel_body` |
| `setZhao2` | **42 / 67** | Supported | `CancelWindows::zhao2` |
| `addAttacker` | **40 / 67** | Partial | Spawn offsets/range/follow + alias/lifecycle + nested literal extraction complete; SWF missing shapes (`orochimaru`, `deidara`, `konan`, `pain`, `kakashi_kamui::wei/xg1`, `uryuu_ginreigojiaku::sumc/wimc2`, `starrk::wj/wi`, `itachi::fenshen0`, `sasuke_susanoo::susanoo1/xiaoshi/susanoo`) remain honest Partial |
| `setHitTarget` | **40 / 67** | Supported | Fighter `!is_hurting() && != Dead` + `*ckm` `check_rects` + attacker-level `SkillEntityState::hit_target_checker` / `check_rects_by_frame` |
| `fire` / `setAirMove` / `setJump` | **39 / 39 / 38** | Supported | `SkillEntityKind::Projectile`, `CancelWindows` |
| `setBishaAIR` | **31 / 67** | Supported | `CancelWindows::bisha_air` + `render_air_action` (Phase 6A-4.1) |
| `justHit` | **24 / 67** | Supported | `ConditionExpr::JustHit` (`eval_just_hit`) + AST parser (Phase 6A-4.1) |
| `justHitToPlay` | **24 / 67** | Supported | `TypedAnimationEvent::JustHitToPlay` (Phase 6A-2) |
| `setCross` / `setDirectToTarget` / `doWanKai` | **24 / 19 / 18** | Supported | `is_cross`, `facing_right`, `DoWanKai` (`19/19` active edges) |
| `moveOnce` | **13 / 67** | Supported | `TypedAnimationEvent::MoveOnce` + `MoveOnceScaledVar` (Phase 6A-2 / 6A-5.2) |
| `getAttacker` | **12 / 67** | **Supported** | `ConditionExpr::HasAttacker` + `BindAttackerAlias` + `AttackerControl` (Phase 6A-5.2) |
| `getTargetState` | **11 / 67** | Supported | `ConditionExpr::TargetStateCmp` (`as3_action_state()`, Phase 6A-4.1) |
| `setAttackAIR` | **10 / 67** | Supported | `CancelWindows::attack_air` |
| `targetInRange` | **9 / 67** | Supported | `ConditionExpr::TargetInRange` (Q24.8 facing-aware, Phase 6A-4.1) |
| `setHurtAction` | **8 / 67** | Supported | Counter / hurtAction intercept (`FighterActionState = 16`, Phase 6A-5.1) |
| `setCrossMap` | **3 / 67** | **Supported** | `SkillEntityState::{allow_cross_x, allow_cross_bottom}` stage-wall/floor despawn bypass (Phase 6A-5.2) |
| `addHpPercent` | **2 / 67** | Supported | Fractional HP healing (`TypedAnimationEvent::AddHpPercent`, Phase 6A-5.1) |
| `setTargetVelocity` / `setTargetDamping` | **2 / 67** each | **Supported** | `TypedAnimationEvent::{SetTargetVelocity, SetTargetDamping}` (`vx_fp, vy_fp`, Phase 6A-5.2) |
| `stopFollowTarget` | **2 / 67** | **Supported** | `TypedAnimationEvent::StopFollowTarget` + `AttackerCommandAction::StopFollowTarget` (Phase 6A-5.2) |
| `main_mc_gotoAndStop` | **2 / 67** | **Supported** | `SwitchInternalStance` + `InternalStanceDef` / `internal_stances.json` (`sasuke_susanoo` `frame 2 <-> 3`, Phase 6A-5.3) |
| `loseEnergy` / `loseHp` | **1 / 67** each | Supported | `TypedAnimationEvent::{LoseEnergy, LoseHp}` + `ConditionExpr::FighterHpCmp` (Phase 6A-5.1) |
| `hurtFly` | **1 / 67** | **Supported** | `TypedAnimationEvent::HurtFly` (`as3_action_state = 22` + `vy_fp < 0` floor detachment, Phase 6A-5.2) |
| `setAllAct` | **1 / 67** | **Supported** | `TypedAnimationEvent::SetAllAct` + `CancelWindows::set_all_act()` (Phase 6A-5.2) |
| `speedUp` | **1 / 67** | **Supported** | `TypedAnimationEvent::SpeedUp` (`60 Hz` timer + `effective_speed_fp` + `SpeedBuffActive`, Phase 6A-5.2) |
| `getEnergy` / `getEnergyOverload` | **0 / 67** each | **Supported** | `ConditionExpr::{FighterEnergyCmp, FighterEnergyOverload}` + `energy_overload` threshold `30 * FP_SCALE` (Phase 6A-5.3) |

---

## 2. Porting Complexity Tiers (`67` Audited Forms)

| Tier | Count | Criteria | Forms |
| --- | ---: | --- | --- |
| **Tier 1 — Core Melee / Standard Clips** | **1** | Zero projectiles, attackers, `doWanKai`, `setBishaAIR`, hit-branching, counters, or custom resources (**1/1 native** in Phase 6A-2) | `ikkaku` |
| **Tier 2 — Projectiles, Attackers & Hit-Targets** | **6** | Adds `fire`, `addAttacker`, `setHitTarget`, `moveOnce`, or `setCross` without transforms, `setBishaAIR`, or Tier-4 subsystems (**6/6 native** across Phases 4D–6A-3) | `chad`, `deidara_old`, `ichigo_vizored`, `killerbee`, `naruto_fourTail`, `orochimaru` |
| **Tier 3 — Transformations, Aerial Bisha & State Queries** | **35** | Requires `doWanKai`, `setBishaAIR`, `justHit`, `justHitToPlay`, `getTargetState`, or `targetInRange` (**35/35 native** through Phase 6A-4.3) | `byakuya`, `deidara`, `gin`, `grimmjow`, `ichigo`, `ichigo_bankai`, `ichigo_zero`, `kenshin`, `kenshin_slash`, `kimimaro`, `konan`, `lee_domen`, `madara`, `naruto_hermit`, `naruto_kurama`, `naruto_oneTail`, `neji`, `obito`, `obito_trueColors`, `ogihci`, `ogihci_bankai`, `pain`, `pain_old`, `renji`, `rukia`, `rukia_shikai`, `sakura`, `sasuke`, `sasuke_mantra`, `sasuke_susanoo_old`, `toushirou`, `toushirou_bankai`, `ulquiorra`, `ulquiorra_resurreccion`, `uryuu` |
| **Tier 4 — Custom State Machines, Counters & Resources** | **25** | Requires counters (`setHurtAction`), healing (`addHpPercent`), HP/energy drain (`loseHp`, `loseEnergy`), `getAttacker`, `speedUp`, `setTargetVelocity`/`Damping`, `setCrossMap`, `setAllAct`, `hurtFly`, `stopFollowTarget`, or reversible internal swap (`main_mc_gotoAndStop`) (**`22 / 25` native through Phase 6A-5.3**: `naruto` + Batch 1 `7` + Batch 2 `5` + Batch 3 `9` incl. internal stance `form_susanoo`) | `aizen`, `byakuya_bankai`, `gaara`, `gaara_old`, `ichigo_vizored_half`, `itachi`, `itachi_old`, `jiraiya`, `juggo`, `kakashi`, `kakashi_kamui`, `karin`, `kenpachi`, `lee`, `mayuri`, `minato`, `naruto`, `orihime`, `sasuke_susanoo`, `sasuke_susanoo::form_susanoo`, `soifon`, `starrk`, `temari`, `uryuu_ginreigojiaku`, `yoruichi` |
