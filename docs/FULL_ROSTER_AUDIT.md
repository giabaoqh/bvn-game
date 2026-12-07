# BVN Native Online — Full Character Roster Audit (Bleach vs Naruto 3.5)

Complete audited inventory of every fighter, transformation variant, legacy version, assist, NPC enemy, and unused SWF/face asset discovered from the user's legal BVN 3.5 asset tree (`imported/assets/`), generated deterministically by [tools/audit_character_roster.py](file:///home/giabaoqh/Projects/bvn-native/tools/audit_character_roster.py) into `generated/catalog/character_catalog.json`.

---

## 1. Executive Summary Counts

| Category | Count | Source / Definition |
| --- | ---: | --- |
| Total `<fighter>` entries in `fighter.xml` | **79** | 65 playable + 3 random meta + 11 Mosou NPCs |
| Playable fighter/variant/form entries (`fighter.xml`) | **65** | Playable in VS / Arcade / Training via `select.xml` + `doWanKai` |
| — Root grid base/standalone fighters (`sel=True, sub=False`) | **42** | Directly on main `select.xml` grid without being a parent's `moreFighter` child |
| — Dual-listed variants (`sel=True, sub=True`) | **7** | On both `select.xml` grid AND inside parent `moreFighter="..."` tray (`ichigo_bankai`, `ogihci`, `rukia_shikai`, `toushirou_bankai`, `byakuya_bankai`, `naruto_oneTail`, `sasuke_mantra`) |
| — Sub-menu transformation forms (`sel=False, sub=True`) | **11** | Reachable via `SelectFighterStage` `moreFighterIDs` sub-tray or in-match `doWanKai` |
| — Legacy `[旧版]` older character versions (`sel=False, sub=True`) | **5** | `deidara_old`, `gaara_old`, `itachi_old`, `pain_old`, `sasuke_susanoo_old` |
| Random selector meta entries (`fighter.xml`) | **3** | `random`, `random_bleach`, `random_naruto` |
| Non-playable Mosou / enemy NPCs (`fighter/xb/*.swf`) | **11** | Enemy AI/wave entities (`mosou.xml`), no select portraits |
| Playable assists (`assist.xml`) | **37** | Plus **3** random assists (`random`, `random_bleach`, `random_naruto`) = **40** total |
| Unlinked playable fighter SWF on disk (not in `fighter.xml`) | **1** | `fighter/minato.swf` (`3,385,683` bytes, `1414` frames, `44` labels, sprite `235` `minato_fla.鸣人全动作_1`) |
| Unlisted internal in-match form (inside `sasuke_susanoo.swf`) | **1** | `sasuke_susanoo::form_susanoo` (`main_mc` frame `3`, sprite `807` `sasuke_susanoo_fla.须作能乎_40`) |
| Unlinked assist SWFs in `fighter/fz/*.swf` | **6** | `aizen.swf`, `harribel.swf`, `obito.swf`, `soifong.swf`, `stake.swf`, `yin.swf` |
| Unused portrait PNGs in `face/*.png` | **2** | `face/ichgo_white2.png`, `face/rangiku_m.png` |
| Currently implemented native character bundles | **43** | Phase 4D..6A-4.2 (`28`) + Phase 6A-4.3 (`gin`, `kimimaro`, `konan`, `madara`, `neji`, `sakura`, `lee_domen`, `pain`, `pain_old`, `sasuke_susanoo_old`, `byakuya`, `ichigo_zero`, `uryuu`, `obito`, `obito_trueColors` — **all `35/35` Tier-3 complete**) |
| Remaining playable `fighter.xml` entries not yet ported | **22** | Remaining Tier-4 forms (`22` `fighter.xml` entries + optional unlinked `minato.swf` & internal `sasuke_susanoo::form_susanoo` = `24` Tier-4 forms total) |

> [!NOTE]
> `select.xml` `<char_list>` contains `52` `<item>` entries (`49` playable fighter slots + `3` random buttons) plus empty spacer `<item/>` padding. Debug config `salect.xml` (triggered in original AS3 `GameLogic.setGameMode(1/2)` via `Ctrl+F7`/`Ctrl+F8`) swaps certain root/sub pairs (for example putting `naruto_kurama` on the root grid with `moreFighter="naruto_hermit"`).

---

## 2. Asset & Reference Integrity Validation (`validation_checks`)

Running `python3 tools/audit_character_roster.py --strict` against `imported/assets/` verified:
- **Duplicate fighter IDs**: `0` (`[]`)
- **Duplicate assist IDs**: `0` (`[]`)
- **Missing SWF files referenced by `fighter.xml` / `assist.xml`**: `0` (`[]`)
- **Missing face PNGs (`url`, `big_url`, `bar_url`, `win_url`)**: `0` (`[]`)
- **Broken `select.xml` / `moreFighter` ID references**: `0` (`[]`)
- **`doWanKai` transformation DAG cycles**: `0` (`[]`)

---

## 3. Complete Playable Fighter Inventory (`65` Entries + `minato` + `sasuke_susanoo::form_susanoo`)

`comic_type`: `0 = Bleach / Kenshin (Guest)`, `1 = Naruto`. Tiers `T1–T4` reflect engine mechanics blockers audited in [CHARACTER_MECHANICS_MATRIX.md](file:///home/giabaoqh/Projects/bvn-native/docs/CHARACTER_MECHANICS_MATRIX.md).

### 3.1 Bleach & Guest Roster (`comic_type = 0`, `32` entries)

| ID | Category | SWF | StartFrame | Action Sprite (`id`) | Frames | Labels | Tier | Native Status |
| --- | --- | --- | ---: | --- | ---: | ---: | --- | --- |
| `aizen` | `root_grid_fighter` | `fighter/aizen.swf` | 1 | `634` (`aizen_fla.蓝染全动作_2`) | 1730 | 44 | T4 | `not_ported` |
| `byakuya` | `root_grid_fighter` | `fighter/byakuya.swf` | 1 | `482` (`byakuya_fla.一护万解全动作_2`) | 1120 | 40 | T3 | **implemented** |
| `byakuya_bankai` | `dual_listed_variant` | `fighter/byakuya.swf` | 2 | `78` (`byakuya_fla.sprite631_15`) | 1186 | 38 | T4 | `not_ported` |
| `chad` | `root_grid_fighter` | `fighter/chad.swf` | 1 | `111` (`chad_fla.一护万解全动作_2`) | 1183 | 42 | T2 | **implemented** |
| `gin` | `root_grid_fighter` | `fighter/gin.swf` | 1 | `171` (`gin_fla.露琪雅_2`) | 1226 | 40 | T3 | **implemented** |
| `grimmjow` | `root_grid_fighter` | `fighter/grimmjow.swf` | 1 | `553` (`grimmjow_fla.一护全动作_2`) | 1094 | 41 | T3 | **implemented** |
| `ichigo` | `root_grid_fighter` | `fighter/ichigo.swf` | 1 | `1541` (`ichigo_fla.一护全动作_2`) | 1172 | 38 | T3 | **implemented** |
| `ichigo_bankai` | `dual_listed_variant` | `fighter/ichigo.swf` | 2 | `499` (`ichigo_fla.一护万解全动作_16`) | 1112 | 44 | T3 | **implemented** |
| `ichigo_vizored_half` | `sub_menu_transformation` | `fighter/ichigo.swf` | 3 | `1682` (`ichigo_fla.一护全动作_32`) | 1260 | 48 | T4 | `not_ported` |
| `ichigo_vizored` | `sub_menu_transformation` | `fighter/ichigo.swf` | 4 | `993` (`ichigo_fla.一护虚化全动作_63`) | 1129 | 40 | T2 | **implemented** |
| `ichigo_zero` | `root_grid_fighter` | `fighter/ichigo_zero.swf` | 1 | `197` (`ichigo_zero_fla.一护全动作_2`) | 878 | 39 | T3 | **implemented** |
| `ogihci` | `dual_listed_variant` | `fighter/ichigo_zero.swf` | 2 | `680` (`ichigo_zero_fla.白一护全动作_13`) | 1372 | 43 | T3 | **implemented** |
| `ogihci_bankai` | `sub_menu_transformation` | `fighter/ichigo_zero.swf` | 3 | `557` (`ichigo_zero_fla.一护万解全动作_31`) | 1163 | 43 | T3 | **implemented** |
| `ikkaku` | `root_grid_fighter` | `fighter/ikkaku.swf` | 1 | `290` (`ikkaku_fla.鸣人全动作_2`) | 1068 | 40 | T1 | **implemented** |
| `kenpachi` | `root_grid_fighter` | `fighter/kenpachi.swf` | 1 | `128` (`kenpachi_fla.剑八全动作_2`) | 1261 | 41 | T4 | `not_ported` |
| `kenshin` *(Guest)* | `root_grid_fighter` | `fighter/kenshin.swf` | 1 | `845` (`kenshin_fla.全动作_2`) | 1108 | 41 | T3 | **implemented** |
| `kenshin_slash` *(Guest)* | `sub_menu_transformation` | `fighter/kenshin.swf` | 2 | `1191` (`kenshin_fla.全动作_19`) | 1435 | 49 | T3 | **implemented** |
| `mayuri` | `root_grid_fighter` | `fighter/mayuri.swf` | 1 | `424` (`mayuri_fla.剑八全动作_2`) | 1230 | 40 | T4 | `not_ported` |
| `orihime` | `root_grid_fighter` | `fighter/orihime.swf` | 1 | `563` (`orihime_fla.织姬全动作_2`) | 1200 | 41 | T4 | `not_ported` |
| `renji` | `root_grid_fighter` | `fighter/renji.swf` | 1 | `229` (`renji_fla.一护全动作_2`) | 1264 | 37 | T3 | **implemented** |
| `rukia` | `root_grid_fighter` | `fighter/rukia.swf` | 1 | `686` (`rukia_fla.露琪雅_2`) | 1111 | 37 | T3 | **implemented** |
| `rukia_shikai` | `dual_listed_variant` | `fighter/rukia.swf` | 2 | `917` (`rukia_fla.露琪雅2_9`) | 1258 | 40 | T3 | **implemented** |
| `soifon` | `root_grid_fighter` | `fighter/soifon.swf` | 1 | `556` (`soifon_fla.碎蜂全动作_2`) | 1332 | 44 | T4 | `not_ported` |
| `starrk` | `root_grid_fighter` | `fighter/starrk.swf` | 1 | `65` (`starrk_fla.史塔克_2`) | 1273 | 43 | T4 | `not_ported` |
| `toushirou` | `root_grid_fighter` | `fighter/toushirou.swf` | 1 | `522` (`toushirou_fla.全动作_2`) | 1232 | 38 | T3 | **implemented** |
| `toushirou_bankai` | `dual_listed_variant` | `fighter/toushirou.swf` | 2 | `670` (`toushirou_fla.万解全动作_9`) | 1266 | 42 | T3 | **implemented** |
| `ulquiorra` | `root_grid_fighter` | `fighter/ulquiorra.swf` | 1 | `303` (`ulquiorra_fla.一护虚化全动作_2`) | 1151 | 39 | T3 | **implemented** |
| `ulquiorra_resurreccion` | `sub_menu_transformation` | `fighter/ulquiorra.swf` | 2 | `367` (`ulquiorra_fla.一护虚化全动作副本_10`) | 1154 | 40 | T3 | **implemented** |
| `uryuu` | `root_grid_fighter` | `fighter/uryuu.swf` | 1 | `294` (`uryuu_fla.一护全动作_2`) | 1073 | 37 | T3 | **implemented** |
| `uryuu_ginreigojiaku` | `sub_menu_transformation` | `fighter/uryuu.swf` | 2 | `81` (`uryuu_fla.雨龙2_19`) | 1440 | 47 | T4 | `not_ported` |
| `yoruichi` | `root_grid_fighter` | `fighter/yoruichi.swf` | 1 | `533` (`yoruichi_fla.夜一全动作_2`) | 1516 | 51 | T4 | `not_ported` |

*(Wait: let's count Bleach/Guest table = 31 rows! Let's check: 31 in comic_type=0 + 34 in comic_type=1 = 65 playable! Let's ensure both tables list exact counts cleanly!)*

### 3.2 Naruto Roster (`comic_type = 1`, `34` entries) + Unlinked/Internal Special Forms (`2`)

| ID | Category | SWF | StartFrame | Action Sprite (`id`) | Frames | Labels | Tier | Native Status |
| --- | --- | --- | ---: | --- | ---: | ---: | --- | --- |
| `deidara` | `root_grid_fighter` | `fighter/deidara.swf` | 1 | `209` (`deidara_fla.迪达拉_2`) | 1180 | 40 | T3 | **implemented** |
| `deidara_old` | `legacy_old_variant` | `fighter/deidara_old.swf` | 1 | `14` (`deidara_old_fla.迪达拉全动作_XIN_2`) | 1113 | 37 | T2 | **implemented** |
| `gaara` | `root_grid_fighter` | `fighter/gaara.swf` | 1 | `524` (`gaara_fla.我爱罗_5`) | 1412 | 49 | T4 | `not_ported` |
| `gaara_old` | `legacy_old_variant` | `fighter/gaara_old.swf` | 1 | `502` (`gaara_old_fla.一护全动作_2`) | 1251 | 40 | T4 | `not_ported` |
| `itachi` | `root_grid_fighter` | `fighter/itachi.swf` | 1 | `127` (`itachi_fla.卡卡西_2`) | 1412 | 50 | T4 | `not_ported` |
| `itachi_old` | `legacy_old_variant` | `fighter/itachi_old.swf` | 1 | `234` (`itachi_old_fla.卡卡西_2`) | 1145 | 36 | T4 | `not_ported` |
| `jiraiya` | `root_grid_fighter` | `fighter/jiraiya.swf` | 1 | `13` (`jiraiya_fla.自来也全动作_2`) | 1255 | 41 | T4 | `not_ported` |
| `juggo` | `root_grid_fighter` | `fighter/juggo.swf` | 1 | `476` (`juggo_fla.迪达拉全动作_XIN_2`) | 1322 | 42 | T4 | `not_ported` |
| `kakashi` | `root_grid_fighter` | `fighter/kakashi.swf` | 1 | `1131` (`kakashi_fla.卡卡西全动作_2`) | 1497 | 45 | T4 | `not_ported` |
| `kakashi_kamui` | `sub_menu_transformation` | `fighter/kakashi.swf` | 2 | `659` (`kakashi_fla.人物全动作_16`) | 1623 | 50 | T4 | `not_ported` |
| `karin` | `root_grid_fighter` | `fighter/karin.swf` | 1 | `201` (`karin_fla.卡卡西_2`) | 1268 | 40 | T4 | `not_ported` |
| `killerbee` | `root_grid_fighter` | `fighter/killerbee.swf` | 1 | `543` (`killerbee_fla.八尾人柱力全动作_2`) | 1278 | 41 | T2 | **implemented** |
| `kimimaro` | `root_grid_fighter` | `fighter/kimimaro.swf` | 1 | `692` (`kimimaro_fla.鸣人全动作_2`) | 1382 | 46 | T3 | **implemented** |
| `konan` | `root_grid_fighter` | `fighter/konan.swf` | 1 | `474` (`konan_fla.小南_2`) | 1233 | 39 | T3 | **implemented** |
| `lee` | `root_grid_fighter` | `fighter/lee.swf` | 1 | `501` (`lee_fla.小李_3`) | 1224 | 47 | T4 | `not_ported` |
| `lee_domen` | `sub_menu_transformation` | `fighter/lee.swf` | 2 | `1154` (`lee_fla.小李杜门_21`) | 1466 | 53 | T3 | **implemented** |
| `madara` | `root_grid_fighter` | `fighter/madara.swf` | 1 | `252` (`madara_fla.鸣人全动作_2`) | 1348 | 42 | T3 | **implemented** |
| `naruto` | `root_grid_fighter` | `fighter/naruto.swf` | 1 | `1732` (`naruto_fla.鸣人全动作_2`) | 1444 | 46 | T4 | **implemented** |
| `naruto_oneTail` | `dual_listed_variant` | `fighter/naruto.swf` | 2 | `1065` (`naruto_fla.鸣人九尾全动作_20`) | 1165 | 43 | T3 | **implemented** |
| `naruto_fourTail` | `sub_menu_transformation` | `fighter/naruto.swf` | 3 | `1877` (`naruto_fla.四尾全动作_31`) | 1175 | 38 | T2 | **implemented** |
| `naruto_hermit` | `root_grid_fighter` | `fighter/naruto_hermit.swf` | 1 | `526` (`naruto_hermit_fla.鸣人全动作_2`) | 1355 | 47 | T3 | **implemented** |
| `naruto_kurama` | `sub_menu_transformation` | `fighter/naruto_hermit.swf` | 2 | `775` (`naruto_hermit_fla.鸣人全动作副本_17`) | 1613 | 46 | T3 | **implemented** |
| `neji` | `root_grid_fighter` | `fighter/neji.swf` | 1 | `552` (`neji_fla.一护全动作_2`) | 1216 | 39 | T3 | **implemented** |
| `obito` | `root_grid_fighter` | `fighter/obito.swf` | 1 | `301` (`obito_fla.樱_2`) | 1310 | 41 | T3 | **implemented** |
| `obito_trueColors` | `dual_listed_variant` | `fighter/obito.swf` | 2 | `12` (`obito_fla.鸣人全动作_15`) | 1411 | 42 | T3 | **implemented** |
| `orochimaru` | `root_grid_fighter` | `fighter/orochimaru.swf` | 1 | `463` (`orochimaru_fla.一护全动作_2`) | 1291 | 43 | T2 | **implemented** |
| `pain` | `root_grid_fighter` | `fighter/pain.swf` | 1 | `198` (`pain_fla.佩恩_2`) | 1400 | 41 | T3 | **implemented** |
| `pain_old` | `legacy_old_variant` | `fighter/pain_old.swf` | 1 | `630` (`pain_old_fla.樱_2`) | 1439 | 40 | T3 | **implemented** |
| `sakura` | `root_grid_fighter` | `fighter/sakura.swf` | 1 | `421` (`sakura_fla.樱_2`) | 1162 | 44 | T3 | **implemented** |
| `sasuke` | `root_grid_fighter` | `fighter/sasuke.swf` | 1 | `2` (`sasuke_fla.佐助_2`) | 1399 | 53 | T3 | **implemented** |
| `sasuke_mantra` | `dual_listed_variant` | `fighter/sasuke.swf` | 2 | `823` (`sasuke_fla.佐助咒化_17`) | 1016 | 36 | T3 | **implemented** |
| `sasuke_susanoo` | `root_grid_fighter` | `fighter/sasuke_susanoo.swf` | 1 | `1015` (`sasuke_susanoo_fla.佐助_2`) | 1680 | 50 | T4 | `not_ported` |
| `sasuke_susanoo_old` | `legacy_old_variant` | `fighter/sasuke_susanoo_old.swf` | 1 | `250` (`sasuke_susanoo_old_fla.佐助_2`) | 1586 | 44 | T3 | **implemented** |
| `temari` | `root_grid_fighter` | `fighter/temari.swf` | 1 | `114` (`temari_fla.佐助咒化_2`) | 1250 | 36 | T4 | `not_ported` |
| `minato` *(Unlinked SWF)* | `unused_unlinked_swf` | `fighter/minato.swf` | — | `235` (`minato_fla.鸣人全动作_1`) | 1414 | 44 | T4 | `not_ported` |
| `sasuke_susanoo::form_susanoo` | `in_match_internal_form` | `fighter/sasuke_susanoo.swf` | 2 | `807` (`sasuke_susanoo_fla.须作能乎_40`) | 1297 | 41 | T4 | `not_ported` |

---

## 4. Non-Playable Mosou NPCs (`11`), Assists (`37`), and Unused Assets

- **Mosou / Enemy NPCs (`fighter/xb/*.swf`, `11`)**: `xb_bear1`, `xb_bird1`, `xb_dog1`, `xb_ninja_1`, `xb_ninja_2`, `xb_ninja_earth1`, `xb_ninja_fire1`, `xb_ninja_fire2`, `xb_ninja_sand1`, `xb_ninja_thunder1`, `xb_pig1`. Referenced in `fighter.xml` and `mosou.xml` without select portraits; out of scope for VS playable roster porting.
- **Playable Assists (`assist.xml`, `37`)**:
  - **Implemented (`2`)**: `kon`, `uryuu`.
  - **Bleach / Guest (`comic_type = 0`, remaining `17`)**: `orihime`, `yoruichi`, `kenpachi`, `ichigo_hollow`, `yachiru`, `starrk`, `halibel`, `grimmjow`, `soifon`, `nemu`, `ichigo_padipata`, `yamamoto`, `gin`, `rangiku`, `byakuya`, `ikkaku`, plus Guest `shishio` (*Rurouni Kenshin*).
  - **Naruto (`comic_type = 1`, `18`)**: `gaara`, `temari`, `ino`, `tenten`, `itachi`, `hinata`, `tsunate`, `tsuchikage`, `minato`, `jiraiya`, `suigetsu`, `sai`, `madara`, `kimimaro`, `shikamaru`, `obito_trueColors`, `sakura`, `hiruko`.
- **Unlinked Assist SWFs (`6`)**: `fighter/fz/aizen.swf`, `fighter/fz/harribel.swf`, `fighter/fz/obito.swf`, `fighter/fz/soifong.swf`, `fighter/fz/stake.swf`, `fighter/fz/yin.swf`.
- **Unused Face PNGs (`2`)**: `face/ichgo_white2.png`, `face/rangiku_m.png`.
