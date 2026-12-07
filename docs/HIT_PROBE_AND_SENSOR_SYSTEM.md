# BVN Native Online — Hit-Probe & Sensor System (`*ckm` & `setHitTarget`)

Deterministic design and AS3 parity reference for fighter and attacker proximity probes in [src/simulation/mod.rs](../src/simulation/mod.rs), [src/assets.rs](../src/assets.rs), and [tools/extract_animations.py](../tools/extract_animations.py).

---

## 1. Original ActionScript 3 Semantics

1. **Fighter Hit-Probes (`FighterMC.as:322-337`, `FighterMcCtrler.as:495-499, 725-728, 2092-2140`)**:
   - `setHitTarget(checker, hitTarget)` stores `_action.hitTargetChecker` and `_action.hitTarget`.
   - Every tick while the fighter is not in `Hurt` / `HurtFlying` / `DefenseHitting`, `renderCheckTargetHit()` calls `_fighter.getCtrler().getHitCheckRect(checker)` (`_mc.getChildByName(param1)`) and tests intersection against every target `FighterMain`'s `getBodyArea()` (`bdmn` hurtbox).
   - On intersection, `renderCheckTargetHit()` invokes `doAction(hitTarget)`, which zeros velocity/damping, calls `_action.clearAction()`, resets `isCross = false` and `isApplyG = true`, and jumps to `hitTarget` once.
2. **Attacker Hit-Probes (`FighterAttacker.as:369-455`, `FighterAttackerCtrler.as:67-113`)**:
   - `FighterAttackerCtrler.setHitTarget(checker, action)` registers `hitTargetChecker` & `hitTargetAction` on an attacker (`addAttacker`).
   - Every frame in `FighterAttackerCtrler.render()`, `renderCheckTargetHit()` intersects `_attacker.getHitCheckRect(hitTargetChecker)` with target `bdmn` and jumps via `gotoAndPlay(hitTargetAction)`.
   - Crucially (`FighterAttacker.as:392-398`), boxes whose stripped ID has no HitVO entry in `main_mc.as` (`zh20atm` on `pain::zh2`, `zh30atm` on `pain::zh3`) act solely as check sensors and **never** deal damage.

---

## 2. Deterministic Native Implementation

1. **Separation of Sensor Probes (`*ckm`) vs Damage Hitboxes (`*atm`)**:
   - `tools/extract_animations.py` places `*ckm` rects into `FrameCollision::check_rects` (`collision.json`) for fighters and `AttackerDef::check_rects_by_frame` (`projectiles.json`) for attackers.
   - Damage evaluation (`resolve_active_hitboxes` in `src/collision.rs`) reads **only** `hitboxes`; `*ckm` rects never produce hits or HP loss.
   - `check_hit_target_sensor()` reads `acol.hitboxes.iter().chain(acol.check_rects.iter())` (matching AS3 `getCheckHitRect`, which resolves both `*ckm` probes like `sbs0ckm`/`bs0ckm` and `*atm` proximity sensors like `kj20atm`/`tz0atm`/`bs0atm`), transforms by `(x_fp, y_fp, facing_right)` in Q24.8, and intersects opponent `bdmn` (`resolve_hurtboxes`).
2. **Attacker Probe State in Rollback Snapshots (`MATCH_STATE_VERSION = 8`)**:
   - `SkillEntityState` stores `hit_target_checker: Option<String>` and `hit_target_action: Option<String>`, both serialized and hashed in `MatchSimState::state_hash()`.
   - When `check_attacker_hit_target_sensor()` matches, `hit_target_checker`/`hit_target_action` clear atomically, `p.anim_frame` jumps directly to `att_def.labels[action_lbl]`, and `p.anim_tick` resets to `0`.
   - In `resolve_combat_hits()`, if an attacker's hitbox ID matches `proj.hit_target_checker` and has no matching `SkillDef` (`pain::zh20atm`, `pain::zh30atm`), it is skipped as sensor-only.
3. **Lifecycle Cleanup**:
   - `start_attack_clip`, `start_skill_clip`, `start_air_skill_clip`, `enter_idle`, `do_hurt`, `EndAct`, `DoWanKai`, and successful probe triggers clear `hit_target_checker` & `hit_target_action`, preventing stale probe misfires after interrupts.
   - `clear_move_target_for_fighter` restores opponent `is_apply_g = true` whenever `EndAct` or `ClearMoveTarget` terminates `moveTarget`.

---

## 3. Verified Characters & Test Coverage

- `obito`: `上必杀` (`sbs0ckm` frames `620..668` -> `上必杀2`) and `砍技2` (`kj20atm` -> `砍技21`).
- `obito_trueColors`: `必杀` (`bs0ckm` frames `776..805` -> `必杀2`).
- `pain`: `zh2` (`zh20atm` frames `12..24` -> `hit` frame `39`) and `zh3` (`zh30atm` frames `11..26` -> `hit` frame `43`).
- `kimimaro`, `lee_domen`, `pain_old`, `sakura`, `sasuke_susanoo_old`, `byakuya`, `ichigo_zero`: all `*atm` `setHitTarget` probes verified.
- Covered by [tests/phase6a4_3_hit_probes.rs](../tests/phase6a4_3_hit_probes.rs), [tests/phase6a4_3_character_batch.rs](../tests/phase6a4_3_character_batch.rs), and multi-distance rollback tests in [tests/phase6a4_3_rollback.rs](../tests/phase6a4_3_rollback.rs).
