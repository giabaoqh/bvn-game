# Assist `halibel` — Native Port (蒂雅·赫丽贝尔)

Phase 6B-2.1. Source `fighter/fz/halibel.swf`, `main_mc` sprite 61, 71 frames.
Gameplay fingerprint `a803f4326d08d94415392c987bf2f3c63ccf6415220218f4f28294be176f311c`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 150 | 5 | 10,0 | 500 | 1 | False |

Hitbox frames (direct `main_mc` children named after a HitVO id): [42, 43, 44, 45, 46].

### Timeline
- Gameplay methods: bisha, damping, endAct, endBisha, finish, move, moveToTarget
- Presentation-only methods: dash, endShadow, shadow, shine
- Explicit finish/removeSelf frames: [71]; implicit end (`Assister.renderAnimate`): frame 70
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 17, missing frames [], empty frames [1, 35].

## Verification
- Fighter×assist×slot matrix: 130 cells, {'PASS': 130}
- Assist×stage matrix: 19 cells, {'PASS': 19}
- Rust tests: `tests/phase6b2_1_assists.rs` (cost, spawn, lifecycle, hit, snapshot, GGRS SyncTest d=2/4/6/8)
- Flash runtime comparison: Pending

## Partial (shared)
- hit_cooldown=6 / is_attacking gate: native re-hit throttle, original Assister.getCurrentHits has no gate
- assist ground contact uses playerBottom only; original GameLogic.isInAir also applies FloorVO platforms
- nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are main_mc frame scripts)
