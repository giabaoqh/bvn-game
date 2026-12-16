# Assist `sakura` — Native Port (春野·樱)

Phase 6B-2.2a. Source `fighter/fz/sakura.swf`, `main_mc` sprite 86, 78 frames.
Gameplay fingerprint `23aa405037b5143048bd7f468a309c7d86d79466e47ddc017893cdc9e7c06ebd`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 100 | 3 | 8,0 | 1000 | 0 | True |

- Hitbox frames (direct `main_mc` children named after a HitVO id): [53, 54, 55]
- Sensor check frames (`check_rects_by_frame`): [32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49]
- Frame labels: `{"hit": 52}`

### Timeline
- Gameplay methods: bisha, damping, endBisha, finish, move, setHitTarget
- Presentation-only methods: dash, endShadow, shadow, walk
- Explicit finish/removeSelf frames: [78]; implicit end (`Assister.renderAnimate`): frame 77
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 16, missing frames [], empty frames [1], total atlas bytes 11033.

## Verification
- Fighter×assist×slot matrix: 130 cells, `{'PASS': 130}`
- Assist×stage matrix: 19 cells, `{'PASS': 19}`
- Rust tests: `tests/phase6b2_2a_assists.rs`
- Flash runtime comparison: Pending

## Partial (shared)
- Native `hit_cooldown=6` throttle retained on Assister alongside per-activation `hit_records` for `justHit`
- Assist ground contact uses `playerBottom` only; original `GameLogic.isInAir` also applies `FloorVO` platforms
- Nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are `main_mc` frame scripts)
