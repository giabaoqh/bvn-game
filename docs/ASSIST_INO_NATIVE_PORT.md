# Assist `ino` — Native Port (山中·井野)

Phase 6B-2.1. Source `fighter/fz/ino.swf`, `main_mc` sprite 68, 73 frames.
Gameplay fingerprint `9c55fffa2de09798de4024e2de8e62493e081fe0b1b7c98a6667ec281c372b75`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 20 | 5 | 0,0 | 2000 | 0 | False |

Hitbox frames (direct `main_mc` children named after a HitVO id): [46, 47, 48, 49].

### Timeline
- Gameplay methods: bisha, endAct, endBisha, finish
- Presentation-only methods: endShadow, shadow, shine
- Explicit finish/removeSelf frames: [73]; implicit end (`Assister.renderAnimate`): frame 72
- Unsupported constructs: 0

## Conversion
Atlas pages 7, unique sprites 37, missing frames [], empty frames [1].

## Verification
- Fighter×assist×slot matrix: 130 cells, {'PASS': 130}
- Assist×stage matrix: 19 cells, {'PASS': 19}
- Rust tests: `tests/phase6b2_1_assists.rs` (cost, spawn, lifecycle, hit, snapshot, GGRS SyncTest d=2/4/6/8)
- Flash runtime comparison: Pending

## Partial (shared)
- hit_cooldown=6 / is_attacking gate: native re-hit throttle, original Assister.getCurrentHits has no gate
- assist ground contact uses playerBottom only; original GameLogic.isInAir also applies FloorVO platforms
- nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are main_mc frame scripts)
