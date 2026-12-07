# BVN Native Online — Character Port: Deidara (`deidara`)

Documentation for Tier-3 pilot fighter `deidara` ([tests/phase6a4_1_tier3_pilots.rs](../tests/phase6a4_1_tier3_pilots.rs), [tests/phase6a4_1_rollback.rs](../tests/phase6a4_1_rollback.rs)), unlocking aerial Bisha (`setBishaAIR`), projectile-heavy clay zoning, and parent root visibility for legacy `[旧版]` sibling `deidara_old`.

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/deidara/`)

- **Catalog Entry**: `id = "deidara"`, `name = "迪达拉"`, `comic_type = 1` (Naruto), `select.xml` Role = **`RootGrid`** (`moreFighter="deidara_old"`), `source_swf = "fighter/deidara.swf"`, `action_sprite_id = 209`, `transformations = []`.
- **Movement & Defense Stats**:
  - `speed = 10` (`2560` Q24.8), `jump_power = 14`, `heavy = 4`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`
- **Converted Bundle (`7,202,416` bytes, `17` files, SHA-256 `6ec623dac517a55c...`)**:
  - `40` animation clips (`1180` timeline frames, `0` unsupported events, `49` static test cases)
  - `4` projectiles (`tzatm`, `kj2atm`, `zh1atm`, `zh12atm`) + `8` attackers (`bz`, `su`, `niao`, `bsa`, `bsb`, `sbs`, `kbsmc`, `cbs`)
  - SHA-256 bit-identical across `--force` rebuilds; `validate_native_assets.py` PASS (`0` errors).

---

## 2. Combat Mechanics & Honest SWF Audit Notes

- **Aerial Bisha (`setBishaAIR`) & Projectiles**:
  - Exercises `CancelWindows::bisha_air` in `跳砍` (`空中必杀`) plus clay projectile/attacker spawns (`tzatm`, `kj2atm`, `zh1atm`, `zh12atm`, `kbsmc`, `bz`, `niao`, etc.).
- **Authentic Empty-Hitbox Attacker Disclosure (`su`)**:
  - Direct inspection of `fighter/deidara.swf` sprite `380` (`su`) shows `15` visual particle frames with `hitboxes_by_frame = {}` in the original SWF.
  - Per `AGENTS.md`, `bvn-native` **does not fabricate hitboxes**: `su` stays visual-only, `app_state.rs::build_character_slots` surfaces `"Partial (empty SWF hitbox: su)"` cleanly, and [generated/reports/deidara_parity_report.json](../generated/reports/deidara_parity_report.json) records `attacker_hitbox_integrity = PARTIAL` (`52/54` PASS, `Original Runtime Comparison Pending`).
- **Verification**:
  - [tests/phase6a4_1_tier3_pilots.rs](../tests/phase6a4_1_tier3_pilots.rs): UI classification + `招1` deterministic projectile/attacker entity check PASS.
  - [tests/phase6a4_1_rollback.rs](../tests/phase6a4_1_rollback.rs): `deidara` vs `deidara_old` (`desert`, 300f) & `deidara` vs `grimmjow` (`desert`, 3600f) GGRS SyncTest (`dist = 2, 4, 6, 8`) bit-identical (`0` desyncs).
  - Dual-process 3600f `Noise_XX` (`naruto_hermit` vs `deidara`, `desert`): `target_hash = 0x9c73e3567f2a49b0`, `confirmed = 3601`, `desyncs = 0`.
  - Encrypted fallback 1200f (`deidara` vs `grimmjow`, `desert`): `PASS gen=2 hash=0xdf0a06d772ed2f8e`.
