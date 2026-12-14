# Assist `hinata` — Native Port (日向·雏田)

Phase 6B-2.1. Source `fighter/fz/hinata.swf`, `main_mc` sprite 107, 66 frames.
Gameplay fingerprint `9cda0fd188e605eb8723eceb862f1d7a10fb81ad6f464a761cdcda4fde44c899`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 20 | 4 | 5,0 | 1000 | 0 | False |
| `atm2` | 20 | 5 | 5,0 | 1000 | 0 | True |

Hitbox frames (direct `main_mc` children named after a HitVO id): [29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44].

### Timeline
- Gameplay methods: bisha, damping, endAct, endBisha, finish, move
- Presentation-only methods: endShadow, shadow, shine
- Explicit finish/removeSelf frames: [66]; implicit end (`Assister.renderAnimate`): frame 65
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 17, missing frames [], empty frames [1, 2, 3, 66].

## Verification
- Fighter×assist×slot matrix: 130 cells, {'PASS': 130}
- Assist×stage matrix: 19 cells, {'PASS': 19}
- Rust tests: `tests/phase6b2_1_assists.rs` (cost, spawn, lifecycle, hit, snapshot, GGRS SyncTest d=2/4/6/8)
- Flash runtime comparison: Pending

## Partial (shared)
- hit_cooldown=6 / is_attacking gate: native re-hit throttle, original Assister.getCurrentHits has no gate
- assist ground contact uses playerBottom only; original GameLogic.isInAir also applies FloorVO platforms
- nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are main_mc frame scripts)
