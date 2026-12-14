# Assist `gin` — Native Port (市丸·银)

Phase 6B-2.1. Source `fighter/fz/gin.swf`, `main_mc` sprite 82, 70 frames.
Gameplay fingerprint `fbbdcd5c1580a1306feefcb5726970f793ef6cbbff2971427e21f22deb631522`.

## Evidence
All data comes from the `main_mc` class bytecode (`tools/assist_abc.py`). No value is inferred from images.

### defineAction HitVO
| id | power | hitType | hitx,hity | hurtTime | hurtType | isBreakDef |
|---|---|---|---|---|---|---|
| `atm1` | 150 | 5 | 10,0 | 0 | 1 | True |

Hitbox frames (direct `main_mc` children named after a HitVO id): [46, 47, 48].

### Timeline
- Gameplay methods: bisha, endAct, endBisha, finish
- Presentation-only methods: shine
- Explicit finish/removeSelf frames: [70]; implicit end (`Assister.renderAnimate`): frame 69
- Unsupported constructs: 0

## Conversion
Atlas pages 1, unique sprites 14, missing frames [], empty frames [1].

## Verification
- Fighter×assist×slot matrix: 130 cells, {'PASS': 130}
- Assist×stage matrix: 19 cells, {'PASS': 19}
- Rust tests: `tests/phase6b2_1_assists.rs` (cost, spawn, lifecycle, hit, snapshot, GGRS SyncTest d=2/4/6/8)
- Flash runtime comparison: Pending

## Partial (shared)
- hit_cooldown=6 / is_attacking gate: native re-hit throttle, original Assister.getCurrentHits has no gate
- assist ground contact uses playerBottom only; original GameLogic.isInAir also applies FloorVO platforms
- nested child-clip timing inside atlas frames is a presentation approximation (gameplay events are main_mc frame scripts)
