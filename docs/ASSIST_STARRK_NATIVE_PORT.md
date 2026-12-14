# Assist `starrk` — Native Port (柯雅泰·史塔克)

Phase 6B-2.1. Source `fighter/fz/starrk.swf`, `main_mc` sprite 15, 100 frames.
Gameplay fingerprint `3a5f2e3137ff87ee7c4e1c14a04301c7ab9c83f1cfd1ca553077f197f4760e8c`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 20 | 2 | 4,0 | 500 | 0 | False |
| `atm2` | 50 | 6 | 8,-4 | 700 | 0 | False |
| `atm3` | 100 | 5 | 15,0 | 0 | 1 | False |

Hitbox frames (direct `main_mc` children named after a HitVO id): [38, 39, 40, 47, 48, 49, 78, 79, 80, 81, 82, 83, 84, 85].

### Timeline
- Gameplay methods: bisha, damping, endAct, endBisha, finish, move, moveToTarget, slowDown
- Presentation-only methods: endShadow, shadow
- Explicit finish/removeSelf frames: [100]; implicit end (`Assister.renderAnimate`): frame 99
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 49, missing frames [], empty frames [1, 31, 100].

## Verification
- Fighter×assist×slot matrix: 130 cells, {'PASS': 130}
- Assist×stage matrix: 19 cells, {'PASS': 19}
- Rust tests: `tests/phase6b2_1_assists.rs` (cost, spawn, lifecycle, hit, snapshot, GGRS SyncTest d=2/4/6/8)
- Flash runtime comparison: Pending

## Partial (shared)
- hit_cooldown=6 / is_attacking gate: native re-hit throttle, original Assister.getCurrentHits has no gate
- assist ground contact uses playerBottom only; original GameLogic.isInAir also applies FloorVO platforms
- nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are main_mc frame scripts)
