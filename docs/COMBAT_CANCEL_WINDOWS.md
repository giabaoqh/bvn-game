# BVN Native Online — Combat Cancel Windows & Input Priority (`FighterMcCtrler` / `FighterKeyCtrl`)

Deterministic cancel-window model implemented in `CancelWindows` ([src/simulation/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/simulation/mod.rs)) based directly on `FighterMcCtrler.as:785-865, 1005-1075` and `FighterKeyCtrl.as:70-120`.

---

## 1. Grounded Action & Cancel Priority Order

During both idle ground startup and open `CancelWindows` inside attacking clips, directional/button priority matches AS3 strictly:
1. **Bisha (`bisha_just_pressed`)** — checked first (`Qi >= 100` for normal `bisha` / `bisha_up`, `Qi >= 300` for `bisha_super`), clearing active cancel slots on entry:
   - `Down + Bisha` (`S+I`): `"超必杀"` (`cancel_windows.bisha_super`, `300` Qi)
   - `Up + Bisha` (`W+I`): `"上必杀"` (`cancel_windows.bisha_up`, `100` Qi)
   - Neutral `Bisha` (`I`): `"必杀"` (`cancel_windows.bisha`, `100` Qi)
2. **Skill (`skill_just_pressed`)**:
   - `Down + Skill` (`S+U`): `"招2"` (`cancel_windows.zhao2`)
   - `Up + Skill` (`W+U`): `"招3"` (`cancel_windows.zhao3`)
   - Neutral `Skill` (`U`): `"招1"` (`cancel_windows.zhao1`)
3. **Direction + Attack (`attack_just_pressed`) — `setSkill1` / `setSkill2` BEFORE neutral `attack`**:
   - `Down + Attack` (`S+J`): `"砍技1"` (idle ground startup or `cancel_windows.skill1`)
   - `Up + Attack` (`W+J`): `"砍技2"` (idle ground startup or `cancel_windows.skill2`)
   - Neutral `Attack` (`J` when `!(up || down || jump)` per `FighterKeyCtrl.as:72`): `"砍1"` (idle) or `cancel_windows.attack` (e.g. `"砍2"`, `"砍3"`, `"砍技22"`).
4. **Dash (`dash_just_pressed`)**: allowed when `cancel_windows.dash == true` (`setDash`).
5. **Jump (`jump_just_pressed`)**: allowed when `cancel_windows.jump == true` (`setJump`).

---

## 2. Airborne Cancel Slots & Cleanup Invariants

- Inside airborne clips (`setAttackAIR` -> `cancel_windows.attack_air`, `setSkillAIR` -> `cancel_windows.skill_air`, `setAirMove` -> `cancel_windows.air_move`), only unlocked aerial transitions fire; `"setBishaAIR"` remains unimplemented (`Unsupported` -> Tier 3).
- Whenever any clip transitions or `endAct()` / `enter_idle()` fires, `CancelWindows::clear()` wipes every window so stale cancels never leak across frames or rollbacks.
- All `CancelWindows` fields participate directly in `MatchSimState::state_hash()` under `MATCH_STATE_VERSION = 4`.
