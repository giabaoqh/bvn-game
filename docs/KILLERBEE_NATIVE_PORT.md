# BVN Native Online — Character Port: Killer Bee (`killerbee`)

Documentation for Tier-2 fighter `killerbee` with explicit verification that BVN 3.5 contains zero `doWanKai` transformations for this character ([tests/phase6a3_tier2_mechanics.rs](../tests/phase6a3_tier2_mechanics.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/killerbee/`)

- **Catalog Entry**: `id = "killerbee"`, `name = "奇拉比"`, `comic_type = 1` (Naruto), `select.xml` Role = **`RootGrid`**, `source_swf = "fighter/killerbee.swf"`, `action_sprite_id = 543`, `transformations = []` (no BVN 3.5 transformation exists; zero hallucinated forms added).
- **Movement & Defense Stats**:
  - `speed = 11` (`2816` Q24.8), `jump_power = 16`, `heavy = 5`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`
- **Converted Bundle (`13,945,756` bytes, `21` files)**:
  - `41` animation clips (`1278` timeline frames, `0` unsupported events)
  - `25` skills (`tk`..`sh22`), `1` projectile (`zh3atm`), `0` attackers
  - SHA-256 bit-identical across `--force` rebuilds; `validate_native_assets.py` PASS.

---

## 2. Verified Mechanics

- **`招2` (`S+U`)**: sets `setSteelBody(true)` and `setHitTarget("zh20atm", "招21")`.
- **`招3` (`W+U`)**: fires diagonal upward projectile `zh3atm` (`x: 18, y: -13, hold: 2, hits: 1`).
- **`跳招` (Air `U`)**: pairs `setTouchFloor("跳招4", true)` with `setHitTarget("tz0atm", "跳招3")` cleanly.
- **`必杀` (`I`, `Qi = 100`)**: executes `moveToTarget(50, 0, true)` (crossing +50 px behind opponent and flipping facing, with stage-wall safety flip when `opp_x` is near the wall) plus `slowDown(0.5)`.
- **Verification**:
  - [tests/phase6a3_tier2_mechanics.rs](../tests/phase6a3_tier2_mechanics.rs): `2/2 PASS`.
  - Dual-process 3600f Encrypted `Noise_XX` Internet Invite/Reply (`killerbee vs orochimaru`, `shuangji`): `hash = 0x98485fbd64dfb65d`, `confirmed = 3601`, `desyncs = 0`.
  - Parity report: [generated/reports/killerbee_parity_report.json](../generated/reports/killerbee_parity_report.json) (`52` static checks PASS, Flash runtime comparison `PENDING`).
