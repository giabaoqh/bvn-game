# Phase 6B-2.2 Plan — Remaining 23 Assists

Status: **6B-2.2a COMPLETE (`14 -> 24 / 37` native assists)**; `6B-2.2b` (`7`) & `6B-2.2c` (`6`) pending (`13` blocked). Source: `generated/catalog/assist_dependency_plan.json` (`tools/generate_assist_plan.py`, `recommended_batch`). Every blocker below is a bytecode call or branch found by `tools/assist_abc.py`; none is guessed.

## 6B-2.2a — COMPLETE (`10` Converted -> Native, [ASSIST_BATCH_2A.md](ASSIST_BATCH_2A.md))
| Assist | Blockers |
|---|---|
| ichigo_hollow | `gotoAndPlay` |
| yachiru | `defenseUp`, `setDirectToTarget`, `setHitTarget` |
| nemu | `gotoAndPlay`, `setDirectToTarget`, `setHitTarget` |
| ikkaku | `justHit` |
| tsunate | `addHp` |
| tsuchikage | `defenseUp` |
| minato | `gotoAndPlay`, `justHit` |
| kimimaro | `setHitTarget` |
| sakura | `setHitTarget` |
| shishio | `setHitTarget` |

Work: `gotoAndPlay(frame)` jump in `AssistEntityState`; `setHitTarget` / `setDirectToTarget`; `justHit` as a frame-script predicate (needs per-activation hit memory in state); `addHp`, `defenseUp` via the owner buff system. Port the per-target hit tracking first, then drop the native `hit_cooldown` gate.

## 6B-2.2b — child attackers and projectiles (7)
| Assist | Blockers |
|---|---|
| soifon | `addAttacker` |
| rangiku | `addAttacker` |
| gaara | `addAttacker`, `set:judge` |
| tenten | `fire` |
| sai | `addAttacker`, `speedUp` |
| madara | `addAttacker` |
| shikamaru | `addAttacker`, `setHitTarget` |

Work: assist-owned `AttackerState` using the existing fighter attacker system (ownership = assist owner, removal when the assist ends follows `AssisiterCtrler.addAttacker` semantics), child clip export from the assist SWF.

## 6B-2.2c — runtime conditionals and other APIs (6)
| Assist | Blockers |
|---|---|
| orihime | `checkHitOwner`, runtime branch |
| yamamoto | `checkHitOwner`, runtime branch |
| byakuya | `addAttacker`, `getCtrler`, `getTargetState`, `gotoAndPlay`, `set:judge`, `setHitTarget`, runtime branch |
| temari | `Fuuton`, `setCross`, `speedUp`, runtime branch |
| itachi | `addAttacker`, `getCtrler`, `getHitVO`, `getTargetSP`, runtime branch |
| yoruichi | `getCtrler`, `moveOnce`, `speedUp` |

Work: conditional AST in `assist.json` (no flattening), evaluated by the simulation with integer state queries; these depend on 2.2a and 2.2b.

## Gates per batch
Same as 6B-2.1: bytecode evidence, staging/promote, 2× SHA-256 reproducibility, per-assist tests, fighter×assist and assist×stage matrices, SyncTest d=2/4/6/8, fixture version bump only if simulation semantics change.
