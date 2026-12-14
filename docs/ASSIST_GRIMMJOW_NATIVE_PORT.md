# Assist `grimmjow` — Native Port (葛力姆乔·贾卡杰克)

Phase 6B-2.1. Source `fighter/fz/grimmjow.swf`, `main_mc` sprite 82, 118 frames.
Gameplay fingerprint `f90840465e25dd4e167957ada254b0efc84532a09e111f43650ccd0985b5ec5c`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 20 | 2 | 3,0 | 500 | 0 | False |
| `atm2` | 5 | 1 | 0,0 | 500 | 0 | False |
| `atm3` | 50 | 6 | 5,0 | 0 | 1 | False |

Hitbox frames (direct `main_mc` children named after a HitVO id): [45, 46, 50, 51, 52, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 96, 97, 98].

### Timeline
- Gameplay methods: bisha, damping, endAct, endBisha, finish, move, moveToTarget
- Presentation-only methods: endShadow, shadow, shine
- Explicit finish/removeSelf frames: [118]; implicit end (`Assister.renderAnimate`): frame 117
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 16, missing frames [], empty frames [1, 2, 3, 4, 5, 6, 7, 8, 41].

## Verification
- Fighter×assist×slot matrix: 130 cells, {'PASS': 130}
- Assist×stage matrix: 19 cells, {'PASS': 19}
- Rust tests: `tests/phase6b2_1_assists.rs` (cost, spawn, lifecycle, hit, snapshot, GGRS SyncTest d=2/4/6/8)
- Flash runtime comparison: Pending

## Partial (shared)
- hit_cooldown=6 / is_attacking gate: native re-hit throttle, original Assister.getCurrentHits has no gate
- assist ground contact uses playerBottom only; original GameLogic.isInAir also applies FloorVO platforms
- nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are main_mc frame scripts)
