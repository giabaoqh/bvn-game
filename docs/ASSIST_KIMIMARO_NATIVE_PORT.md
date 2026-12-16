# Assist `kimimaro` — Native Port (君麻吕)

Phase 6B-2.2a. Source `fighter/fz/kimimaro.swf`, `main_mc` sprite 31, 126 frames.
Gameplay fingerprint `2cb984f96156e3fc7a555a0f1b169ddb224760092582b11d276046ca60e25576`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 15 | 1 | 0,0 | 400 | 0 | False |

- Hitbox frames (direct `main_mc` children named after a HitVO id): [66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96]
- Sensor check frames (`check_rects_by_frame`): [34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49]
- Frame labels: `{"动作2": 66}`

### Timeline
- Gameplay methods: bisha, damping, endAct, endBisha, finish, move, setHitTarget
- Presentation-only methods: dash, endShadow, shadow
- Explicit finish/removeSelf frames: [65, 126]; implicit end (`Assister.renderAnimate`): frame 125
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 28, missing frames [], empty frames [1], total atlas bytes 443140.

## Verification
- Fighter×assist×slot matrix: 130 cells, `{'PASS': 130}`
- Assist×stage matrix: 19 cells, `{'PASS': 19}`
- Rust tests: `tests/phase6b2_2a_assists.rs`
- Flash runtime comparison: Pending

## Partial (shared)
- Native `hit_cooldown=6` throttle retained on Assister alongside per-activation `hit_records` for `justHit`
- Assist ground contact uses `playerBottom` only; original `GameLogic.isInAir` also applies `FloorVO` platforms
- Nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are `main_mc` frame scripts)
