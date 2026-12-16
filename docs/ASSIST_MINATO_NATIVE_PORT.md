# Assist `minato` — Native Port (波风·水门)

Phase 6B-2.2a. Source `fighter/fz/minato.swf`, `main_mc` sprite 89, 170 frames.
Gameplay fingerprint `0069e43340b68cacf890d170acfb40e4bc69cb24c953316347d7d14d6bb85726`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 20 | 5 | 0,20 | 0 | 1 | False |
| `atm3` | 20 | 3 | 5,-10 | 1000 | 0 | False |
| `atm5` | 5 | 4 | 0,20 | 300 | 0 | False |
| `atm2` | 40 | 3 | 6,0 | 1000 | 0 | False |
| `atm4` | 20 | 6 | 4,0 | 1000 | 0 | True |

- Hitbox frames (direct `main_mc` children named after a HitVO id): [35, 36, 37, 75, 76, 77, 104, 105, 139, 140, 141, 142, 143, 144, 145, 146, 147, 148, 149, 150, 151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163]
- Sensor check frames (`check_rects_by_frame`): []
- Frame labels: `{"atm": 128, "attack2": 62}`

### Timeline
- Gameplay methods: bisha, damping, endAct, endBisha, finish, gotoAndPlay, justHit, move, moveToTarget
- Presentation-only methods: endShadow, shadow, shine
- Explicit finish/removeSelf frames: [91, 170]; implicit end (`Assister.renderAnimate`): frame 169
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 44, missing frames [], empty frames [1, 30, 84, 91, 98, 170], total atlas bytes 243553.

## Verification
- Fighter×assist×slot matrix: 130 cells, `{'PASS': 130}`
- Assist×stage matrix: 19 cells, `{'PASS': 19}`
- Rust tests: `tests/phase6b2_2a_assists.rs`
- Flash runtime comparison: Pending

## Partial (shared)
- Native `hit_cooldown=6` throttle retained on Assister alongside per-activation `hit_records` for `justHit`
- Assist ground contact uses `playerBottom` only; original `GameLogic.isInAir` also applies `FloorVO` platforms
- Nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are `main_mc` frame scripts)
