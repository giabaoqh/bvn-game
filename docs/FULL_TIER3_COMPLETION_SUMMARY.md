# BVN Native Online — Full Tier 3 Completion Summary (`35 / 35` Tier-3 Forms Native)

Completion milestone for **Phase 6A-4.3**: `100%` of the `35` Tier-3 action forms defined in [generated/catalog/tier3_dependency_plan.json](../generated/catalog/tier3_dependency_plan.json) are now converted, validated, and deterministic under GGRS rollback.

---

## 1. Roster & Mechanics Coverage (`43 / 65` Playable Variants Native)

- **Audited Forms Total**: `67` (`65` playable fighters + unused `minato` + internal `sasuke_susanoo::form_susanoo`).
- **Tier Breakdown**:
  - **Tier 1 (`1/1` Native)**: `ichigo_bankai`
  - **Tier 2 (`6/6` Native)**: `chad`, `deidara_old`, `ichigo_vizored`, `killerbee`, `naruto_fourTail`, `orochimaru`
  - **Tier 3 (`35/35` Native — Complete)**: `byakuya`, `deidara`, `gin`, `grimmjow`, `ichigo`, `ichigo_zero`, `ikkaku`, `kenshin`, `kenshin_slash`, `kimimaro`, `konan`, `lee_domen`, `madara`, `naruto_hermit`, `naruto_kurama`, `naruto_oneTail`, `neji`, `obito`, `obito_trueColors`, `ogihci`, `ogihci_bankai`, `pain`, `pain_old`, `renji`, `rukia`, `rukia_shikai`, `sakura`, `sasuke`, `sasuke_mantra`, `sasuke_susanoo_old`, `toushirou`, `toushirou_bankai`, `ulquiorra`, `ulquiorra_resurreccion`, `uryuu`
  - **Additional Converted Base Form (`1` Tier-4 Entry)**: `naruto` (`1` remaining Tier-4 edge flagged only on `hurtFly`; base combat & `doWanKai -> naruto_oneTail -> naruto_fourTail` active)
  - **Total Native Fighter Variants**: **`43`** (`43/43` valid via `validate_native_assets.py`) + **`2`** stages + **`2`** assists (`47` total native content bundles).
- **AS3 API Coverage (`46` Audited APIs)**:
  - **Supported**: **`29`** (`+setHitTarget` across both `FighterMcCtrler` and `FighterAttackerCtrler` including `*ckm` check probes)
  - **Partial**: **`2`** (`addAttacker`, `moveToTarget`)
  - **Unsupported (Tier 4)**: **`15`** (`getAttacker`, `setHurtAction`, `addHpPercent`, `loseHp`, `loseEnergy`, `speedUp`, `setAllAct`, `setCrossMap`, `setTargetDamping`, `setTargetVelocity`, `hurtFly`, `stopFollowTarget`, `main_mc_gotoAndStop`, plus `sandMc` entity)

---

## 2. Transformation Graph Progress (`13 / 19` Active `doWanKai` Edges)

Active playable `doWanKai` chains:
1. `ichigo -> ichigo_bankai -> ichigo_vizored` (`2` edges)
2. `naruto -> naruto_oneTail -> naruto_fourTail` (`2` edges)
3. `naruto_hermit -> naruto_kurama` (`1` edge)
4. `rukia -> rukia_shikai` (`1` edge)
5. `toushirou -> toushirou_bankai` (`1` edge)
6. `ichigo_zero -> ogihci -> ogihci_bankai` (`2` edges — chain completed by adding `ichigo_zero`)
7. `ulquiorra -> ulquiorra_resurreccion` (`1` edge)
8. `kenshin -> kenshin_slash` (`1` edge)
9. `sasuke -> sasuke_mantra` (`1` edge)
10. `obito -> obito_trueColors` (`1` edge)

Remaining `6` `doWanKai` edges depend on Tier-4 forms (`byakuya -> byakuya_bankai`, `uryuu -> uryuu_ginreigojiaku`, `lee -> lee_domen`, `kakashi -> kakashi_kamui`, `ichigo_vizored_half -> ichigo_vizored`, `sasuke_mantra -> sasuke_susanoo`). Unloaded Tier-4 targets remain cleanly reported as warnings without crashing local or online selection.
