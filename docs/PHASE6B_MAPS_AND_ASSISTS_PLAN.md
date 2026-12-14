# Phase 6B Implementation Plan — Full Maps, Full Assists & Submenu Tray UI

> **Status**: 6B-1 stages `19 / 19` done. 6B-2.1 assists `14 / 37` done ([PHASE6B_2_1_COMPLETION_REPORT.md](PHASE6B_2_1_COMPLETION_REPORT.md)); 6B-2.2 (`23` assists) planned in [PHASE6B_2_2_PLAN.md](PHASE6B_2_2_PLAN.md). The inventory in §1 is the pre-6B snapshot.

Following **Phase 6A-5.4** completion (`65 / 65` playable fighters converted & deterministic-verified, `MATCH_STATE_VERSION = 12`, `PIPELINE_VERSION = "6A-5.4"`), **Phase 6B** focuses on full stage & assist asset coverage plus remaining character selection tray interaction:

---

## 1. Current Stage & Assist Inventory (From `validate_native_assets.py --check-completeness`)

- **Playable Stages (`2 / 19` validated + `random`)**:
  - **Native (`2`)**: `desert`, `shuangji`.
  - **Missing Bundles (`17`)**: `jianchang`, `jingyantin`, `liuhunjie`, `louding`, `mountain`, `muyecun`, `neixin`, `pubu`, `senlin`, `shihunjietongdao`, `snow`, `wenquan`, `woods`, `wuyingcun`, `xianshi`, `yuzhibocun`, `zoulang`.
- **Playable Assists (`2 / 37` validated + `3` Random)**:
  - **Native (`2`)**: `kon`, `uryuu`.
  - **Missing Bundles (`35`)**: `byakuya`, `gaara`, `gin`, `grimmjow`, `halibel`, `hinata`, `hiruko`, `ichigo_hollow`, `ichigo_padipata`, `ikkaku`, `ino`, `itachi`, `jiraiya`, `kenpachi`, `kimimaro`, `madara`, `minato`, `nemu`, `obito_trueColors`, `orihime`, `rangiku`, `sai`, `sakura`, `shikamaru`, `shishio`, `soifon`, `starrk`, `suigetsu`, `temari`, `tenten`, `tsuchikage`, `tsunate`, `yachiru`, `yamamoto`, `yoruichi`.
  - Unlinked `fz/*.swf` assist files stay outside playable selection unless mapped in `assist.xml`.

---

## 2. Phase 6B-1: Full Maps (`17` Stages -> `19 / 19`)

1. **Original `map.xml` & SWF Reverse-Engineering**:
   - Inspect camera bounds (`width`, `height`), `playerBottom`, `p1`/`p2` spawn coordinates, parallax background layers (`map/bg`), and multi-tier `FloorVO` geometry (`x_from`, `x_to`, `y`) for all `17` remaining stages.
2. **Batch Extraction, Atlas Packing & Validation**:
   - Reuse `tools/extract_stages.py`, `tools/build_atlas.py`, and `validate_stage_dir` (`71 -> 88` validated assets) with SHA-256 bit-identity across two `--force` runs.
3. **Simulation & Network Determinism Tests**:
   - Verify wall clamp, platform drop (`down + jump`), landing (`touch_floor`), assist/attacker stage clamping, deterministic stage `Random` selection, and `StageRegistry` compatibility fingerprint tampering across all `19` stages (`SyncTestSession` `2, 4, 6, 8`).

---

## 3. Phase 6B-2: Full Assists (`35` Assists -> `37 / 37`)

1. **Original `assist.xml` & `AssisterCtrler.as` Audit**:
   - Audit all `35` remaining assists for AS3 API usage (`moveToTarget`, `followTarget`, `fire`, `addAttacker`, `setTouchFloor`, `gotoAndPlay`, healing/buff/freeze, `justHit`), preserving honest `Partial` disclosures if any assist SWF lacks hitbox shapes.
2. **Batch Assist Conversion & Simulation Wiring**:
   - Reuse `tools/extract_assists.py` and `AssistEntityState` (`src/simulation/mod.rs`), expanding typed assist actions only for verified `AssisterCtrler` APIs found across the `35` scripts.
3. **Rollback, Snapshot & Compatibility Gates**:
   - Test P1 and P2 assist activation, `fzqi` clamp/consume, cleanup at round reset & KO, and GGRS `SyncTest` across activation/hit/removal frames for every converted assist.

---

## 4. Phase 6B-3: Interactive `moreFighter` Submenu Tray & Selection UI

- Extend `CharacterSelection` (`src/ui/menus.rs` & `src/app_state.rs`) so pressing `more` / selecting a base hero opens an interactive submenu tray exposing its `SubmenuOnly` / `LegacyOldVariant` children (`select.xml` hierarchy) without regressing keyboard navigation, P1/P2 cursor independence, or `Random` filters (`minato` and `sasuke_susanoo::form_susanoo` remain strictly excluded).
- Update Stage & Assist selection grids (`StageSelection`, `AssistSelection`) to scroll/paginate cleanly across `19` stages and `37` assists.

---

## 5. Acceptance Gates Before Moving Beyond Phase 6B

- `validate_native_assets.py --check-completeness`: `65/65` characters, `19/19` stages, `37/37` assists, `0` schema errors.
- Full `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test -j 1`, Python `unittest`, Release `--synctest 2,4,6,8`, and dual-process UDP LAN / `Noise_XX` P2P verification exercising new stages & assists.
- Interactive Wayland/Niri UI check, physical 2-machine LAN, real 2-network Internet P2P, Windows `x86_64` MSVC build, and Flash runtime comparison remain explicitly tracked as Phase 6D/6E acceptance gates.
