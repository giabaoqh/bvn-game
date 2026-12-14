# Assist `hiruko` — Native Port (蝎)

Phase 6B-2.1. Source `fighter/fz/hiruko.swf`, `main_mc` sprite 58, 81 frames.
Gameplay fingerprint `e1091237efbe2f33500620cd9d17d4516836f9a7fbd20a7dc25879be8a092607`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm2` | 20 | 7 | 1,0 | 500 | 0 | False |
| `atm1` | 10 | 4 | 1,0 | 600 | 0 | False |

Hitbox frames (direct `main_mc` children named after a HitVO id): [33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68].

### Timeline
- Gameplay methods: bisha, endAct, endBisha, finish
- Presentation-only methods: shine
- Explicit finish/removeSelf frames: [81]; implicit end (`Assister.renderAnimate`): frame 80
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 17, missing frames [], empty frames [1].

## Verification
- Fighter×assist×slot matrix: 130 cells, {'PASS': 130}
- Assist×stage matrix: 19 cells, {'PASS': 19}
- Rust tests: `tests/phase6b2_1_assists.rs` (cost, spawn, lifecycle, hit, snapshot, GGRS SyncTest d=2/4/6/8)
- Flash runtime comparison: Pending

## Partial (shared)
- hit_cooldown=6 / is_attacking gate: native re-hit throttle, original Assister.getCurrentHits has no gate
- assist ground contact uses playerBottom only; original GameLogic.isInAir also applies FloorVO platforms
- nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are main_mc frame scripts)
