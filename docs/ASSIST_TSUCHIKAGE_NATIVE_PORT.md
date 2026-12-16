# Assist `tsuchikage` — Native Port (大野木)

Phase 6B-2.2a. Source `fighter/fz/tsuchikage.swf`, `main_mc` sprite 77, 66 frames.
Gameplay fingerprint `a1cf8c64eef34c31cec29d6abd9d25b678c8b797db86f3e88617aba239c4084e`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 20 | 2 | 5,0 | 500 | 0 | False |
| `atm2` | 50 | 1 | 10,0 | 500 | 0 | False |
| `atm3` | 100 | 3 | 10,0 | 0 | 1 | False |

- Hitbox frames (direct `main_mc` children named after a HitVO id): [33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 51, 52, 53]
- Sensor check frames (`check_rects_by_frame`): []
- Frame labels: `{}`

### Timeline
- Gameplay methods: bisha, defenseUp, endAct, endBisha, finish
- Presentation-only methods: endShadow, shadow, shine
- Explicit finish/removeSelf frames: [66]; implicit end (`Assister.renderAnimate`): frame 65
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 30, missing frames [], empty frames [1], total atlas bytes 221765.

## Verification
- Fighter×assist×slot matrix: 130 cells, `{'PASS': 130}`
- Assist×stage matrix: 19 cells, `{'PASS': 19}`
- Rust tests: `tests/phase6b2_2a_assists.rs`
- Flash runtime comparison: Pending

## Partial (shared)
- Native `hit_cooldown=6` throttle retained on Assister alongside per-activation `hit_records` for `justHit`
- Assist ground contact uses `playerBottom` only; original `GameLogic.isInAir` also applies `FloorVO` platforms
- Nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are `main_mc` frame scripts)
