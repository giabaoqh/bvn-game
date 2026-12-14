# Assist `ichigo_padipata` — Native Port (黑崎·一护 修行)

Phase 6B-2.1. Source `fighter/fz/ichigo_padipata.swf`, `main_mc` sprite 72, 68 frames.
Gameplay fingerprint `4579ba7aee9c4d7ab7c903a9cf7da61bf4bdab1ae9264b1510dda55d8097033c`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 75 | 5 | 5,0 | 0 | 1 | False |

Hitbox frames (direct `main_mc` children named after a HitVO id): [33, 34, 35, 36, 37, 38].

### Timeline
- Gameplay methods: bisha, endAct, endBisha, finish
- Presentation-only methods: shine
- Explicit finish/removeSelf frames: [68]; implicit end (`Assister.renderAnimate`): frame 67
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 12, missing frames [], empty frames [1].

## Verification
- Fighter×assist×slot matrix: 130 cells, {'PASS': 130}
- Assist×stage matrix: 19 cells, {'PASS': 19}
- Rust tests: `tests/phase6b2_1_assists.rs` (cost, spawn, lifecycle, hit, snapshot, GGRS SyncTest d=2/4/6/8)
- Flash runtime comparison: Pending

## Partial (shared)
- hit_cooldown=6 / is_attacking gate: native re-hit throttle, original Assister.getCurrentHits has no gate
- assist ground contact uses playerBottom only; original GameLogic.isInAir also applies FloorVO platforms
- nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are main_mc frame scripts)
