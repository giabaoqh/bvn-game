# Assist `obito_trueColors` — Native Port (宇智波·带土 真面目)

Phase 6B-2.1. Source `fighter/fz/obito_trueColors.swf`, `main_mc` sprite 93, 76 frames.
Gameplay fingerprint `608e16f38c182aee5bf2e66ef645d33b6ba1caaeff2b9a43f9a632fbff9de9dd`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 100 | 7 | 5,5 | 700 | 0 | False |

Hitbox frames (direct `main_mc` children named after a HitVO id): [47, 48, 49].

### Timeline
- Gameplay methods: bisha, damping, endAct, endBisha, finish, move, moveToTarget
- Presentation-only methods: shine
- Explicit finish/removeSelf frames: [76]; implicit end (`Assister.renderAnimate`): frame 75
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 17, missing frames [], empty frames [1, 2, 3, 36, 37, 38, 39, 76].

## Verification
- Fighter×assist×slot matrix: 130 cells, {'PASS': 130}
- Assist×stage matrix: 19 cells, {'PASS': 19}
- Rust tests: `tests/phase6b2_1_assists.rs` (cost, spawn, lifecycle, hit, snapshot, GGRS SyncTest d=2/4/6/8)
- Flash runtime comparison: Pending

## Partial (shared)
- hit_cooldown=6 / is_attacking gate: native re-hit throttle, original Assister.getCurrentHits has no gate
- assist ground contact uses playerBottom only; original GameLogic.isInAir also applies FloorVO platforms
- nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are main_mc frame scripts)
