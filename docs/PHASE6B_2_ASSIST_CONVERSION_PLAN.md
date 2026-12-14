# Phase 6B-2 Plan — Full Assist Conversion (`2 -> 37` Native Assists)

> **Status (Phase 6B-2.1 done)**: `14 / 37` native. Steps 1–4 below are implemented for batch 1; remaining `23` assists are split into 6B-2.2a/b/c in [PHASE6B_2_2_PLAN.md](PHASE6B_2_2_PLAN.md). Method counts in §2 came from a string scan; the 6B-2.1 bytecode reader (`tools/assist_abc.py`) supersedes them — see [FULL_ASSIST_CATALOG.md](FULL_ASSIST_CATALOG.md).

Prepared by auditing all `37` entries in `imported/assets/config/assist.xml`, [generated/catalog/character_catalog.json](file:///home/giabaoqh/Projects/bvn-native/generated/catalog/character_catalog.json), and every `.swf` under `imported/assets/fighter/fz/` via [tools/generate_assist_plan.py](file:///home/giabaoqh/Projects/bvn-native/tools/generate_assist_plan.py) -> [generated/catalog/assist_dependency_plan.json](file:///home/giabaoqh/Projects/bvn-native/generated/catalog/assist_dependency_plan.json). Zero new assists were converted in Phase 6B-1.

## 1. Inventory

- **Original Playable Assists (`assist.xml`)**: `37` (`2` currently native: `kon`, `uryuu`; `35` pending Phase 6B-2).
- **Verified SWF Sources**: All `37 / 37` `.swf` files exist under `imported/assets/fighter/fz/`.
- **Selectors**: UI `AssistSelection` keeps `Random (All / Bleach / Naruto)` and `None` options cleanly separated from `playable` assist bundles.

## 2. AS3 `AssisterCtrler` API Frequency Across All `37` SWFs

From direct ABC bytecode scan (`main_mc` across `37` SWFs):
- Core lifecycle (`33–36` SWFs): `finish` (36), `defineAction` (35), `defineActions` (35), `bisha` (35), `endBisha` (35), `endAct` (33), `endShadow` (21), `addFrameScript` (19).
- Movement & damping: `damping` (17), `dash` (5), `move` / `moveToTarget` / `followTarget` (verify per-SWF in `AssisterCtrler.as`).
- Owner, buff & attacker queries: `getOwner` (12), `addAttacker` (8), `getBuffCtrl` (7), `attackUp` (3), `getCtrler` (3), `addHp` (2), `defenseUp` (2), `checkHitOwner` (2), `getTarget` (2), `getAttacker` (1), `getHitVO` (1), `getMcCtrl` (1).

## 3. Execution Sequence for Phase 6B-2

1. Audit `AssisterCtrler.as` + remaining `fz/*.swf` scripts to verify exact argument semantics for `getBuffCtrl`, `addHp`, `attackUp`/`defenseUp`, `checkHitOwner`, `dash`, `addAttacker`, and `getTarget` when invoked by assists.
2. Extend `tools/extract_assists.py` for catalog-driven incremental conversion across all `35` pending assists (atomic staging, 2x `--force` SHA-256 bit-identical reproducibility).
3. Wire any newly needed deterministic assist actions into `AssistEntityState` (`src/simulation/mod.rs`), preserving rollback snapshot completeness and `fzqi` costs.
4. Run per-assist deterministic smoke + GGRS `SyncTest` (`2, 4, 6, 8`) + `validate_native_assets.py --check-completeness` (`37/37` assists).
5. Defer interactive `moreFighter` Character Selection tray redesign strictly to Phase 6B-3 (after `37/37` assists pass).
