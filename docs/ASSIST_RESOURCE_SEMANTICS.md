# Assist Resource Semantics (`fzqi`)

Evidence: `FighterMain.as`, `FighterEventCtrl.addAssister`, `GameState.resetFight`, `TrainingCtrl`.

| Rule | Original | Native |
|---|---|---|
| Initial | `fzqi = 100` | `fzqi_fp = 100*256` |
| Max | `fzqiMax = 100` | clamp `0..=100*256` |
| Regen | `+0.2` per `renderAnimate` (30 FPS) | `+51` fp per animate tick (`0.2*256 = 51.2`, truncated) |
| Cost | `fzqi >= 100` required, then `fzqi = 0` | same, checked in the same tick as spawn |
| Gate | actionState `NORNAL (0)` or `DEFENCE_ING (20)` | `Idle | Walking | Defending`, not during a global freeze |
| Input | `GameInputer.special(type, 0)` held, only from `renderFloorAction` | `assist_held || assist_just_pressed`, grounded only |
| Duplicate | no explicit guard; `fzqi = 0` after spawn blocks re-summon for 500 animate ticks, longer than any assist | same (no extra guard) |
| Round start | not reset (`resetFight` resets HP, position, direct) | not reset (v13) |
| Training | `TrainingCtrler` sets `fzqi = 100` | training refill path |

## Known rounding
`0.2*256 = 51.2`; native adds 51. Full refill from 0: original 500 animate ticks, native 502 (`ceil(25600/51)`). Insufficient-fzqi refusal is tested in `tests/phase6b2_1_assists.rs`.

## Partial
Round reset of other fighter-wide resources (energy, buffs) is a fighter-system issue, tracked in `KNOWN_ISSUES.md`, not changed here.
