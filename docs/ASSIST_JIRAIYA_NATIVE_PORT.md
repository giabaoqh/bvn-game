# Assist `jiraiya` — Native Port (自来也)

Phase 6B-2.1. Source `fighter/fz/jiraiya.swf`, `main_mc` sprite 99, 86 frames.
Gameplay fingerprint `8b0cfacc2b441523697a43f35e04b96b56e00c22a3a22d2e1a56a7eb0e1353f6`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 50 | 4 | 3,0 | 800 | 0 | False |
| `atm2` | 50 | 5 | 15,0 | 0 | 1 | False |

Hitbox frames (direct `main_mc` children named after a HitVO id): [45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 67, 68, 69].

### Timeline
- Gameplay methods: bisha, damping, endAct, endBisha, finish, move, moveToTarget
- Presentation-only methods: dash, endShadow, shadow, shine
- Explicit finish/removeSelf frames: [86]; implicit end (`Assister.renderAnimate`): frame 85
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 30, missing frames [], empty frames [1, 34, 35, 36].

## Verification
- Fighter×assist×slot matrix: 130 cells, {'PASS': 130}
- Assist×stage matrix: 19 cells, {'PASS': 19}
- Rust tests: `tests/phase6b2_1_assists.rs` (cost, spawn, lifecycle, hit, snapshot, GGRS SyncTest d=2/4/6/8)
- Flash runtime comparison: Pending

## Partial (shared)
- hit_cooldown=6 / is_attacking gate: native re-hit throttle, original Assister.getCurrentHits has no gate
- assist ground contact uses playerBottom only; original GameLogic.isInAir also applies FloorVO platforms
- nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are main_mc frame scripts)
