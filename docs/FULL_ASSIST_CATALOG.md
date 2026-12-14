# Full Assist Catalog

Generated from `generated/catalog/assist_catalog.json` (pipeline 6B-2.1).
Source: `imported/assets/config/assist.xml`.

- Playable entries: 37 (native 14, convertible 0, blocked 23)
- Random selectors (not assists, kept out of the roster): `random`, `random_bleach`, `random_naruto`
- Unlinked fz SWFs (not in assist.xml, never selectable): `aizen.swf`, `harribel.swf`, `obito.swf`, `soifong.swf`, `stake.swf`, `yin.swf`

| order | id | status | frames | HitVO | blockers |
|---|---|---|---|---|---|
| 0 | `kon` | native | 102 | atm1 | - |
| 1 | `orihime` | blocked | 78 | - | api:checkHitOwner, conditional_runtime_branch |
| 2 | `yoruichi` | blocked | 20 | atm1 | api:getCtrler, api:moveOnce, api:speedUp |
| 3 | `uryuu` | native | 63 | atm1 | - |
| 4 | `kenpachi` | native | 104 | atm1 | - |
| 5 | `ichigo_hollow` | blocked | 97 | atm1, atm2, atm3 | api:gotoAndPlay |
| 6 | `yachiru` | blocked | 99 | atm1 | api:defenseUp, api:setDirectToTarget, api:setHitTarget |
| 7 | `starrk` | native | 100 | atm1, atm2, atm3 | - |
| 8 | `halibel` | native | 71 | atm1 | - |
| 9 | `grimmjow` | native | 118 | atm1, atm2, atm3 | - |
| 10 | `soifon` | blocked | 71 | atm1 | api:addAttacker |
| 11 | `nemu` | blocked | 101 | atm1, atm2 | api:gotoAndPlay, api:setDirectToTarget, api:setHitTarget |
| 12 | `ichigo_padipata` | native | 68 | atm1 | - |
| 13 | `yamamoto` | blocked | 76 | atm1 | api:checkHitOwner, conditional_runtime_branch |
| 14 | `gin` | native | 70 | atm1 | - |
| 15 | `rangiku` | blocked | 110 | atm1 | api:addAttacker |
| 16 | `byakuya` | blocked | 85 | atm1 | api:addAttacker, api:getCtrler, api:getTargetState, api:gotoAndPlay, api:set:judge, api:setHitTarget, conditional_runtime_branch |
| 17 | `ikkaku` | blocked | 105 | atm1, atm2, atm3, atm4 | api:justHit |
| 18 | `gaara` | blocked | 85 | atm1 | api:addAttacker, api:set:judge |
| 19 | `temari` | blocked | 160 | - | api:Fuuton, api:setCross, api:speedUp, conditional_runtime_branch |
| 20 | `ino` | native | 73 | atm1 | - |
| 21 | `tenten` | blocked | 118 | atm1, atm2 | api:fire |
| 22 | `itachi` | blocked | 108 | atm1, atm2 | api:addAttacker, api:getCtrler, api:getHitVO, api:getTargetSP, conditional_runtime_branch |
| 23 | `hinata` | native | 66 | atm1, atm2 | - |
| 24 | `tsunate` | blocked | 79 | atm1 | api:addHp |
| 25 | `tsuchikage` | blocked | 66 | atm1, atm2, atm3 | api:defenseUp |
| 26 | `minato` | blocked | 170 | atm1, atm3, atm5, atm2, atm4 | api:gotoAndPlay, api:justHit |
| 27 | `jiraiya` | native | 86 | atm1, atm2 | - |
| 28 | `suigetsu` | native | 76 | atm1, atm2 | - |
| 29 | `sai` | blocked | 71 | atm1 | api:addAttacker, api:speedUp |
| 30 | `madara` | blocked | 79 | atm1, atm2, atm3 | api:addAttacker |
| 31 | `kimimaro` | blocked | 126 | atm1 | api:setHitTarget |
| 32 | `shikamaru` | blocked | 150 | atm1 | api:addAttacker, api:setHitTarget |
| 33 | `obito_trueColors` | native | 76 | atm1 | - |
| 34 | `sakura` | blocked | 78 | atm1 | api:setHitTarget |
| 35 | `hiruko` | native | 81 | atm2, atm1 | - |
| 36 | `shishio` | blocked | 113 | atm1, atm2, atm3 | api:setHitTarget |

Blocker meaning: `api:<m>` = AssisiterCtrler/effect/owner API the native runtime does not implement;
`conditional_runtime_branch` = frame script branches on runtime state (not flattened);
`timeline:<m>` = unknown timeline call. See `docs/PHASE6B_2_2_PLAN.md`.
