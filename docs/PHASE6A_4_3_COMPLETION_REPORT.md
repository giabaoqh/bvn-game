# BVN Native Online — Phase 6A-4.3 Completion Report

Completion summary for **Phase 6A-4.3 — Remaining Tier-3 Character Conversion, Hit-Probe System & Advanced Combat Completion** (`0.1.0-phase6a4.3`, `MATCH_STATE_VERSION = 8`, `PIPELINE_VERSION = "6A-4.3"`).

---

## 1. Key Deliverables Completed

1. **Baseline Discrepancy Audit & Remaining 15 Tier-3 Audit ([docs/PHASE6A_4_3_AUDIT.md](./PHASE6A_4_3_AUDIT.md))**:
   - Reconciled all `4` prior discrepancies: `45 -> 46` tracked mechanics (`+moveTarget`), `1744` (`size_of::<RollbackSnapshot>()`) vs `1896` (`+152` bytes for `SkillEntityState`), `--perf-profile` single-run `VmRSS` growth vs multi-cycle plateau (`109,784 -> 110,340 -> 111,308 KiB` with `fds = 21 -> 21 -> 21`), and `orochimaru`/`deidara` honest SWF attacker disclosures.
   - Re-audited all `15` remaining Tier-3 forms (`generated/catalog/`), uncovering attacker-level `setHitTarget` (`pain::zh2/zh3`), `byakuya` `getTargetSP().actionState == 21`, `obito_trueColors` `{("x"):...}` + `2070 x 731` wide frame, `obito` `"move_mc".moveTarget(null)` + unreachable `sw == true`, and `select.xml` entries (`sasuke_susanoo_old`, `obito_trueColors`).

2. **Generic Hit-Probe & Combat Engine Extensions ([docs/HIT_PROBE_AND_SENSOR_SYSTEM.md](./HIT_PROBE_AND_SENSOR_SYSTEM.md))**:
   - Implemented `*ckm` `FrameCollision::check_rects` priority probing in `renderCheckTargetHit` (`!is_hurting() && != Dead`) + `doAction`/`start_attack_clip` cleanup ([src/simulation/mod.rs](../src/simulation/mod.rs)).
   - Implemented `FighterAttackerCtrler::setHitTarget` (`SkillEntityState::hit_target_checker`/`hit_target_action` hashed in `state_hash()`, `AttackerDef::check_rects_by_frame`, `check_attacker_hit_target_sensor`) without converting sensor-only probes into damaging projectiles (`pain::zh2`, `pain::zh3`).
   - Added `clear_move_target_for_fighter`, `getTargetSP().actionState` extraction, obfuscated `{("x"):...}` & `"move_mc".moveTarget(null)` parser fixes, expanded atlas page limit (`<= 4096` only when a single frame exceeds `2048px`), `select.xml` fixes (`sasuke_susanoo_old`, `obito_trueColors`), promoted `setHitTarget` to **Supported** (`29` Supported / `2` Partial / `15` Unsupported = `46` APIs), and locked [tests/fixtures/bvn_3600f_replay_fixture_v8.json](../tests/fixtures/bvn_3600f_replay_fixture_v8.json) (`0x855fa986a962b0a8` / `0x059671026905dff03f5e56cd5cbfc933`, preserving `v3..v7` untouched).

3. **All `15` Remaining Tier-3 Variants Converted (`28 -> 43` Native Variants, `35/35` Tier-3 Complete)**:
   - Exported & converted: `gin`, `kimimaro`, `konan`, `madara`, `neji`, `sakura`, `lee_domen`, `pain`, `pain_old`, `sasuke_susanoo_old`, `byakuya`, `ichigo_zero`, `uryuu`, `obito`, `obito_trueColors` ([docs/TIER3_CHARACTER_BATCH_3.md](./TIER3_CHARACTER_BATCH_3.md), [docs/FULL_TIER3_COMPLETION_SUMMARY.md](./FULL_TIER3_COMPLETION_SUMMARY.md), plus `15` `<FIGHTER>_NATIVE_PORT.md` docs).
   - Passed `2x --force` SHA-256 bit-identity, incremental skip, `validate_native_assets.py` (`43/43` OK), `0` unsupported events across all `15`, honest empty-SWF attacker preservation (`konan::zh2mc/aabb/sbsmc`, `pain::zh20`), `13/19` `doWanKai` chains native, and audited Tier-4 roadmap ([generated/catalog/tier4_dependency_plan.json](../generated/catalog/tier4_dependency_plan.json), [docs/TIER4_DEPENDENCY_ROADMAP.md](./TIER4_DEPENDENCY_ROADMAP.md)).

4. **Verification, Release Performance & Portable Bundle (`0.1.0-phase6a4.3`)**:
   - Added 6 Rust test suites (`phase6a4_3_{hit_probes,advanced_mechanics,character_batch,transformations,roster_selection,rollback}`) bringing total Rust tests to **`170` passed, `0` failed**.
   - Verified Release `--perf-profile` (`1.16 ms` startup catalog / `8.35 ms` lazy closure), 10-cycle/50-switch RSS plateau (`109,784 -> 111,308 KiB`, `fds = 21 -> 21`), `3x 3600f` UDP LAN + `Noise_XX` Invite/Reply (`obito vs pain`, `ichigo_zero vs byakuya`, `sasuke_susanoo_old vs lee_domen`), `34/34` dual-process Python network regression, and `/tmp/bvn-native-0.1.0-phase6a4.3` (`614M`) Wayland RTX 3050 Vulkan boot.

---

## 2. Honestly Remaining Pending Acceptance Items

The following items remain **Pending Acceptance** (not marked complete without real interactive/cross-machine hardware evidence):
- **Interactive Wayland 2-Window GUI Playtest**: Live 2-player mouse/keyboard/clipboard acceptance inside Niri + Wayland.
- **Physical LAN 2-Machine Acceptance**: Separate Linux/Windows physical LAN hardware Scenarios A–D.
- **Real Internet 2-Network Acceptance**: Residential NAT / CGNAT across distinct WAN networks ([docs/REAL_INTERNET_ACCEPTANCE.md](./REAL_INTERNET_ACCEPTANCE.md)).
- **Windows `x86_64` MSVC Native Build & Deterministic Verification**: Cross-OS Windows host compilation + replay fixture check.
