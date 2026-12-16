# Assist `shishio` — Native Port (志志雄·真实)

Phase 6B-2.2a. Source `fighter/fz/shishio.swf`, `main_mc` sprite 63, 113 frames.
Gameplay fingerprint `579904e5ad106c90a33a76370341afeb65d665ed5eed6e564b71e290415fae52`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 20 | 11 | 0,0 | 500 | 0 | True |
| `atm2` | 50 | 1 | 0,0 | 500 | 0 | False |
| `atm3` | 100 | 7 | 15,0 | 0 | 1 | False |

- Hitbox frames (direct `main_mc` children named after a HitVO id): [67, 68, 69, 81, 82, 86, 87, 88, 89, 90]
- Sensor check frames (`check_rects_by_frame`): [36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54]
- Frame labels: `{"攻击2": 65}`

### Timeline
- Gameplay methods: attackUp, bisha, damping, endAct, endBisha, finish, move, setHitTarget
- Presentation-only methods: dash, endShadow, shadow, shine
- Explicit finish/removeSelf frames: [64, 113]; implicit end (`Assister.renderAnimate`): frame 112
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 25, missing frames [], empty frames [1], total atlas bytes 910235.

## Verification
- Fighter×assist×slot matrix: 130 cells, `{'PASS': 130}`
- Assist×stage matrix: 19 cells, `{'PASS': 19}`
- Rust tests: `tests/phase6b2_2a_assists.rs`
- Flash runtime comparison: Pending

## Partial (shared)
- Native `hit_cooldown=6` throttle retained on Assister alongside per-activation `hit_records` for `justHit`
- Assist ground contact uses `playerBottom` only; original `GameLogic.isInAir` also applies `FloorVO` platforms
- Nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are `main_mc` frame scripts)
