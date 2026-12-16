# Assist `tsunate` — Native Port (纲手)

Phase 6B-2.2a. Source `fighter/fz/tsunate.swf`, `main_mc` sprite 107, 79 frames.
Gameplay fingerprint `fde5a22442277ea644aae37a0befc23a00a8f66def190df23e1d254d33fc135e`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 100 | 5 | 15,0 | 500 | 1 | False |

- Hitbox frames (direct `main_mc` children named after a HitVO id): [46, 47, 48]
- Sensor check frames (`check_rects_by_frame`): []
- Frame labels: `{}`

### Timeline
- Gameplay methods: addHp, damping, endAct, finish, move, moveToTarget
- Presentation-only methods: endShadow, shadow, shine
- Explicit finish/removeSelf frames: [79]; implicit end (`Assister.renderAnimate`): frame 78
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 36, missing frames [], empty frames [1, 39], total atlas bytes 71037.

## Verification
- Fighter×assist×slot matrix: 130 cells, `{'PASS': 130}`
- Assist×stage matrix: 19 cells, `{'PASS': 19}`
- Rust tests: `tests/phase6b2_2a_assists.rs`
- Flash runtime comparison: Pending

## Partial (shared)
- Native `hit_cooldown=6` throttle retained on Assister alongside per-activation `hit_records` for `justHit`
- Assist ground contact uses `playerBottom` only; original `GameLogic.isInAir` also applies `FloorVO` platforms
- Nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are `main_mc` frame scripts)
