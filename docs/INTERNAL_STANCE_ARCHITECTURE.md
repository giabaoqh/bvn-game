# BVN Native Online — Internal Stance Architecture (`main_mc.gotoAndStop`)

Data-driven runtime state machine enabling reversible in-place form switches on a single `FighterSimState` (`main_mc` frame `2 <-> 3` on `sasuke_susanoo`) without spawning fake fighters, corrupting fighter identity, or polluting the selectable roster.

---

## 1. Runtime Data Model ([src/assets.rs](../src/assets.rs), [src/simulation/mod.rs](../src/simulation/mod.rs))

- **`InternalStanceSummary`** (embedded in `CharacterData::internal_stances` so closure/match fingerprinting detects metadata mismatch): `root_frame`, `sprite_id`, `name`, `start_steel_body`, `defense_type`, `gameplay_fingerprint_sha256`.
- **`InternalStanceDef`** (stored in `<char>/internal_stances.json` and loaded lazily inside `LoadedCharacterAssets::internal_stances`): full stance-specific `MovementStats`, `skills`, `clips`, `enter_events`, `collision`, `atlas`, `projectiles`, `projectile_atlas`, and `sound_cues`.
- **`FighterSimState` & `SkillEntityState` State**:
  - `FighterSimState::active_stance_frame: u16` (`0` = base fighter form, e.g. `3` = `sasuke_susanoo::form_susanoo`).
  - `FighterSimState::stance_be_hit: bool` (`TypedAnimationEvent::SetBeHitFlag`, matching `this.beHit` flag checked inside stance `3` `站立`).
  - `SkillEntityState::owner_stance_frame: u16`: child attackers/projectiles resolve hitboxes, animation clips, and texture sub-atlases from the stance active when spawned, remaining valid even if the owner reverts stance mid-projectile.
- **`LoadedCharacterAssets` Resolution Helpers**: `active_stance()`, `active_movement()`, `active_defense_type()`, `active_clips()`, `active_skills()`, `active_collision()`, `active_atlas()`, `active_projectiles()`, `active_projectile_atlas()`, and `active_sound_cues()`.

---

## 2. Deterministic Transition & Rendering Rules

- **`TypedAnimationEvent::SwitchInternalStance { target_root_frame }`**: Mapped strictly from `main_mc::gotoAndStop` / `parent.gotoAndStop` inside fighter timelines (`src/animation/mod.rs`, `EventCategory::Simulation`). Non-main-MC `gotoAndStop` calls stay clip-local `GotoAndStop`.
- **In-Place Switch Behavior**:
  - Preserves fighter slot identity, world position `(x_fp, y_fp)`, facing, HP, Qi, and `energy_fp` / `energy_overload` (matching AS3 `FighterMain` keeping the enclosing instance).
  - Applies stance `enter_events` on entry (e.g., bouncing back to base frame `2` if `energy < 20` or `energy_overload`), toggles `is_steel_body` per `start_steel_body` when entering/leaving Susanoo, and resets stance state cleanly on `DoWanKai` and round reset.
- **Rendering & Debug Overlay ([src/rendering/mod.rs](../src/rendering/mod.rs), [src/app_state.rs](../src/app_state.rs), [src/debug/mod.rs](../src/debug/mod.rs))**:
  - `VariantAtlasBundle::stances: HashMap<u16, StanceAtlasBundle>` preloads all stance texture pages during `MatchLoadingState::VerifyTextures`.
  - Active fighter/projectile sprites switch seamlessly between base atlas and `stances[&active_stance_frame]`; non-base stances skip base `nested_children` rendering and render stance-specific debug collision boxes.
