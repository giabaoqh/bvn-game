# Assist `nemu` — Native Port (涅·音梦)

Phase 6B-2.2a. Source `fighter/fz/nemu.swf`, `main_mc` sprite 35, 101 frames.
Gameplay fingerprint `f25c1a675910ac4031a849edd22ed9bfc272875225714f95c3a81d3a9b0cc1d5`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 20 | 2 | 3,0 | 500 | 0 | False |
| `atm2` | 40 | 3 | 10,0 | 500 | 0 | True |

- Hitbox frames (direct `main_mc` children named after a HitVO id): [51, 52, 53, 57, 58, 59, 84, 85, 86]
- Sensor check frames (`check_rects_by_frame`): [32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49]
- Frame labels: `{"attack2": 75, "攻击2": 50}`

### Timeline
- Gameplay methods: bisha, damping, endAct, endBisha, finish, gotoAndPlay, move, setDirectToTarget, setHitTarget
- Presentation-only methods: endShadow, shadow, shine, walk
- Explicit finish/removeSelf frames: [72]; implicit end (`Assister.renderAnimate`): frame 100
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 17, missing frames [], empty frames [1], total atlas bytes 30293.

## Verification
- Fighter×assist×slot matrix: 130 cells, `{'PASS': 130}`
- Assist×stage matrix: 19 cells, `{'PASS': 19}`
- Rust tests: `tests/phase6b2_2a_assists.rs`
- Flash runtime comparison: Pending

## Partial (shared)
- Native `hit_cooldown=6` throttle retained on Assister alongside per-activation `hit_records` for `justHit`
- Assist ground contact uses `playerBottom` only; original `GameLogic.isInAir` also applies `FloorVO` platforms
- Nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are `main_mc` frame scripts)
