# Assist Batch 1 (Phase 6B-2.1)

12 assists promoted (14 native with `kon`, `uryuu`). Selection rule: every assist whose `main_mc` bytecode uses only methods with verified native semantics and has no runtime-dependent branch. No assist was promoted for count; the other 23 are blocked by real API calls (see `PHASE6B_2_2_PLAN.md`).

| Assist | Frames | HitVO (power) | Hitbox frames | Gameplay events (frame: call) | End |
|---|---|---|---|---|---|
| gin | 70 | atm1 (150) | 46–48 | bisha/endBisha only | implicit 69 (explicit `finish` at 70 is never reached) |
| grimmjow | 118 | atm1 (20), atm2 (5), atm3 (50) | 45–98 | 37 `move(10,0)` `damping(0.5,0)`; 41 `moveToTarget(-50,0,false)`; 45 `move(10,0)` `damping(1,0)` | implicit 117 |
| halibel | 71 | atm1 (150) | 42–46 | 35 `moveToTarget(50,null,true)`; 39 `move(-15,0)`; 42 `move(0,0)` `move(30,0)`; 47 `damping(1,0)` | implicit 70 |
| hinata | 66 | atm1 (20), atm2 (20) | 29–44 | 28 `move(8,0)` `damping(0.8,0)` | implicit 65 |
| hiruko | 81 | atm2 (20), atm1 (10) | 33–68 | bisha/endBisha only | implicit 80 |
| ichigo_padipata | 68 | atm1 (75) | 33–38 | bisha/endBisha only | implicit 67 |
| ino | 73 | atm1 (20) | 46–49 | bisha/endBisha only | implicit 72 |
| jiraiya | 86 | atm1 (50), atm2 (50) | 45–69 | 31 `move(10,0)`; 36 `moveToTarget(-150,0,false)` `move(10,0)` `damping(0.5,0)` | implicit 85 |
| kenpachi | 104 | atm1 (150) | 69–77 | 65 `move(10,0)` `damping(1,0)`; no `finish` call | implicit 103 |
| obito_trueColors | 76 | atm1 (100) | 47–49 | 39 `moveToTarget(30,-20,true)` `move(-1,-1)`; 46 `move(-5,-5)` `damping(0.1,0.1)` | implicit 75 |
| starrk | 100 | atm1 (20), atm2 (50), atm3 (100) | 38–85 | 31 `moveToTarget(50,0,true)`; 38/47 `move(10,0)` `damping(1,0)`; 56 `slowDown(0.5)` | implicit 99 |
| suigetsu | 76 | atm1 (20), atm2 (50) | 44–56 | 35 `moveToTarget(80,null,true)` `slowDown(0.5)`; 44/53 `move(10,0)` `damping(1,0)` | implicit 75 |

Full HitVO fields, sound cues and fingerprints: `docs/ASSIST_<ID>_NATIVE_PORT.md`, `generated/reports/assist_<id>_parity_report.json`.

## Semantics added for this batch
- `moveToTarget(x, y, setDirect)`: `null` axis is skipped (`param != null`), re-face only when `setDirect` is true (AS3 default true).
- `slowDown(s)`: `EffectCtrl.slowDown(1.5, s*1000)` → native global slow motion, rate 384 (1.5×256), duration `s*1000` ms.
- Implicit end at `totalFrames - 1` (`Assister.renderAnimate`) — affects `gin` (never reaches its frame-70 `finish`) and `kenpachi` (no `finish` call).

## Evidence sources
`tools/assist_abc.py` bytecode decode of each `main_mc` class; `Assister.as`, `AssisiterCtrler.as`, `FighterEffectCtrl.as`, `EffectCtrl.as`. `obito_trueColors` and `suigetsu` cannot be decompiled by FFDec; their data comes from bytecode only (golden test `tools/test_phase6b2_1.py`).
