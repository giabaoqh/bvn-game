# Phase 6B-1A — Original Stage Catalog Audit & `19` vs `20` Reconciliation

## 1. Resolution of `19` vs `20` Stage Count Discrepancy

Inspecting [imported/assets/config/map.xml](file:///home/giabaoqh/Projects/bvn-native/imported/assets/config/map.xml) (`125` lines) alongside `imported/assets/map/` resolves the earlier count discrepancy cleanly:

- **`20` total `<map>` entries in `map.xml`** in original UI order:
  - **`1` UI Random Selector (`id="random"`, `name="随机场景"`)**: references `<img url="map/random.png"/>` only (no `<file>` SWF, no `<bgm>`).
  - **`19` Playable Stage Entries**: every playable entry defines `<file url="map/<id>.swf"/>`, `<img url="map/<id>.png"/>`, and `<bgm url="bgm/<track>.mp3"/>`.
- **Mosou / Unlinked Map SWFs**: `mosou.xml` declares zero `<map>` elements, and zero `.swf` files in `imported/assets/map/` are unlinked (`unlinked_map_swfs = []`).
- Canonical audit machine-readable catalog: [generated/catalog/stage_catalog.json](file:///home/giabaoqh/Projects/bvn-native/generated/catalog/stage_catalog.json) via [tools/audit_stage_catalog.py](file:///home/giabaoqh/Projects/bvn-native/tools/audit_stage_catalog.py).

## 2. Binary SWF Structure Across All `19` Playable Maps

Scanning every SWF tag and sprite placement with [tools/swf_timeline.py](file:///home/giabaoqh/Projects/bvn-native/tools/swf_timeline.py):
- **Timelines**: All `19` map SWFs have `root frame_count = 1`, `multi_frame_sprites = []` (`0` multi-frame animated sprites), and `script_tags = []` (`0` embedded `DoAction` / `DoInitAction` / `DoABC` tags).
- **Floor Collision Geometry (`FloorVO`)**:
  - `0` elevated platforms (`4`): `desert`, `shihunjietongdao`, `jianchang`, `zoulang`.
  - Multi-floor stages (`15`): `xianshi` (2), `neixin` (2), `shuangji` (3), `senlin` (3), `yuzhibocun` (5), `liuhunjie` (6), `louding` (7), `wuyingcun` (7), `muyecun` (9), `mountain` (9), `wenquan` (10), `jingyantin` (11), `pubu` (11), `snow` (11), `woods` (22).
  - Close vertical overlap (`|Δy| < 15px` on overlapping `[x_from, x_to]`): `0` across all `19` maps (`FLOOR_VO_MARGIN_FP = 5 * FP_SCALE` is unambiguous everywhere).
- **Stage Bounds & Spawn Exceptions Verified**:
  - `shift_y = 600.0 - line_bottom.y` aligns `bottom = 600.0` across all `19` stages (ranging from `-0.15` on `jianchang`/`wuyingcun` to `204.85` on `desert`/`shuangji`).
  - `senlin`: `left = 8.0, right = 1607.0` (`width = 1599.0`), fighters spawn elevated at `(528.1, 317.85)` & `(791.1, 317.85)` above `player_bottom = 556.0`.
  - `louding`: fighters spawn on the rooftop platform at `y = 115.85` (`player_bottom = 578.0`).
  - `jianchang`: widest arena `left = 0.0, right = 2047.0` (`width = 2047.0`), with `front` layer `3051×64`.
- **BGM Assets**: All `6` referenced stage tracks (`city.mp3`, `village.mp3`, `wind.mp3`, `shandong.mp3`, `water.mp3`, `pubu.mp3`) exist in `imported/assets/bgm/` and validate cleanly in [generated/audio/manifest.json](file:///home/giabaoqh/Projects/bvn-native/generated/audio/manifest.json).
- **Known Approximations Disclosed**:
  - Original Flash `MapLayer.normalize()` hides child clips `logo4399` and `logo_mine`; FFDec `-export sprite` rasterizes parent `map` MovieClips with those child clips present.
  - Original `floor` container sprite (`DefineSprite` containing semi-transparent `(0,255,0,135)` debug collision boxes) is collision-only (`visible = false` in `MapMain.as`), so both [tools/extract_stages.py](file:///home/giabaoqh/Projects/bvn-native/tools/extract_stages.py) and [src/rendering/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/rendering/mod.rs) exclude `floor` from visual layer rendering.
