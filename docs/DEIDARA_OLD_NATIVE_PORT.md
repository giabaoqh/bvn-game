# BVN Native Online — Character Port: Legacy Deidara (`deidara_old`)

Documentation for `deidara_old`, preserving BVN 3.5's original legacy variant metadata and submenu-only `select.xml` placement without conflating it with `deidara`.

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/deidara_old/`)

- **Catalog Entry**: `id = "deidara_old"`, `name = "[旧版] 迪达拉"`, `comic_type = 1` (Naruto), `select.xml` Role = **`LegacyOldVariant`** (nested in `deidara`'s `moreFighter` submenu, NOT on `select.xml` root grid despite having `transformations = []`), `source_swf = "fighter/deidara_old.swf"`, `action_sprite_id = 14`.
- **Movement & Defense Stats**:
  - `speed = 10`, `jump_power = 16`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`
- **Converted Bundle (`9,300,277` bytes, `17` files)**:
  - `37` animation clips (`1113` timeline frames, `0` unsupported events)
  - `23` skills (`tk`..`sh22`), `3` projectiles (`tzatm`, `zh1atm`, `zh3atm`), `0` attackers
  - SHA-256 bit-identical across `--force` rebuilds; `validate_native_assets.py` PASS.

---

## 2. Verified Projectile & Combo Behavior

- `跳招`: downward aerial clay drop `tzatm` (`x: 0, y: 15, hold: 2, hits: 1`).
- `招1`: accelerating forward/arc projectile `zh1atm` (`x: 20, y: {start: 0, max: 10, add: 0.1}, hold: 2, hits: 1`).
- `招3`: upward anti-air projectile `zh3atm` (`x: 15, y: -15, hold: 2, hits: 1`).
- `砍技2 -> setAttack("砍技21") -> 砍4` cancel chain + `超必杀` (`moveOnce(0, -250)`).
- UI displays `"Deidara (Legacy)"` with `[LEGACY VARIANT]` / `[Legacy]` badge and excludes `deidara_old` from `Random` selection per `select.xml`.
- **Verification**:
  - [tests/phase6a3_tier2_mechanics.rs](../tests/phase6a3_tier2_mechanics.rs): `2/2 PASS`.
  - Dual-process 3600f UDP LAN (`ikkaku vs deidara_old`, `shuangji`): `hash = 0x400213421a4b9f76`, `confirmed = 3601`, `desyncs = 0`.
  - Parity report: [generated/reports/deidara_old_parity_report.json](../generated/reports/deidara_old_parity_report.json) (`40` static checks PASS, Flash runtime comparison `PENDING`).
