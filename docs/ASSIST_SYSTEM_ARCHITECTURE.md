# Assist System Architecture (Phase 6B-2.1)

## Layers
| Layer | Code | Role |
|---|---|---|
| Catalog | `tools/extract_assists.py::build_catalog` → `generated/catalog/assist_catalog.json` | Audits every `assist.xml` entry, separates random selectors and unlinked SWFs, assigns `native / convertible / blocked` |
| Analysis | `tools/assist_abc.py` | Bounded symbolic AVM2 reader for the `main_mc` class: `defineAction` HitVOs, `addFrameScript` frame → method calls, runtime-dependent branches |
| Conversion | `tools/extract_assists.py::extract_all_assists` | FFDec sprite/sound export → atlas → `assist.json`; staging dir → `validate_assist_dir` → atomic promote |
| Registry | `src/assist/mod.rs` (`AssistRegistry`, `load_assist_assets`) | Discovers promoted bundles at runtime; no hardcoded count. Rejects unknown timeline methods and hitboxes without a HitVO |
| Simulation | `src/simulation/mod.rs` (`AssistEntityState`, `tick_assists`, hit loop) | Deterministic Q24.8 integer state, part of `MatchState` (`Clone`, serde, hashed) |
| Netcode | `src/netcode/input.rs` (`BTN_ASSIST`), `rollback.rs` | Held assist bit travels in the GGRS input; full assist state restored by snapshot |
| Presentation | Bevy shell | Atlas rendering, `shine`/`shadow`/`dash` visuals, sound cues via `generated/audio/manifest.json` |

## Method contract
`src/assist/mod.rs` exports two lists:
- `ASSIST_GAMEPLAY_METHODS`: `attackUp, bisha, damping, endAct, endBisha, finish, move, moveToTarget, removeSelf, setApplyG, slowDown` — each has a simulation arm.
- `ASSIST_PRESENTATION_METHODS`: `dash, endShadow, shadow, shine, walk` — evidence: `FighterEffectCtrl` (visual) and `walk` (sound only).

Any other method in a bundle is a load error. The simulation catch-all `debug_assert!`s membership in the presentation list, so a silent no-op is impossible for gameplay calls.

## Identity and hashing
`assist_index` is a registry index and depends on installed bundles. It is never hashed. `state_hash`, rollback checksum and the match fingerprint use the stable `assist_id` and `gameplay_fingerprint_sha256`.

## State version
`MATCH_STATE_VERSION = 13`. Changes vs 12:
1. Activation is level-triggered (`assist_held`), allowed in `Idle | Walking | Defending` (`FighterKeyCtrl.specailSkill` uses `GameInputer.special(type,0)`; `FighterEventCtrl.addAssister` accepts actionState 0 and 20).
2. Implicit removal when `anim_frame` reaches `total_frames - 1` (`Assister.renderAnimate`).
3. `moveToTarget(x, y, setDirect)` re-faces only when `setDirect != false`.
4. `slowDown(s)` → global slow motion (`EffectCtrl.slowDown(1.5, s*1000)`).
5. `fzqi` is not reset on round start (`GameState.resetFight`).
6. No fallback to the first HitVO when a hitbox id is unknown.

Historical fixtures V3–V12 are kept unchanged and rejected by version; `tests/fixtures/bvn_3600f_replay_fixture_v13.json` is the canonical fixture.
