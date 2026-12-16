# Assist `yachiru` — Native Port (草鹿·八千流)

Phase 6B-2.2a. Source `fighter/fz/yachiru.swf`, `main_mc` sprite 36, 99 frames.
Gameplay fingerprint `c2c27af0e62529f99047e93bbe1bb5cb7683142a4c82be542197054b69025678`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 50 | 3 | 6,-6 | 800 | 0 | False |

- Hitbox frames (direct `main_mc` children named after a HitVO id): [68, 69, 70]
- Sensor check frames (`check_rects_by_frame`): [38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52]
- Frame labels: `{"攻击2": 63}`

### Timeline
- Gameplay methods: attackUp, bisha, damping, defenseUp, endAct, endBisha, finish, move, moveToTarget, setDirectToTarget, setHitTarget
- Presentation-only methods: endShadow, shadow, shine, walk
- Explicit finish/removeSelf frames: [61, 99]; implicit end (`Assister.renderAnimate`): frame 98
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 30, missing frames [], empty frames [1, 36, 37, 61, 62], total atlas bytes 55013.

## Verification
- Fighter×assist×slot matrix: 130 cells, `{'PASS': 130}`
- Assist×stage matrix: 19 cells, `{'PASS': 19}`
- Rust tests: `tests/phase6b2_2a_assists.rs`
- Flash runtime comparison: Pending

## Partial (shared)
- Native `hit_cooldown=6` throttle retained on Assister alongside per-activation `hit_records` for `justHit`
- Assist ground contact uses `playerBottom` only; original `GameLogic.isInAir` also applies `FloorVO` platforms
- Nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are `main_mc` frame scripts)
