# Assist `ichigo_hollow` — Native Port (黑崎·一护 牛头)

Phase 6B-2.2a. Source `fighter/fz/ichigo_hollow.swf`, `main_mc` sprite 40, 97 frames.
Gameplay fingerprint `74c79a3c8f0c942cc5d9881dbd23b0b7e90677398b9800ab5264cee80cd3ccf8`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 50 | 6 | 10,-10 | 500 | 0 | False |
| `atm2` | 10 | 1 | 5,-10 | 600 | 0 | False |
| `atm3` | 150 | 5 | 10,10 | 0 | 1 | True |

- Hitbox frames (direct `main_mc` children named after a HitVO id): [40, 41, 60, 61, 62, 79, 80, 81, 82]
- Sensor check frames (`check_rects_by_frame`): []
- Frame labels: `{"act0_UNUSE": 56, "act1": 69}`

### Timeline
- Gameplay methods: bisha, damping, endAct, endBisha, finish, gotoAndPlay, move, moveToTarget, setApplyG
- Presentation-only methods: endShadow, shadow, shine
- Explicit finish/removeSelf frames: [97]; implicit end (`Assister.renderAnimate`): frame 96
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 20, missing frames [], empty frames [1, 32, 59], total atlas bytes 100873.

## Verification
- Fighter×assist×slot matrix: 130 cells, `{'PASS': 130}`
- Assist×stage matrix: 19 cells, `{'PASS': 19}`
- Rust tests: `tests/phase6b2_2a_assists.rs`
- Flash runtime comparison: Pending

## Partial (shared)
- Native `hit_cooldown=6` throttle retained on Assister alongside per-activation `hit_records` for `justHit`
- Assist ground contact uses `playerBottom` only; original `GameLogic.isInAir` also applies `FloorVO` platforms
- Nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are `main_mc` frame scripts)
