# BVN Native Online — Transformation Graph Specification

Deterministic audit of all in-match form transitions across BVN 3.5 (`19` `doWanKai` DAG edges + `2` reversible `main_mc.gotoAndStop` stance-swap edges), stored in `generated/catalog/transformation_graph.json`.

---

## 1. Two Distinct Transformation Mechanisms in Original AS3

1. **One-Way Awakening (`FighterCtrler.doWanKai(param1:int = 0)`)**:
   - Defined in [FighterCtrler.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/fighter/ctrler/FighterCtrler.as): if `param1 == 0`, advances `_fighter.mc.nextFrame()` (`current startFrame + 1`, `main_mc` frame `startFrame + 2`); otherwise calls `_fighter.mc.gotoAndStop(param1)` (`target_start_frame = param1 - 1`).
   - Acyclic across all `14` SWFs (`19` directed edges, **0 cycles**).
   - Native support: `CharacterRegistry` validates cycles and tracks `TransformationDef`; `MatchSimState` switches `variant_index` + load-order-invariant `variant_id_hash` deterministically with `initMc->idle` cleanup, `"万解W"`/`"万解S"` input routing (`FighterKeyCtrl.as:179-192`), and closure fingerprinting (`MATCH_STATE_VERSION = 10`). **All `19 / 19` (`100%`) `doWanKai` edges now have both source and target bundles converted**, completed by **2 new edges in Phase 6A-5.2 (`kakashi -> kakashi_kamui` and `uryuu -> uryuu_ginreigojiaku`)**.
2. **Reversible Stance / Avatar Toggle (`parent.gotoAndStop(k)` in `sasuke_susanoo.swf`)**:
   - `sasuke_susanoo` (`main_mc` frame `2`, `佐助_2`) calls `parent.gotoAndStop(3)` inside special clips (`frame 598`, `frame 634`, `frame 681`, `frame 1038`) to enter `须作能乎_40` (`sasuke_susanoo::form_susanoo`, `main_mc` frame `3`, sprite `807`), which is **not listed as a separate entry in `fighter.xml`** and calls `parent.gotoAndStop(2)` to revert to Sasuke while tracking Susanoo overload energy (`addEnergy(-20)` / `getEnergyOverload()`).
   - **Native Support (Phase 6A-5.3)**: Implemented via `InternalStanceDef` + `internal_stances.json` and `TypedAnimationEvent::SwitchInternalStance` (`MATCH_STATE_VERSION = 11`), switching `FighterSimState::active_stance_frame` in-place while preserving position, HP, Qi, energy, and fighter slot identity. Both internal edges (`2 / 2`) are now native alongside all `19 / 19` `doWanKai` DAG edges (`21 / 21` total edges).

---

## 2. Complete Edge Table (`21` Edges)

```mermaid
flowchart LR
  ichigo["ichigo (1)"] -->|"doWanKai(0)"| ichigo_bankai["ichigo_bankai (2)"]
  ichigo -->|"doWanKai(4)"| ichigo_vizored_half["ichigo_vizored_half (3)"]
  ichigo_bankai -->|"doWanKai(5)"| ichigo_vizored["ichigo_vizored (4)"]
  ichigo_vizored_half -->|"doWanKai(0)"| ichigo_vizored
  naruto["naruto (1)"] -->|"doWanKai(0)"| naruto_oneTail["naruto_oneTail (2)"]
  naruto_oneTail -->|"doWanKai(0)"| naruto_fourTail["naruto_fourTail (3)"]
  ichigo_zero["ichigo_zero (1)"] -->|"doWanKai(0)"| ogihci["ogihci (2)"]
  ogihci -->|"doWanKai(0)"| ogihci_bankai["ogihci_bankai (3)"]
  sasuke_susanoo["sasuke_susanoo (f2)"] <-->|"parent.gotoAndStop(3/2)"| form_susanoo["form_susanoo (f3)"]
```

| Source ID | Target ID | SWF | Mechanism | Param | Native Supported |
| --- | --- | --- | --- | ---: | --- |
| `byakuya` | `byakuya_bankai` | `fighter/byakuya.swf` | `doWanKai` | `0` | **Yes (Phase 6A-5.1)** |
| `ichigo` | `ichigo_bankai` | `fighter/ichigo.swf` | `doWanKai` | `0` | **Yes** |
| `ichigo` | `ichigo_vizored_half` | `fighter/ichigo.swf` | `doWanKai` | `4` | **Yes (Phase 6A-5.1, `万解S`)** |
| `ichigo_bankai` | `ichigo_vizored` | `fighter/ichigo.swf` | `doWanKai` | `5` | **Yes** |
| `ichigo_vizored_half` | `ichigo_vizored` | `fighter/ichigo.swf` | `doWanKai` | `0` | **Yes (Phase 6A-5.1)** |
| `ichigo_zero` | `ogihci` | `fighter/ichigo_zero.swf` | `doWanKai` | `0` | **Yes (Phase 6A-4.3)** |
| `ogihci` | `ogihci_bankai` | `fighter/ichigo_zero.swf` | `doWanKai` | `0` | **Yes (Phase 6A-4.2)** |
| `kakashi` | `kakashi_kamui` | `fighter/kakashi.swf` | `doWanKai` | `0` | **Yes (Phase 6A-5.2)** |
| `kenshin` | `kenshin_slash` | `fighter/kenshin.swf` | `doWanKai` | `0` | **Yes (Phase 6A-4.2)** |
| `lee` | `lee_domen` | `fighter/lee.swf` | `doWanKai` | `0` | **Yes (Phase 6A-5.1)** |
| `naruto` | `naruto_oneTail` | `fighter/naruto.swf` | `doWanKai` | `0` | **Yes** |
| `naruto_oneTail` | `naruto_fourTail` | `fighter/naruto.swf` | `doWanKai` | `0` | **Yes (Phase 6A-3)** |
| `naruto_hermit` | `naruto_kurama` | `fighter/naruto_hermit.swf` | `doWanKai` | `0` | **Yes (Phase 6A-4.1)** |
| `obito` | `obito_trueColors` | `fighter/obito.swf` | `doWanKai` | `0` | **Yes (Phase 6A-4.3)** |
| `rukia` | `rukia_shikai` | `fighter/rukia.swf` | `doWanKai` | `0` | **Yes (Phase 6A-4.2)** |
| `sasuke` | `sasuke_mantra` | `fighter/sasuke.swf` | `doWanKai` | `0` | **Yes (Phase 6A-4.2)** |
| `toushirou` | `toushirou_bankai` | `fighter/toushirou.swf` | `doWanKai` | `0` | **Yes (Phase 6A-4.2)** |
| `ulquiorra` | `ulquiorra_resurreccion` | `fighter/ulquiorra.swf` | `doWanKai` | `0` | **Yes (Phase 6A-4.2)** |
| `uryuu` | `uryuu_ginreigojiaku` | `fighter/uryuu.swf` | `doWanKai` | `0` | **Yes (Phase 6A-5.2)** |
| `sasuke_susanoo` | `sasuke_susanoo::form_susanoo` | `fighter/sasuke_susanoo.swf` | `main_mc_gotoAndStop(3)` | `3` | **Yes (Phase 6A-5.3, internal stance)** |
| `sasuke_susanoo::form_susanoo` | `sasuke_susanoo` | `fighter/sasuke_susanoo.swf` | `main_mc_gotoAndStop(2)` | `2` | **Yes (Phase 6A-5.3, internal stance)** |

---

## 3. UI Selection Mapping (`select.xml` `moreFighter` Groups)

Notice `select.xml` exposes additional selectable variants under `moreFighter="..."` even when no in-match `doWanKai` connects them:
- Legacy `[旧版]` selectable sub-variants: `deidara -> deidara_old`, `gaara -> gaara_old`, `itachi -> itachi_old`, `pain -> pain_old`, `sasuke_susanoo -> sasuke_susanoo_old`.
- Direct awakening shortcuts in `select.xml`: `ichigo -> [ichigo_bankai, ichigo_vizored_half, ichigo_vizored]`, `ichigo_bankai -> [ichigo_vizored]`, `naruto -> [naruto_oneTail, naruto_fourTail]`, `naruto_oneTail -> [naruto_fourTail]`, `ichigo_zero -> [ogihci, ogihci_bankai]`, `ogihci -> [ogihci_bankai]`, etc.
- Native `AppState::CharacterSelection` ([src/app_state.rs](file:///home/giabaoqh/Projects/bvn-native/src/app_state.rs), [src/ui/menus.rs](file:///home/giabaoqh/Projects/bvn-native/src/ui/menus.rs)) classifies all **`64`** converted playable variants authentically via `select.xml` (`RosterSelectRole`), with scrollable selection grid and `doWanKai` + `internal_stances` dependency closure checks; **`19 / 19` (`100%`)** `doWanKai` edges and **`2 / 2` (`100%`)** internal stance edges (`21 / 21` total) are complete end-to-end.
