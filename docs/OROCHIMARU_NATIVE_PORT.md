# BVN Native Online — Character Port: Orochimaru (`orochimaru`)

Documentation for Tier-2 fighter `orochimaru`, including verified SWF structural inspection of its original attacker sprites (`zzz1`, `snake`) ([tests/phase6a3_tier2_mechanics.rs](../tests/phase6a3_tier2_mechanics.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/orochimaru/`)

- **Catalog Entry**: `id = "orochimaru"`, `name = "大蛇丸"`, `comic_type = 1` (Naruto), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/orochimaru.swf"`, `action_sprite_id = 463`, `transformations = []`.
- **Movement & Defense Stats**:
  - `speed = 10` (`2560` Q24.8), `jump_power = 15`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`
- **Converted Bundle (`4,852,691` bytes, `15` files)**:
  - `43` animation clips (`1291` timeline frames, `0` unsupported events)
  - `26` skills (`tk`..`sh22`), `1` projectile (`zh1atm`), `2` attackers (`zzz1`, `snake`)
  - SHA-256 bit-identical across `--force` rebuilds; `validate_native_assets.py` PASS.

---

## 2. Authentic SWF Parity Notes (No Invented Hitboxes)

- **`zh1atm` (`sprite 452`) Projectile Bounds**: `orochimaru.swf` omits a named `"main"` child inside `zh1atm`. Per AS3 `Bullet.as:246-256` (`mc.getBounds(owner)` fallback), `extract_animations.py` extracts frame-1 visual bounds `{x: 0, y: 0, w: 57, h: 8}` as `default_hit_area`, matching Flash projectile collision honestly.
- **Dangling Dictionary Refs on `zzz1` (`sprite 245`) & `snake` (`sprite 576`)**:
  - Direct inspection of `orochimaru.swf` via `ffdec -swf2xml` and `swf_timeline.py` proves `PlaceObject2Tag` entries inside `DefineSprite 245` (`zzz1`, named `kj2atm`) reference nonexistent dictionary `characterId="590"`, and `DefineSprite 576` (`snake`, named `sbsatm`) references nonexistent `characterId="246"`. Zero shape or sprite definitions for IDs `590` / `246` exist anywhere in `orochimaru.swf`.
  - Following `AGENTS.md`, `bvn-native` **does not invent synthetic hitboxes**: `zzz1` (`18` frames) and `snake` (`55` frames) spawn deterministically at target X (`moveToTarget: true, offset_y = 0`) and play/despawn cleanly with `hitboxes_by_frame = {}`.
  - [generated/reports/orochimaru_parity_report.json](../generated/reports/orochimaru_parity_report.json) marks `attacker_hitbox_integrity` as **`PARTIAL`** (`review_required = true`) with explicit `known_differences`.
- **Other Verified Moves**:
  - `招2`: obfuscated `§§pop().addQi(10)` adds `+10` Qi (`frame 390`).
  - `必杀`: `setHitTarget("bs0atm", "必杀1") -> 必杀2` on close-range hit; `gotoAndPlay("必杀MISS")` on whiff.
  - `上必杀`: triggers `slowDown(1)` + spawns `snake` attacker (`frame 707`).
