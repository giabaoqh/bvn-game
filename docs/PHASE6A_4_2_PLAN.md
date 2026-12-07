# BVN Native Online — Phase 6A-4.2 Continuation Plan

Scoped execution blueprint built on `generated/catalog/tier3_dependency_plan.json` for converting the remaining **`27`** Tier-3 playable forms without breaking determinism or `0`-cost constraints.

---

## 1. Target Scope (`27` Remaining Tier-3 Forms)

| Batch Bucket | Count | Variants | Pre-Conversion Requirements |
| --- | ---: | :--- | :--- |
| **`phase6a4_1_unblocked_candidate`** | **16** | `gin`, `kenshin_slash`, `kimimaro`, `konan`, `lee_domen`, `madara`, `neji`, `ogihci_bankai`, `pain`, `pain_old`, `rukia_shikai`, `sakura`, `sasuke_mantra`, `sasuke_susanoo_old`, `toushirou_bankai`, `ulquiorra_resurreccion` | FFDec export + script review; implement `moveTarget` tracking controller for `gin` (plus verify `clip_depth` masks on `ogihci_bankai`/`kenshin_slash` rasterized via FFDec PNG sprites). |
| **`phase6a4_2_transform_pair_candidate`** | **9** | `byakuya`, `ichigo_zero`, `kenshin`, `ogihci`, `rukia`, `sasuke`, `toushirou`, `ulquiorra`, `uryuu` | Pair base fighters cleanly with already-exported/target transformations (`byakuya_bankai`/`uryuu_ginreigojiaku` cross-tier Tier-4 edges stay surfaced as explicit missing-target warnings until Phase 6D). |
| **`phase6a4_2_animation_review`** | **2** | `obito`, `obito_trueColors` | Extend extractor & sim probes for `*ckm` check markers (`kakashi_kamui`, `obito`, `obito_trueColors`). |

---

## 2. Parallel UI & Pipeline Work (Phase 6B+)

- **Interactive `CharacterSelection` `moreFighter` Tray & Pagination**:
  - Native roster stands at `16` variants (`12` root/dual tiles). As Phase 6A-4.2 adds the remaining `27` Tier-3 forms (`16` -> `43` variants), `src/ui/menus.rs` needs paginated grid rows / interactive `moreFighter` sub-panel selection so `1280×720` does not clip root cards.
- **Unfinished `Partial` Mechanics (`3`)**:
  - Complete general `addAttacker` handle tracking (`getAttacker`), `*ckm` non-damaging probe rects (`setHitTarget`), and remaining `moveToTarget` / `moveTarget` edge cases prior to Tier-4 counters (`setHurtAction`).
