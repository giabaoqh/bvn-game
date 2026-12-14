# Phase 6B-2.1 Audit — Assists

## 1. Catalog (`imported/assets/config/assist.xml`)
- 40 entries = **37 playable** + **3 random selectors** (`random`, `random_bleach`, `random_naruto`).
- 43 SWFs under `imported/assets/fighter/fz/`: 37 linked + **6 unlinked** (`aizen`, `harribel`, `obito`, `soifong`, `stake`, `yin`). Unlinked SWFs are never selectable.
- All 37 linked SWFs exist; every one has a `main_mc` class located through `SymbolClass`.
- Full table: [FULL_ASSIST_CATALOG.md](FULL_ASSIST_CATALOG.md), machine-readable `generated/catalog/assist_catalog.json`.

## 2. Analysis method
- FFDec could not decompile `obito_trueColors` and `suigetsu`, and the old regex parsers missed assist-only calls (for example gin's `defineAction`). Replaced by `tools/assist_abc.py`, a bounded symbolic AVM2 reader (no AS3 execution, `MAX_STEPS=50000`, `MAX_STACK=256`).
- Obfuscator decoy branches are folded with JS semantics. Branches on runtime state are reported as `unsupported_conditional` and block the assist; they are never flattened.
- Calls are classified against the AS3 sources: gameplay (`AssisiterCtrler`, `FighterEffectCtrl.bisha/endBisha/slowDown`, owner `attackUp`), presentation (`shine`, `shadow`, `endShadow`, `dash`, `walk`) or blocker.

## 3. Existing assists
`kon` and `uryuu` rebuilt with the new pipeline are bit-identical to the 6A bundles (`assist.json`, `atlas.json`, `atlas_0.png`, `conversion_report.json`). Their timelines did not change.

## 4. Semantic findings against the original (fixed in v13)
| Finding | Evidence | Old native | v13 |
|---|---|---|---|
| Activation is level-triggered | `FighterKeyCtrl.specailSkill` → `GameInputer.special(type, 0)` | just-pressed only | held or just-pressed |
| Allowed while guarding | `FighterEventCtrl.addAssister`: actionState 0 or 20 | Idle, Walking | + Defending |
| Implicit end | `Assister.renderAnimate`: `currentFrame == totalFrames-1` → `finish(true)` | ran past last frame | removed at `totalFrames-1` |
| `moveToTarget` facing | `AssisiterCtrler.moveToTarget(x, y, setDirect=true)` | always re-faced | re-face only if `setDirect` |
| `slowDown` | `FighterEffectCtrl.slowDown(s)` → `EffectCtrl.slowDown(1.5, s*1000)` | not supported | global slow motion |
| `fzqi` on new round | `GameState.resetFight` resets HP, position, direction only | reset to max | kept |
| Unknown hitbox id | `findHitArea` only names with a HitVO | fell back to first HitVO | rejected at load |

## 5. SyncTest hash discrepancy (`0x7e39dff817d025c9` vs `0xdebbfb0e6b0f8edd`)
`run_cli_synctest` used `stage_reg.stages.first()`. In 6A-5.4 the registry held `desert` and `shuangji`. 6B-1 added 17 stages and ordered the registry by `map.xml`, so the first stage became `xianshi`. Both phases converged across d = 2/4/6/8, so this was a scenario change, not a determinism regression. Old hashes cannot be recomputed (no Git history; v13 mixes the version into the hash). Fix: the scenario now pins `xianshi` by id. v13 hash `0x8b593ca8eaf15e70`. Details: [ASSIST_ROLLBACK_VERIFICATION.md](ASSIST_ROLLBACK_VERIFICATION.md).

## 6. Other findings
- The LAN/Internet handshake fingerprint mixes assist ids only, not assist gameplay fingerprints (pre-existing). Documented in `KNOWN_ISSUES.md` §4b, not fixed in this phase.
- Every assist atlas was uploaded at `MatchLoading` (82 MiB for 14 assists). Fixed: only the selected ones are loaded.
- `generated/catalog/character_catalog.json` was stale (`native_implemented_assists: 2`). Regenerated with `tools/audit_character_roster.py --strict`; the only changes are the 12 assist statuses and that count.
