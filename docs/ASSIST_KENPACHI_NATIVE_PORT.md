# Assist `kenpachi` — Native Port (更木·剑八)

Phase 6B-2.1. Source `fighter/fz/kenpachi.swf`, `main_mc` sprite 11, 104 frames.
Gameplay fingerprint `879a45018e98d65abaff5e3c8dde890a56a9ce93444d47bc07afcffe7fad5d0e`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 150 | 5 | 15,0 | 0 | 1 | True |

Hitbox frames (direct `main_mc` children named after a HitVO id): [69, 70, 71, 72, 73, 74, 75, 76, 77].

### Timeline
- Gameplay methods: bisha, damping, endAct, endBisha, move
- Presentation-only methods: endShadow, shadow, shine
- Explicit finish/removeSelf frames: -; implicit end (`Assister.renderAnimate`): frame 103
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 32, missing frames [], empty frames [1].

## Verification
- Fighter×assist×slot matrix: 130 cells, {'PASS': 130}
- Assist×stage matrix: 19 cells, {'PASS': 19}
- Rust tests: `tests/phase6b2_1_assists.rs` (cost, spawn, lifecycle, hit, snapshot, GGRS SyncTest d=2/4/6/8)
- Flash runtime comparison: Pending

## Partial (shared)
- hit_cooldown=6 / is_attacking gate: native re-hit throttle, original Assister.getCurrentHits has no gate
- assist ground contact uses playerBottom only; original GameLogic.isInAir also applies FloorVO platforms
- nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are main_mc frame scripts)
