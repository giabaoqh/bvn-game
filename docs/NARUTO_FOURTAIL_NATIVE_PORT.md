# BVN Native Online — Character Port: Four-Tail Naruto (`naruto_fourTail`)

Documentation for `naruto_fourTail` completing the full `naruto -> naruto_oneTail -> naruto_fourTail` `doWanKai` transformation chain ([tests/phase6a3_transformations.rs](../tests/phase6a3_transformations.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/naruto_fourTail/`)

- **Catalog Entry**: `id = "naruto_fourTail"`, `comic_type = 1` (Naruto), `select.xml` Role = **`SubmenuOnly`** (`moreFighter` under `naruto` and `naruto_oneTail`, not root grid), `source_swf = "fighter/naruto.swf"`, `action_sprite_id = 1877` (`naruto_fla.四尾全动作_31`), `transformations = []` (terminal chain node).
- **Movement & Defense Stats (`main_mc.as` frame 4)**:
  - `speed = 10` (`2560` Q24.8), `jump_power = 15`, `heavy = 5`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 1`
- **Converted Bundle (`5,118,259` bytes, `15` files)**:
  - `38` animation clips (`1175` timeline frames, `0` unsupported events)
  - `23` skills, `3` projectiles (`zh1atm`, `bsatm`, `bs1atm`), `2` attackers (`shou`, `zhua`)
  - SHA-256 bit-identical across `--force` rebuilds; `validate_native_assets.py` PASS.

---

## 2. Verified Chain, Attacks & Rollback Coverage

- **Chained Transformations (`Qi >= 300`, `J+K`)**:
  - `naruto` (`万解`, `doWanKai` at frame `1390`) -> `naruto_oneTail` (`开场` ends at frame `1035`, `496` ticks total to `Idle`).
  - `naruto_oneTail` (`万解`, `doWanKai` at frame `1153`) -> `naruto_fourTail` (`开场` ends at frame `1075`, `158` ticks total to `Idle`).
  - Terminal `naruto_fourTail` ignores subsequent `J+K` safely; `HP`, position, and facing carry over continuously with `is_allow_be_hit = false` during active morph frames.
- **Combat & Mechanics**:
  - `招1`: spawns decelerating beam projectile `zh1atm` (`x: {"start": 30, "add": -1, "min": 10}, y: 0, hold: 0.7, hits: 1`).
  - `砍技1`: executes `moveToTarget(-150, 0, true)` + `slowDown(0.5)`.
  - `砍技2`: spawns `zhua` attacker tracking opponent X with `shou` / `zhua` using explicit `has_offset_y = true, offset_y = 0` override cleanly per `FighterAttacker.as`.
  - `上必杀`: enables `setSteelBody(true, true)`.
- **Verification**:
  - [tests/phase6a3_transformations.rs](../tests/phase6a3_transformations.rs): `3/3 PASS` including GGRS `SyncTestSession` (`dist = 2, 4, 6, 8`) across repeated rollbacks spanning both transformations.
  - Dual-process 3600f UDP LAN (`naruto_fourTail` vs `chad`, `desert`): `hash = 0x816a9ff5dc93f4a0`, `confirmed = 3601`, `desyncs = 0`.
  - Parity report: [generated/reports/naruto_fourTail_parity_report.json](../generated/reports/naruto_fourTail_parity_report.json) (`42` static checks PASS, Flash runtime comparison `PENDING`).
