# Native Port — Gaara (`gaara` / 我爱罗)

**Character ID**: `gaara` (`fighter/gaara.swf`, Sprite `524`, Comic Type `1` / Naruto, Defense Type `1`)  
**Selection Hierarchy**: `RosterSelectRole::RootGrid` (parent of `gaara_old` `LegacyOldVariant` per `select.xml`)  
**Bundle Location**: [generated/characters/gaara/](file:///home/giabaoqh/Projects/bvn-native/generated/characters/gaara/character.json) (`10,291,521` bytes, `16` files, bit-identical across 2x `--force` builds)  
**Pipeline / Rollback Version**: `PIPELINE_VERSION = "6A-5.4"`, `MATCH_STATE_VERSION = 12`

---

## 1. Original ActionScript 3 & SWF Mechanics Audit

Source evidence from `exported/gaara/scripts/`:
1. **`flyMode` Air Hover & `sandMc#155` Spawn** (`gaara_fla/我爱罗_5.as`, `sandMc2_15.as`):
   - `flyMode = false` initializes on `frame1()` (`站立`), `frame25()`, and `frame61()` (`落地`); transitions to `flyMode = true` via `SetTimelineVar` on `跳砍` (`frame100`), `跳砍1_end` (`frame125`), `跳招` (`frame150`), and `砍技21` (`frame411/415`).
   - Air hover and aerial chains check `ConditionExpr::VarCmp { name: "flyMode", op: Eq, value: 1 }` to keep `isApplyG(false)` or branch to aerial follow-ups (`跳招2`, `招10`).
   - Falling entry `"落"` (`frame56`, recorded in `AnimationsFile::stopped_entry_frames: [56]`) executes via `AnimationPlayerState::pending_stopped_entry` when entering `"落"` stopped (`go_frame(..., false, true)`), evaluating `if (flyMode)` and spawning `"sandMc"` (`sprite_id = 155`, `attacker_placements["sandMc"]["56"]`, `x_fp = 550`, `y_fp = 9139`).
2. **Same-Name Attacker Sprite Disambiguation** (`attacker_placements`):
   - Gaara spawns multiple visual/combat variants under shared attacker names: `sandMc` (`155` vs `856`), `sand` (`890`, `102`, `895`, `698`, `676`, `590`, `142`), and `sand0` (`155`, `814`), resolved deterministically at spawn by `source_frame` -> `attacker_placements[attacker_id][source_frame].sprite_id` (`src/simulation/mod.rs`).
3. **Cooldown Sentinel Attacker `"cd"`** (`cd0_19.as`, Sprite `123`):
   - Spawned at `跳砍1_end` (`frame129`) with `$attacker_ctrler.stop()` (`playing = false`), queried by `跳` (`frame90`: `if (!getAttacker("cd")) gotoAndPlay("跳砍1")`), and removed on `frame100` (`getAttacker("cd").removeSelf()`).
4. **Sand Burial (`sbs` Sprite `748`, `sbs2` Sprite `913`) & Attacker `setTouchFloor`** (`test2_fla/SBS_39.as`, `gaara_fla/sbs_94.as`, `FighterAttackerCtrler.as:67-84`):
   - Both attackers call `$attacker_ctrler.setTouchFloor("floor")` and `move(0, 100)` at frame `2`, then `$attacker_ctrler.stop()` at frame `3`.
   - `SkillEntityState::{is_touch_floor, touch_floor_action}` mirrors `FighterAttackerCtrler.render()` deterministically: when `!p.is_in_air && !p.is_touch_floor`, consumes `touch_floor_action` and jumps to `"floor"` (`frame 4`), firing `sbs1atm`/`sbs2atm`/`sbsatm` hitboxes and `removeSelf()` cleanly.
   - Note from `SBS_39.as` / `test2_fla/sand4_gif_22.as`: Flash `ENTER_FRAME` listeners (`sbsHandle` visual `target.visible = false` toggle, `sandWall::wallHandle` boundary clamp on top of `kj12atm`/`kj1atm` hitboxes) are documented honestly under the single `Partial` `addAttacker` API rather than fabricated.
5. **Super Move `bsmc` (`元件28_97.as`, Sprite `326`)**:
   - Uses existing `getAttacker("bsmc")`, `AttackerControl::GotoAndPlay("miss"|"start"|"big")`, `setTargetVelocity(0, -0.1)`, and `setTargetDamping(0, 0)`.

---

## 2. Asset & Parity Summary

- **Character bundle**: `49` clips (`stopped_entry_frames: [56]`), `36` `SkillDef` entries, `1` character atlas PNG (`1412` frames), `4` projectile/attacker atlas PNGs (`19` attackers, `5` projectiles).
- **Parity Report** ([gaara_parity_report.json](file:///home/giabaoqh/Projects/bvn-native/generated/reports/gaara_parity_report.json)): `95` static checks, `unsupported_events_count = 0`; preserves `attacker_hitbox_integrity` (`PARTIAL`, `review_required: true`) for authentic empty-hitbox SWF visual/mount/sensor attackers (`sand`, `sandMc`, `cd`, `sand0`, `sbs2`, `sandBall`) plus `addAttacker` (`45 Supported / 1 Partial / 0 Unsupported`); `Original Runtime Comparison Pending`.
- **Native Verification** ([tests/phase6a5_4_gaara.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_4_gaara.rs)):
  - `gaara_scripted_air_skill_and_landing_spawns_sandmc`: verifies `flyMode == 1` and `"落"` (`frame 56`) spawning `sandMc#155`.
  - `gaara_sbs_attacker_set_touch_floor_advances_into_floor_label`: verifies `sbs` & `sbs2` `setTouchFloor("floor")` advancing into `frame >= 4`.
  - `gaara_targeted_synctest_all_distances_2_4_6_8_and_snapshot_roundtrip`: GGRS `SyncTestSession` at distances `2, 4, 6, 8` across `sandMc`, `sbs` `"floor"`, and snapshot restore (`0` duplicate entities).
