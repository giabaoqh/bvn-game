# BVN Native Online — Phase 6A-4.3 Audit (Discrepancy Resolution & 15 Remaining Tier-3 Forms)

Audit of Phase 6A-4.2 technical discrepancies, full ActionScript 3 decompilation across the `15` remaining Tier-3 forms from `generated/catalog/tier3_dependency_plan.json`, and structural parity fixes prior to final Tier-3 conversion (`28 -> 43` variants).

---

## 1. Phase 6A-4.2 Discrepancy Resolutions

1. **API Catalog Count (`45 -> 46` Entries in `MECHANIC_SPECS`)**:
   - In Phase 6A-4.1, [tools/audit_character_mechanics.py](../tools/audit_character_mechanics.py) tracked `45` API keys (`27` Supported / `3` Partial / `15` Unsupported).
   - In Phase 6A-4.2, bytecode/AST re-audits across `48` SWFs identified `moveTarget` (`MoveTargetParamVO`) across `16` forms, so `"moveTarget"` was added as the **46th** key (`28` Supported / `3` Partial / `15` Unsupported). The sum changed cleanly (`45 -> 46`) due to adding `"moveTarget"` rather than mutating existing entries.
   - In Phase 6A-4.3, `"setHitTarget"` (both `FighterMcCtrler` and `FighterAttackerCtrler`) is promoted from `Partial` -> `Supported`, giving **`29` Supported / `2` Partial / `15` Unsupported** (`46` total).
2. **Rollback Snapshot Byte Count (`1744` vs `1896` Bytes)**:
   - Both `--perf-profile` and `--synctest`/`--rollback-test` compute `snapshot_bytes_est` in [src/netcode/session.rs](../src/netcode/session.rs) (`std::mem::size_of::<RollbackSnapshot>() + projectiles.len() * size_of::<SkillEntityState>() + assists.len() * size_of::<AssistEntityState>()`).
   - `std::mem::size_of::<RollbackSnapshot>()` is fixed at **`1744` bytes** (`1200f` inside `--perf-profile` had `projectiles.len() == 0` -> `1744`).
   - At `1800f` in `--synctest`/`--rollback-test`, `projectiles.len() == 1` (`std::mem::size_of::<SkillEntityState>() == 152` bytes in `v7`), giving `1744 + 152 = 1896` bytes.
3. **Process Memory Growth (`VmRSS`) vs Constant File Descriptors (`fds`)**:
   - Constant file descriptor counts (`fds: 21 -> 21` / `4 -> 4`) prove zero open-file/socket handle leaks, but do **not** by themselves rule out heap retention.
   - In Release `--perf-profile` (`43` variants), `rss_start_kib = 36,964–37,136 KiB` rises to `rss_after_assets_kib = 82,720–82,952 KiB` after eager character loading (`~45 MiB` working set across `43` bundles & manifests) and `rss_end_kib = 218,668–218,980 KiB` after the Bevy UI ECS soak + `3600f` canonical replay + 3-match `Noise_XX` soak (`entities_baseline = 101 -> entities_after_cycle = 102`).
4. **`orochimaru` (`zzz1`/`snake`) and `deidara` (`su`) Partial Attacker Status**:
   - Verified in `generated/characters/orochimaru/projectiles.json` (`zzz1`/`snake` reference dangling SWF symbols) and `generated/characters/deidara/projectiles.json` (`su` lacks any `*atm` shape so AS3 `getHitVOByDisplayName` returns `null`).
   - Both remain transparently flagged `"Partial (empty SWF hitbox: ...)"` in [src/app_state.rs](../src/app_state.rs) (`build_character_slots`) without fabricating missing SWF hitboxes, and remain selectable cleanly on `RootGrid`.
   - The same honest SWF structure check in Phase 6A-4.3 applies to **`konan`** (`zh2mc`, `aabb`, `sbsmc` have `named_clips = []` in `konan.swf`) and **`pain`** (`zh20` has `named_clips = []` in `pain.swf`).

---

## 2. Re-Audit of All `15` Remaining Tier-3 Forms

| Character ID | Batch | `select.xml` Role | SWF / Sprite ID | `transforms_to` | Key Probes / Attackers / Edge Cases |
|---|---|---|---|---|---|
| `gin` | 3A | `RootGrid` | `fighter/gin.swf` (`171`) | `—` | `moveTarget` (`followmc:"zh10"`, `speed.x=28`) + conditional `justHit` |
| `kimimaro` | 3A | `RootGrid` | `fighter/kimimaro.swf` (`692`) | `—` | `setHitTarget` (`tzatm -> 跳招4`, `kj10atm -> 砍技12`), attackers `gutou`, `huanshu` |
| `konan` | 3A | `RootGrid` | `fighter/konan.swf` (`474`) | `—` | Attackers `zh2mc`, `aabb`, `bsmc` (`bsatm`), `sbsmc` (`3` visual-only empty SWF hitbox) |
| `madara` | 3A | `RootGrid` | `fighter/madara.swf` (`252`) | `—` | `targetInRange`, `justHitToPlay("sbs","上必杀2",false)` (`85 MB` due to Susanoo sheets) |
| `neji` | 3A | `RootGrid` | `fighter/neji.swf` (`552`) | `—` | `justHitToPlay("cbs","超必杀1",false,false)` |
| `sakura` | 3A | `RootGrid` | `fighter/sakura.swf` (`421`) | `—` | `setHitTarget` (`bs10atm -> 必杀2`, `cbs0atm -> 超必杀1`), attacker `stone` |
| `lee_domen` | 3B | `SubmenuOnly` (`lee`) | `fighter/lee.swf` (`1154`, `startFrame=2`) | `—` | No `doWanKai`; `setHitTarget("tz0atm","跳招3")`, `targetInRange`, `justHitToPlay` |
| `pain` | 3B | `RootGrid` | `fighter/pain.swf` (`198`) | `—` | **Attacker-level `setHitTarget`**: `zh2` (`zh20atm -> hit`), `zh3` (`zh30atm -> hit`); `9` attackers |
| `pain_old` | 3B | `LegacyOldVariant` (`pain`) | `fighter/pain_old.swf` (`630`) | `—` | `setHitTarget("bs0atm","必杀2")`, `moveTarget`, attackers `man1`, `jiachong` |
| `sasuke_susanoo_old` | 3B | `LegacyOldVariant` (`sasuke_susanoo`) | `fighter/sasuke_susanoo_old.swf` (`250`) | `—` | `select.xml:32` under `sasuke_susanoo`; `setHitTarget("kj10atm","砍技11")`, `moveTarget`, `tianzhao` |
| `byakuya` | 3C | `RootGrid` | `fighter/byakuya.swf` (`482`) | `byakuya_bankai` `[T4]` | `getTargetSP().actionState == 21`, attackers `liuzhang`, `shijie` |
| `ichigo_zero` | 3C | `RootGrid` | `fighter/ichigo_zero.swf` (`197`) | `ogihci` (`-> ogihci_bankai`) | `setHitTarget("kj10atm","砍技12")`, `doWanKai` unlocks 2-stage evolution chain |
| `uryuu` | 3C | `RootGrid` | `fighter/uryuu.swf` (`294`) | `uryuu_ginreigojiaku` `[T4]` | `addAttacker("jian", {y: {moveToTarget: true, offset: -500}, applyG: true})` |
| `obito` | 3D | `RootGrid` | `fighter/obito.swf` (`301`) | `obito_trueColors` | `*ckm` probe `sbs0ckm -> 上必杀2`, `kj20atm -> 砍技21`, `move_mc` obfuscation, `sw == true` dead branch |
| `obito_trueColors` | 3D | `DualListed` (`obito`) | `fighter/obito.swf` (`12`, `startFrame=2`) | `—` | `*ckm` probe `bs0ckm -> 必杀2`, `addAttacker("kj2mc", {("x"):...})`, `2070x731` wide frame |

---

## 3. Code & Pipeline Fixes Uncovered During Audit

1. **Attacker-Level `setHitTarget` (`pain::zh2`, `pain::zh3`)**: Added `"setHitTarget"` to `ATTACKER_METHODS` in [tools/extract_animations.py](../tools/extract_animations.py), added `check_rects_by_frame` on `AttackerDef` ([src/assets.rs](../src/assets.rs)), and implemented `FighterAttackerCtrler::renderCheckTargetHit()` in [src/simulation/mod.rs](../src/simulation/mod.rs) without letting sensor-only `*atm` boxes lacking `SkillDef` deal premature damage.
2. **Obfuscated AS3 Recovery (`tools/extract_animations.py`)**:
   - Stripped paren-wrapped JSON keys (`{("x"): ...}` -> `{"x": ...}`) so `obito_trueColors::kj2mc` `moveToTarget` parses cleanly.
   - Recovered FFDec stack-artifact `"move_mc".moveTarget(null)` (`obito` frame `441`).
   - Added `getTargetSP().actionState <op> <int>` parsing (`byakuya` frame `310` -> `target_state_cmp`).
   - Filtered unreachable dead branch `if (sw == true)` (`obito` frame `1073`, where `sw` is `undefined` in `obito.swf`).
3. **`select.xml` Hierarchy Parity ([src/config/mod.rs](../src/config/mod.rs))**:
   - Fixed `select_xml_submenu_parent("sasuke_susanoo_old")` to `Some("sasuke_susanoo")` (`select.xml:32`).
   - Classified `obito_trueColors` as `RosterSelectRole::DualListed` (`select.xml:69` & `select.xml:136`).
4. **Oversized Single Frame Atlas Support ([tools/build_atlas.py](../tools/build_atlas.py))**:
   - Expanded `pack_sprites_shelf()` page allocation up to `4096` px ONLY when an individual trimmed sprite exceeds `2048` px (`obito_trueColors` trimmed `2070x731` frame), keeping all existing `<= 2048` sheets byte-identical.
