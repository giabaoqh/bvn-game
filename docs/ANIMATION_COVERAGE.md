# BVN Native Online — SWF Animation & Collision Pipeline Coverage

Audit of all `67` fighter action forms across `48` SWFs using [tools/audit_animation_coverage.py](file:///home/giabaoqh/Projects/bvn-native/tools/audit_animation_coverage.py), comparing Flash timeline features against [tools/extract_animations.py](file:///home/giabaoqh/Projects/bvn-native/tools/extract_animations.py) and [tools/build_atlas.py](file:///home/giabaoqh/Projects/bvn-native/tools/build_atlas.py). Stored output: `generated/catalog/animation_coverage.json`.

---

## 1. Global Coverage Summary (`67` Audited Forms)

| Metric | Result | Notes |
| --- | ---: | --- |
| Audited action sprite forms | **67** | `65` `fighter.xml` playable + `minato` + `sasuke_susanoo::form_susanoo` |
| Forms with standard hurtbox (`bdmn`) | **67 / 67** | 100% present |
| Forms with all `12` required core labels | **67 / 67** | `站立`, `走`, `跳`, `落`, `瞬步`, `防御`, `被打`, `砍1`, `招1`, `招2`, `招3`, `必杀` (`0` missing) |
| Direct FFDec export -> extract pipeline ready | **63 / 67** | `4` forms blocked by custom `*ckm` / `sandMc` instances |
| Forms with `clip_depth` mask layers | **16 / 67** | Rasterized accurately by FFDec PNG export; native sub-sprite mask metadata not extracted standalone |
| Forms with `*ckm` hit-check probes | **3 / 67** | `kakashi_kamui` (`sbs0ckm`), `obito` (`sbs0ckm`), `obito_trueColors` (`bs0ckm`) |
| Forms with `sandMc` / sand entity layer | **1 / 67** | `gaara` (`sand`, `sand0`, `sandBall`, `sandBall1`, `sandHand`, `sandMc`, `sandWall`) |
| Forms with rotated/skewed `bdmn` or `*atm` boxes | **53 / 67** | `swf_timeline.py` applies matrix rotation and outputs axis-aligned bounding rects (OBB rotation discarded) |
| Morph shape tags (`DefineMorphShape`) | **0 / 48 SWFs** | Zero morph-shape tags used in any fighter SWF |

---

## 2. Pipeline Findings & Required Adjustments

### 2.1 Custom Hit-Probe Rectangles (`*ckm` / `getCheckHitRect`)
- In original AS3 (`FighterMC.getCheckHitRect`), `setHitTarget("bs0ckm", "必杀2")` and `setHitTarget("sbs0ckm", "上必杀2")` probe whether an invisible hitbox MovieClip overlaps the opponent before transitioning into follow-up clips (`kakashi_kamui`, `obito`, `obito_trueColors`).
- `tools/extract_animations.py::is_collision_marker()` currently checks `name in {"bdmn", "AImain"} or name.endswith("atm")` — **it neither excludes `*ckm` markers nor extracts them into `collision.json` probe rects**.

### 2.2 `clip_depth` Masks (`16` Forms)
- `16` forms use Flash mask layers (`PlaceObject2/3` `clip_depth != 0`), including `aizen` (`315` placements), `byakuya_bankai` (`96`), `gaara` (`17`), `ogihci_bankai` (`584`), `itachi` (`70`), `itachi_old` (`465`), `jiraiya` (`910`), `kenpachi` (`30`), `kenshin_slash` (`1413`), `madara` (`33`), `minato` (`44`), `naruto_hermit` (`279`), `naruto_kurama` (`34`), `orochimaru` (`120`), `temari` (`12`), and `yoruichi` (`24`).
- `ffdec -export sprite` bakes `clip_depth` masks directly into the exported RGBA PNGs, so frame atlases remain visually faithful, while `tools/swf_timeline.py` parses `clip_depth` cleanly for visual-bounds estimation.

### 2.3 Hardcoded Pipeline Registry (`VARIANTS`)
- `tools/extract_animations.py` and `tools/build_atlas.py` currently iterate over a static `5`-entry `VARIANTS` dictionary (`ichigo`, `ichigo_bankai`, `ichigo_vizored`, `naruto`, `naruto_oneTail`) with manual raw directory paths (including separate `ichigo_bankai_raw` / `ichigo_vizored_raw` folders due to FFDec multi-sprite export behavior).
- Scaling cleanly to `65+` forms requires making `extract_animations.py` / `build_atlas.py` catalog-driven using `fighter.xml` + `audit_character_roster.py` frame resolution.

### 2.4 Axis-Aligned Approximation of Rotated Collision Boxes (`53` Forms)
- Flash occasionally rotates/skews weapon `*atm` or `bdmn` rectangles (`|matrix.b| > 1e-4` or `|matrix.c| > 1e-4`). `swf_timeline.py` computes transformed vertex bounds (`AABB` enclosing the rotated box), which preserves deterministic integer collision math in `WorldRect` at the cost of slight AABB inflation on diagonal swings.
