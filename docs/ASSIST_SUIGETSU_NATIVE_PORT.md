# Assist `suigetsu` — Native Port (鬼灯·水月)

Phase 6B-2.1. Source `fighter/fz/suigetsu.swf`, `main_mc` sprite 32, 76 frames.
Gameplay fingerprint `e327e34022a1d14c7c807f8bd1fc771fef0dda415b9227e6b19ec6abcce0f0d4`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 20 | 1 | 3,0 | 500 | 0 | False |
| `atm2` | 50 | 6 | 5,-5 | 600 | 0 | False |

Hitbox frames (direct `main_mc` children named after a HitVO id): [44, 45, 46, 54, 55, 56].

### Timeline
- Gameplay methods: bisha, damping, endAct, endBisha, finish, move, moveToTarget, slowDown
- Presentation-only methods: endShadow, shadow
- Explicit finish/removeSelf frames: [76]; implicit end (`Assister.renderAnimate`): frame 75
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 18, missing frames [], empty frames [1, 2, 3, 34, 35, 36, 76].

## Verification
- Fighter×assist×slot matrix: 130 cells, {'PASS': 130}
- Assist×stage matrix: 19 cells, {'PASS': 19}
- Rust tests: `tests/phase6b2_1_assists.rs` (cost, spawn, lifecycle, hit, snapshot, GGRS SyncTest d=2/4/6/8)
- Flash runtime comparison: Pending

## Partial (shared)
- hit_cooldown=6 / is_attacking gate: native re-hit throttle, original Assister.getCurrentHits has no gate
- assist ground contact uses playerBottom only; original GameLogic.isInAir also applies FloorVO platforms
- nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are main_mc frame scripts)
