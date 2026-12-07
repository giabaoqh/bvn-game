# BVN Native Online — Determinism & Animation Frame-0 Dispatch Audit

Engineering audit completed in subphase **6A-4.1A** across [src/animation/mod.rs](../src/animation/mod.rs), [src/app_state.rs](../src/app_state.rs), and [tests/phase6a4_1_registry_determinism.rs](../tests/phase6a4_1_registry_determinism.rs).

---

## 1. Animation Start-Frame (`pending_enter_frame0`) Fixes (`src/animation/mod.rs`)

Inspection of `AnimationPlayerState::advance_ticks` identified three subtle timeline edge bugs that could mis-dispatch or double-fire `start_frame` (`cursor == 0`) events:
1. **Loop Wrap Double-Fire**: `"loop"` wrap paths previously kept `pending_enter_frame0 = true` or cleared frame-0 state inconsistently across wrap boundaries.
2. **Spurious `"end_to_idle"` Idle Trigger**: wrapping from final frame into idle could emit frame-0 idle signals while `!self.playing || self.pending_enter_frame0`; fixed via guard `&& self.playing && !self.pending_enter_frame0`.
3. **`cadence == 1` (`60 FPS`) Event Overwrite**: fixed `frame_events = ...` overwrite to `.extend(...)` so `frame_0` events queued on entry are preserved cleanly alongside step events.

---

## 2. Registry Load-Order & Empty-Hitbox Disclosure

- **Load-Order Determinism ([tests/phase6a4_1_registry_determinism.rs](../tests/phase6a4_1_registry_determinism.rs))**:
  - Verified identical `MatchSimState::state_hash()` across full 16-variant alphabetical registries vs shuffled subsets using `variant_id_hash: u64`.
- **Orochimaru & Legacy Variant UI Audit ([src/app_state.rs](../src/app_state.rs))**:
  - `build_character_slots` dynamically scans `<character_root>/projectiles.json` for attackers with `hitboxes_by_frame.is_empty()`, labeling `orochimaru` cleanly as `"Partial (empty SWF hitbox: zzz1, snake)"` and `deidara` as `"Partial (empty SWF hitbox: su)"` without blocking `RootGrid` selection or fabricating missing SWF shapes.
  - Confirmed `deidara_old` (`LegacyOldVariant`) stayed selectable even prior to converting `deidara`, and stays cleanly accessible afterward.
