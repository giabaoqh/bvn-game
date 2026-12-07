# BVN Native Online — Phase 6A-4.2 Audit (`27` Remaining Tier-3 Forms, `moveTarget`, `getAction()`, & `*ckm`)

Audit of the `27` remaining Tier-3 forms from `generated/catalog/tier3_dependency_plan.json`, SWF ABC bytecode scans across all `48` SWFs, and honest SWF structural investigations before Batch 2 conversion.

---

## 1. Selected Clean 6-Pair Batch (`12` New Variants)

After re-auditing `tier3_dependency_plan.json`, `transformation_graph.json`, `select.xml`, and `salect.xml`, Phase 6A-4.2 converts **`6` clean `doWanKai` pairs (`12` variants)** completing base->evolved chains:
1. `rukia` (`RootGrid`, spr `686`) -> `rukia_shikai` (`DualListed`, spr `917`) — confirmed `rukia_shikai` (`rev=True`) decoy warnings were obfuscated dead branches (`0` unsupported APIs).
2. `toushirou` (`RootGrid`, spr `522`) -> `toushirou_bankai` (`DualListed`, spr `670`).
3. `ogihci` (`DualListed`, spr `680`) -> `ogihci_bankai` (`SubmenuOnly`, spr `557`) inside `ichigo_zero.swf` (completing `ichigo_zero`'s playable pair; zero cross-contamination with `ichigo`).
4. `ulquiorra` (`RootGrid`, spr `303`) -> `ulquiorra_resurreccion` (`SubmenuOnly`, spr `367`).
5. `kenshin` (`RootGrid`, spr `845`) -> `kenshin_slash` (`SubmenuOnly`, spr `1191`) — verified `setBishaAIR("kzbs4", 0)` zero-Qi air special works deterministically.
6. `sasuke` (`RootGrid`, spr `2`) -> `sasuke_mantra` (`DualListed`, spr `823`) — added `"sasuke_mantra" => Some("sasuke")` submenu mapping in [src/config/mod.rs](../src/config/mod.rs).

### Deferred / Status-Updated Forms
- `gin`: uses `moveTarget` (now `Supported`), queued for Phase 6A-4.3 standalone T3 batch (disjoint from Phase 6A-4.2 pairs).
- Remaining `15` Tier-3 forms (`kakashi`, `kakashi_kamui`, `obito`, `obito_trueColors`, `mayuri`, `aizen`, `byakuya`, `renji_bankai` check/pairings, `itachi`, `neji`, `lee`, `gaara`, `oriHime`/variants, etc.) stay in Phase 6A-4.3 / 6B without jumping into Tier-4 (`minato`, `sasuke_susanoo::form_susanoo`).

---

## 2. AS3 ABC Scan Findings Across `48` SWFs

- **`moveTarget` (`16` forms)**: Found in `gin`, `ogihci`, `kenshin`, `kenshin_slash`, `sasuke_mantra`, `pain`, `pain_old`, `sasuke_susanoo_old`, `obito`, `obito_trueColors`, plus Tier-4 forms. Now **`Supported`** (`28` Supported / `3` Partial / `15` Unsupported).
- **`getAction().<slot> = ...` (`8` forms)**: Fixed Loop `#1` in [tools/extract_animations.py](../tools/extract_animations.py) so `mc_ctrler.getAction()` is no longer emitted as a spurious unsupported event alongside `mc_ctrler.setActionSlot`, eliminating `4` false unsupported events on `sasuke`, `1` on `naruto`, and `2` on `naruto_oneTail`.
- **Nested KV Attacker Params**: Fixed `_try_reconstruct_kv_object` in `tools/extract_animations.py` for nested KV literals (`sasuke_mantra` `超必杀@729`).
- **Attacker SWF Investigations (Honest Preservation)**:
  - `orochimaru::zzz1` / `snake`: dangling SWF `characterId="590"/"246"` missing from `orochimaru.swf` dictionary -> genuinely empty hitbox shapes (`PARTIAL`).
  - `deidara::su`: `addAttacker("su", {"applyG":false})` without `"atm"` suffix -> `FighterHitModel.getHitVOByDisplayName("su")` returns `null` in AS3 (non-colliding visual puff; `PARTIAL` preserved).
- **`*ckm` Sensor Probes**: Audited `obito` (`sbs0ckm`, frames `620..668`, `Rect(-17,-49,38,71)`) & `obito_trueColors` (`bs0ckm`, frames `776..805`) against `FighterMC.getCheckHitRect`; added `FrameCollision::check_rects` (`check_hit_target_sensor`) without treating `*ckm` as damaging hitboxes.
