# Assist `ikkaku` — Native Port (斑目·一角)

Phase 6B-2.2a. Source `fighter/fz/ikkaku.swf`, `main_mc` sprite 10, 105 frames.
Gameplay fingerprint `e6bd67bdfda98fe88f620b8120794df09b6cd420cc029036921e0d0d6e0edb2e`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 50 | 6 | 1,0 | 1000 | 0 | False |
| `atm2` | 50 | 6 | -10,0 | 1000 | 0 | False |
| `atm3` | 10 | 1 | 0,-0.1 | 500 | 0 | False |
| `atm4` | 50 | 7 | 6,-3 | 0 | 1 | False |

- Hitbox frames (direct `main_mc` children named after a HitVO id): [28, 29, 30, 31, 32, 36, 37, 38, 39, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97]
- Sensor check frames (`check_rects_by_frame`): []
- Frame labels: `{"攻击2": 58}`

### Timeline
- Gameplay methods: bisha, endAct, endBisha, finish, justHit
- Presentation-only methods: endShadow, shadow, shine
- Explicit finish/removeSelf frames: [57, 105]; implicit end (`Assister.renderAnimate`): frame 104
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 32, missing frames [], empty frames [1], total atlas bytes 517736.

## Verification
- Fighter×assist×slot matrix: 130 cells, `{'PASS': 130}`
- Assist×stage matrix: 19 cells, `{'PASS': 19}`
- Rust tests: `tests/phase6b2_2a_assists.rs`
- Flash runtime comparison: Pending

## Partial (shared)
- Native `hit_cooldown=6` throttle retained on Assister alongside per-activation `hit_records` for `justHit`
- Assist ground contact uses `playerBottom` only; original `GameLogic.isInAir` also applies `FloorVO` platforms
- Nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are `main_mc` frame scripts)
