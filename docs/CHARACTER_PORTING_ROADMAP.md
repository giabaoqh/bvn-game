# BVN Native Online — Multi-Phase Character Porting Roadmap

Phased expansion plan built directly on the verified `67`-form audit (`character_catalog.json`, `mechanics_matrix.json`, `animation_coverage.json`) without sacrificing determinism, rollback performance, or zero server cost.

---

## Phase 6A-1 *(Completed — Audit & Foundation)*
- Completed discovery & validation of all `65` playable entries, `11` NPCs, `37` assists, and `2` special assets (`minato.swf`, `sasuke_susanoo::form_susanoo`).
- Mapped `19` `doWanKai` DAG edges and `2` reversible `main_mc` stance-swap edges.
- Automated audit checks (`tools/audit_character_roster.py`, `tools/audit_character_mechanics.py`, `tools/audit_animation_coverage.py`).

## Phase 6A-2 *(Current — Completed: Data-Driven Pipeline, Core Combat Mechanics & Pilot `ikkaku`)*
1. **Combat Core Parity Fixes ([src/animation/mod.rs](../src/animation/mod.rs), [src/simulation/mod.rs](../src/simulation/mod.rs))**:
   - Implemented `CancelWindows::{skill1, skill2}`, `slowDown` time dilation (`slow_down_ticks`, `slow_down_rate_fp`), `MoveOnce`, `JustHitToPlay`, and full `endAct` steel-body/flag cleanup (`23` Supported / `5` Partial / `17` Unsupported APIs).
   - Bumped `MATCH_STATE_VERSION = 4` alongside [tests/fixtures/bvn_3600f_replay_fixture_v4.json](../tests/fixtures/bvn_3600f_replay_fixture_v4.json) while preserving historical v3 fixture untouched.
2. **Catalog-Driven Pipeline & Hardcoded Limit Removal**:
   - Replaced static `VARIANTS` map with catalog-driven `discover_conversion_specs()`, `analyze_character_dependencies()`, atomic `.staging` promotion, and `--character` / `--tier` / `--dry-run` CLI in `build_pipeline.py` (`PIPELINE_VERSION = "6A-2.1"`).
   - Replaced hardcoded `base_ids` in `MenuSelectionSession::build_character_slots()` and removed hardcoded `== 5` test gates.
3. **Pilot Conversion (`ikkaku`) & Tier-2 Dry-Run Audit**:
   - Converted & verified Tier-1 **`ikkaku`** (`tests/phase6a2_ikkaku.rs`, parity report `generated/reports/ikkaku_parity_report.json`, 3600f dual-process UDP `0x23c5f5f7f17672df` with `0` desyncs).
   - Verified Tier-2 dry-run readiness (`naruto_fourTail` `SUCCESS` with `addAttacker`/`moveToTarget` partial notes; `chad`, `deidara_old`, `killerbee`, `orochimaru` `BLOCKED_DEPENDENCY` awaiting FFDec SWF export and zero unsupported mechanics).

## Phase 6A-3 *(Completed — Tier 2 Batch Conversion & Transformation Expansion)*
1. **Converted & Verified All 5 Remaining Tier-2 Variants (`11` Native Variants Total)**:
   - Exported `chad`, `deidara_old`, `killerbee`, and `orochimaru` via FFDec CLI (`naruto_fourTail` built from `exported/naruto/` `sprite 1877`). All 5 passed `--force` SHA-256 bit-identity, `validate_native_assets.py` (`17/17 OK`), generated parity reports (`0` unsupported events; `orochimaru` SWF empty attacker defs honestly disclosed), and dedicated mechanics/rollback suites ([tests/phase6a3_transformations.rs](../tests/phase6a3_transformations.rs), [tests/phase6a3_tier2_mechanics.rs](../tests/phase6a3_tier2_mechanics.rs), [tests/phase6a3_tier2_rollback.rs](../tests/phase6a3_tier2_rollback.rs)).
2. **Engine, Obfuscation & Selection Fixes (`MATCH_STATE_VERSION = 5`)**:
   - Fixed AS3 decompiler obfuscation patterns (`extract_animations.py`), `Bullet.as` visual-bounds projectile `default_hit_area`, `AttackerSpawnParams` offset overrides, `MoveToTarget` wall-flip (`dx > 0`), `FighterMcCtrler::doAction` reset on `setHitTarget`, `AnimationPlayerState::pending_enter_frame0` on `start_frame`, and load-order-invariant `variant_id_hash` in `state_hash()`.
   - Separated authentic `select.xml` selection hierarchy (`RosterSelectRole`: `RootGrid`, `DualListed`, `SubmenuOnly`, `LegacyOldVariant`) from `doWanKai` transformation graphs ([ROSTER_SELECTION_ARCHITECTURE.md](./ROSTER_SELECTION_ARCHITECTURE.md), [tests/phase6a3_roster_selection.rs](../tests/phase6a3_roster_selection.rs)).

## Phase 6A-4.1 *(Completed — Advanced Mechanics Foundation & Tier 3 Pilot Batch)*
1. **Promoted Core Tier-3 APIs & Structured Conditionals (`MATCH_STATE_VERSION = 6`)**:
   - Implemented deterministic `setBishaAIR`, `justHit`, `getTargetState`, `targetInRange`, and `HitVoOverride` alongside structured AS3 conditional AST parsing (`PIPELINE_VERSION = "6A-4.1"`, `MAX_CONDITION_EVAL_DEPTH = 16`, `27` Supported / `3` Partial / `15` Unsupported).
   - Generated full `35`-form [TIER3_DEPENDENCY_PLAN.md](./TIER3_DEPENDENCY_PLAN.md) (`generated/catalog/tier3_dependency_plan.json`).
2. **Tier-3 Pilot Batch Converted (`16` Native Variants Total)**:
   - Exported & converted `deidara`, `grimmjow`, `naruto_hermit`, `naruto_kurama`, and `renji` (`validate_native_assets.py` `22/22 OK`, `select.xml:71` `naruto_hermit`/`naruto_kurama` fixed, verified across `dist = 2, 4, 6, 8` through `3600f` + real 2-process LAN & `Noise_XX` + `0.1.0-phase6a4.1` bundle).

## Phase 6A-4.2 *(Completed — Transformation Chains, Advanced Movement & Tier 3 Expansion)*
- Exported & converted **6 `doWanKai` pairs (`12` new variants -> `28` native variants total)**: `rukia`/`rukia_shikai`, `toushirou`/`toushirou_bankai`, `ogihci`/`ogihci_bankai`, `ulquiorra`/`ulquiorra_resurreccion`, `kenshin`/`kenshin_slash`, `sasuke`/`sasuke_mantra` (`11/19` `doWanKai` edges complete; `20/35` Tier-3 forms implemented, `15` remaining).
- Implemented `moveTarget` (`MoveTargetParamVO` + `follow_anchors`), `SetActionSlot`, `DoWanKai` `initMc->idle` cleanup, `AttackerSpawnParams` `range_x/y` + `followTarget`, `*ckm` `check_rects`, closure fingerprinting (`compute_*_fingerprint_with_closures`, `ensure_loaded_closure`), scrollable `CharacterSelection`, `MATCH_STATE_VERSION = 7`, `PIPELINE_VERSION = "6A-4.2"`, and `0.1.0-phase6a4.2` bundle.

## Phase 6A-4.3 *(Completed — Remaining `15` Tier-3 Forms, Generic Hit Probes & `43` Native Variants)*
- Implemented full `*ckm` `FrameCollision::check_rects` probes (`obito`, `obito_trueColors`), attacker-level `setHitTarget` + `AttackerDef::check_rects_by_frame` (`pain::zh2/zh3`), broadened fighter `setHitTarget`, `clear_move_target_for_fighter`, `getTargetSP().actionState` AST extraction (`byakuya`), obfuscated `{("x"):...}` / `"move_mc".moveTarget(null)` recovery, expanded sprite atlas guard (`pack_sprites_shelf <= 4096`), and `select.xml` classification fixes (`sasuke_susanoo_old`, `obito_trueColors`), bumping `MATCH_STATE_VERSION = 8` and `PIPELINE_VERSION = "6A-4.3"`.
- Converted & verified all **15 remaining Tier-3 forms (`43` native variants total, `35/35` Tier-3 complete)**: `gin`, `kimimaro`, `konan`, `madara`, `neji`, `sakura`, `lee_domen`, `pain`, `pain_old`, `sasuke_susanoo_old`, `byakuya`, `ichigo_zero`, `uryuu`, `obito`, `obito_trueColors` (`13/19` `doWanKai` edges native), plus audited Tier-4 dependency roadmap (`generated/catalog/tier4_dependency_plan.json`).

## Phase 6A-5.1 *(Completed — Tier 4 Special Combat Foundation & Batch 1: `50` Native Variants)*
- Reconciled all `25` Tier-4 forms (`8` now native: `naruto` + `7` Batch 1) against `65` playable entries (`67` audited forms, `15` unported playable variants + `minato` / `sasuke_susanoo::form_susanoo` `ExcludedInternal`), normalizing Tier 4 phases to `6A-5.1`–`6A-5.4` (keeping Phase 6B dedicated to Full Maps & Assists).
- Implemented AS3-accurate `setHurtAction` (`actionState = 16`), `setCatch1`/`setCatch2` + `allowCatch` (`hitType = 11`, `isBreakDef = true`), `addHpPercent`, `loseHp` + `FighterHpCmp` (`$fighter_ctrler.hp`), `loseEnergy`, and `SetTargetApplyG` (`33` Supported / `2` Partial / `11` Unsupported = `46` APIs), fixed `MoveTarget` `is_apply_g` restoration & `万解W`/`万解S`, and bumped `MATCH_STATE_VERSION = 9`, `PIPELINE_VERSION = "6A-5.1"`.
- Converted & verified **7 Batch 1 Tier-4 forms (`50` native variants total, `17/19` `doWanKai` edges native)**: `aizen`, `byakuya_bankai`, `ichigo_vizored_half`, `itachi_old`, `kenpachi`, `lee`, `orihime` (`56/56 OK` asset validation, `186` Rust tests, `34` Python unit tests, v9 fixture verified, v3–v8 preserved).

## Phase 6A-5.2 *(Completed — Advanced Attacker, Target Control & Batch 2: `55` Native Variants, `19/19` `doWanKai`)*
- Implemented generic `getAttacker` (`HasAttacker`, `BindAttackerAlias`, `AttackerControl`), advanced `SkillEntityState` lifecycle (`playing`, `allow_cross_x`, `allow_cross_bottom`), `SetTargetVelocity`, `SetTargetDamping`, `HurtFly` (`as3_action_state = 22` + `vy < 0` floor detachment), `SetAllAct`, `SpeedUp`, `AddTargetQi`/`TransferTargetQiToSelf`, `DefineHitVo`, `MoveOnceScaledVar` (`yh`/`dist`/`loops`/`Loop_num`), `TargetIsInAir`, `FighterEnergyCmp`/`AddEnergy`, split-stack `setActionSlot`, and shared tall-page atlas packing (`aizen`: `82 -> 62` pages) (`41` Supported / `2` Partial / `3` Unsupported = `46` APIs, `MATCH_STATE_VERSION = 10`, `PIPELINE_VERSION = "6A-5.2"`).
- Exported, converted & verified **5 Batch 2 Tier-4 forms (`55` native variants total, `13/25` Tier-4, `19/19` (100%) `doWanKai` edges native)**: `kakashi`, `kakashi_kamui`, `karin`, `uryuu_ginreigojiaku`, `yoruichi`, plus `naruto::hurtFly` parity (`61/61 OK` asset validation, `200` Rust tests, `36` Python unit tests, `v10` fixture verified, `v3..v9` preserved, portable bundle `0.1.0-phase6a5.2`).

## Phase 6A-5.3 *(Completed — Internal Stance System, Energy Overload & Batch 3: `64 / 65` Native Variants)*
- Implemented deterministic `getEnergy()`, `getEnergyOverload()`, `SwitchInternalStance` (`main_mc::gotoAndStop`), `InternalStanceDef` + `internal_stances.json`, `SetBeHitFlag`, `SetDefense`, `SetMove` (`CancelWindows::move_cancel` for `itachi::招2`), AST predicates (`FighterIsInAir`, `FighterSpeedCmp`, `FighterBeHit`, `OwnerActionStateCmp`), and obfuscated `addAttacker` extraction (`45` Supported / `1` Partial / `0` Unsupported = `46` APIs, `MATCH_STATE_VERSION = 11`, `PIPELINE_VERSION = "6A-5.3"`).
- Exported, converted & verified **9 Batch-3 Tier-4 playable variants (`64 / 65` native variants total, `22/25` Tier-4, `19/19` `doWanKai` + `2/2` internal stance edges)**: `soifon`, `starrk`, `temari`, `jiraiya`, `mayuri`, `juggo`, `itachi`, `gaara_old`, and `sasuke_susanoo` (integrating stance `form_susanoo` sprite `807`, keeping `minato` and standalone `form_susanoo` excluded) (`70/70 OK` asset validation, `213` Rust tests, `39` Python unit tests, `v11` fixture verified, `v3..v10` preserved, portable bundle `0.1.0-phase6a5.3`).

## Phase 6A-5.4 *(Next)* — Tier 4 Completion Verification & `gaara` (`sandMc`) -> `65 / 65`
- Implement `sandMc` entity (`gaara`, raising native roster `64 -> 65 / 65`), keep `minato.swf` & standalone `sasuke_susanoo::form_susanoo` excluded from playable selection, audit remaining `Partial` cases on `addAttacker`, and verify full `65 / 65` Tier-4 parity.

## Phase 6B — Full Maps, Audio & Assists (`20` Stages, `37` Assists, `moreFighter` Tray UI)
- Interactive `moreFighter` tray tabs in `CharacterSelection`, remaining stages (`20` `map.xml` entries), and remaining `35` assists (`assist.xml`).
