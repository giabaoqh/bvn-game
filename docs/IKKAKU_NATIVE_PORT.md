# BVN Native Online — Pilot Native Character Port: Madarame Ikkaku (`ikkaku`)

End-to-end documentation of the first pilot character converted and validated using the Phase 6A-2 catalog-driven pipeline and generic AS3 combat mechanics ([tests/phase6a2_ikkaku.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a2_ikkaku.rs)).

---

## 1. Source SWF & Extracted Bundle Metrics (`generated/characters/ikkaku/`)

- **Catalog Entry**: `id = "ikkaku"`, `name = "一角"`, `comic_type = 0` (Bleach / `[BASE ROSTER]`), `source_swf = "fighter/ikkaku.swf"`, `action_sprite_id = 290` (`ikkaku_fla.鸣人全动作_2`), Porting **Tier 1** (`0` projectiles, `0` attackers, `0` `doWanKai` transforms).
- **Movement & Defense Stats (`main_mc.as` frame 2)**:
  - `speed = 11` (`11 * 256 = 2816` Q24.8; walk delta `(11 * 256) / 2 = 1408` per tick)
  - `jump_power = 15`, `heavy = 3`, `jump_times = 2`, `air_hit_times = 1`, `defense_type = 0`
- **Converted Bundle (`3.9M`, `14` files)**:
  - `40` animation clips (`1068` frames total, `0` unsupported events)
  - `24` skills (including `bs` `slowDown = 500ms`, `sbs` `slowDown = 1000ms`, `cbs` `slowDown = 1000ms`)
  - `209` unique sprites packed across `2` atlas PNG pages (`2,699,908` bytes), `6` nested overlay children, `42` sound cues, `764` collision frames
  - Bit-for-bit reproducible: two independent `--force` pipeline builds produce SHA-256-identical output across all `14` bundle files.

---

## 2. Verified Moveset Chains & Rollback Determinism

- **Normal & Cancel Chains**:
  - `砍1` (`153..170`) opens `setSkill1` + `setAttack("砍2")` at frame `161`: verified `砍1 -> S+J -> 砍技1` (`302..365`).
  - `砍2` (`171..191`) opens `setSkill2` + `setAttack("砍3")` at frame `182`: verified `砍1 -> J -> 砍2 -> W+J -> 砍技2` (`235..247`, airborne launch + `setTouchFloor("砍技21", true)`).
- **Specials & Time Dilation (`必杀`, `571..630`)**:
  - `bisha` super-freeze (`574..597`) -> `move(150, 0)` + hitbox `bsatm` (`599..606`) hitting opponent triggers `slowDown (rate=1.5, 500ms = 30 ticks)`, deterministically dropping `SPEED_PLUS` to `85` (`20 FPS` animate cadence) and recovering cleanly afterward.
- **Verification Results**:
  - `tests/phase6a2_ikkaku.rs`: `3/3 PASS` including GGRS `SyncTestSession` across `check_distance = [2, 4, 6, 8]` up to `3600` frames (`0` desyncs).
  - Dual-process localhost UDP (`--p1 ikkaku --p2 naruto --stage shuangji --frames 3600 --input-delay 2`): Host, Guest (`7` rollbacks, `max_dist = 6`, `desyncs = 0`), and `--lan-ref` all converged to `target_hash = 0x23c5f5f7f17672df` with `confirmed = 3601`.
  - Parity report: [generated/reports/ikkaku_parity_report.json](../generated/reports/ikkaku_parity_report.json) (`49` generated static checks PASS, native suite PASS, Flash runtime comparison honestly marked `PENDING`).
