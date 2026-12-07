# BVN Native Online — Native Character Parity Baseline (`55` Variants)

Honest ActionScript-to-Rust parity ledger covering all `50` variants through Phase 6A-5.1 plus the **`5` Tier-4 Batch-2 forms (`55` native variants total, `13/25` Tier-4 forms implemented, `19/19` `doWanKai` edges complete)** and `naruto::hurtFly` parity fix in Phase 6A-5.2 (`kakashi`, `kakashi_kamui`, `karin`, `uryuu_ginreigojiaku`, `yoruichi`):
- Tier 1/2 (`7`): `ikkaku` (`290`), `chad` (`111`), `deidara_old` (`14`), `ichigo_vizored` (`993`), `killerbee` (`543`), `naruto_fourTail` (`1877`), `orochimaru` (`463`)
- Tier 3 Complete (`35`): `byakuya` (`482`), `deidara` (`209`), `gin` (`171`), `grimmjow` (`553`), `ichigo` (`1541`), `ichigo_bankai` (`499`), `ichigo_zero` (`197`), `kenshin` (`845`), `kenshin_slash` (`1191`), `kimimaro` (`692`), `konan` (`474`), `lee_domen` (`1154`), `madara` (`252`), `naruto_hermit` (`526`), `naruto_kurama` (`775`), `naruto_oneTail` (`1065`), `neji` (`552`), `obito` (`301`), `obito_trueColors` (`12`), `ogihci` (`680`), `ogihci_bankai` (`557`), `pain` (`198`), `pain_old` (`630`), `renji` (`229`), `rukia` (`686`), `rukia_shikai` (`917`), `sakura` (`421`), `sasuke` (`2`), `sasuke_mantra` (`823`), `sasuke_susanoo_old` (`250`), `toushirou` (`522`), `toushirou_bankai` (`670`), `ulquiorra` (`303`), `ulquiorra_resurreccion` (`367`), `uryuu` (`294`)
- Tier 4 Batch 1 + Batch 2 + Pilot (`13`): `naruto` (`1732`), `aizen` (`634`), `byakuya_bankai` (`78`), `ichigo_vizored_half` (`1682`), `itachi_old` (`234`), `kenpachi` (`128`), `lee` (`501`), `orihime` (`563`), `kakashi` (`1131`), `kakashi_kamui` (`659`), `karin` (`201`), `uryuu_ginreigojiaku` (`81`), `yoruichi` (`533`)

---

## 1. Verified Parity Resolutions & Honest SWF Disclosures

| Area | Original AS3 Behavior | Current Native Behavior (`src/`) | Affected Variants |
| --- | --- | --- | --- |
| **`setSkill1` / `setSkill2` & `setAllAct`** | Unlocks `砍技1`/`2` or bulk cancel windows | **Resolved (`6A-2` / `6A-5.2`)**: `CancelWindows::{skill1, skill2}` + `SetAllAct` + stack-split `setActionSlot` | All variants incl. `karin`, `yoruichi` |
| **`slowDown`, `speedUp` & `movePercent`** | `GameCtrl.slow` dilation & `speedUp(rate, secs)` + inverse formula `1.6 + 13.5/speed` | **Resolved (`6A-2` / `6A-5.2`)**: deterministic `60 Hz` timers (`slow_down_ticks`, `speed_buff_ticks`) & speed scaling | All heavy/Bisha variants & `yoruichi` |
| **`justHit`, `justHitToPlay`, `getTargetState`, `targetInRange`** | State/range/hit predicates inside AS3 timelines | **Resolved (`6A-2` / `6A-4.1`)**: AST conditions (`MAX_CONDITION_EVAL_DEPTH = 16`) & Q24.8 predicates | All Tier-3 & Tier-4 variants |
| **Counters, Catch/Grab, HP/Qi/Energy Resources** | `setHurtAction` (`16`), `allowCatch` (`hitType=11`), `addHpPercent`, `loseHp`, `loseEnergy`, `addTargetQi`, `transferTargetQiToSelf`, `defineAction`, `energy` | **Resolved (`6A-5.1` / `6A-5.2`)**: generic counter/grab state machines, `FighterHpCmp`/`TargetQiCmp`/`FighterEnergyCmp`, `DefineHitVo` | Tier-4 Batch 1 + `uryuu_ginreigojiaku`, `yoruichi` |
| **Generic `getAttacker`, Lifecycle & `HurtFly` + Target Physics** | `getAttacker(name)`, `stop`/`gotoAndPlay`/`gotoAndStop`/`setCrossMap`/`stopFollowTarget`/`removeSelf`, `setTargetVelocity`/`Damping`, `hurtFly` (`actionState=22`), `TargetIsInAir` | **Resolved (`6A-5.2`)**: `HasAttacker`/`BindAttackerAlias`/`AttackerControl`, `SkillEntityState` lifecycle, `HurtFly` floor detachment, world-space velocity/damping | `naruto` (`hurtFly`), `kakashi`, `karin`, `uryuu_ginreigojiaku` |
| **All `doWanKai` Transformation Targets** | `19` `doWanKai` DAG chains across roster | **100% Complete (`19/19` native in Phase 6A-5.2)**: added `kakashi -> kakashi_kamui` & `uryuu -> uryuu_ginreigojiaku` | Full `65`-playable transformation DAG |
| **Honest SWF Attacker Dictionary Gaps** | Dangling/empty SWF `*atm` symbols inside original `.swf` assets | Visual lifecycles preserved deterministically with `hitboxes_by_frame = {}` (`Partial`, zero fabricated shapes) | `orochimaru` (`zzz1/snake`), `deidara` (`su`), `konan` (`zh2mc/aabb/sbsmc`), `pain` (`zh20`), `kakashi_kamui` (`wei/xg1`), `uryuu_ginreigojiaku` (`sumc/wimc2`) |

---

## 2. Preserved Netcode Invariants

- Phase 6A-5.2 bumped `MATCH_STATE_VERSION` from `9` to **`10`** for `getAttacker` (`HasAttacker`, `BindAttackerAlias`, `AttackerControl`), advanced `SkillEntityState` lifecycle (`playing`, `allow_cross_x`, `allow_cross_bottom`), `SetTargetVelocity`/`SetTargetDamping`, `HurtFly` (`as3_action_state = 22` + upward `vy_fp < 0` floor detachment), `SetAllAct`, `SpeedUp`, `AddTargetQi`/`TransferTargetQiToSelf`, `DefineHitVo`, `MoveOnceScaledVar`, `TargetIsInAir`, `FighterEnergyCmp`/`AddEnergy`, and `55` native variants (`19/19` `doWanKai` complete).
- Historical `v3`..`v9` fixtures (`bvn_3600f_replay_fixture{,_v4,_v5,_v6,_v7,_v8,_v9}.json`) remain untouched on disk and reject cleanly against `v10`; [tests/fixtures/bvn_3600f_replay_fixture_v10.json](../tests/fixtures/bvn_3600f_replay_fixture_v10.json) locks the canonical `v10` baseline (`0x2e4c33e3fab5bc70` / `0x307b27174cbc678490e95ef6cc7b0276`).
