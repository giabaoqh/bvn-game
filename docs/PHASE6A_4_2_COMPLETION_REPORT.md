# BVN Native Online — Phase 6A-4.2 Completion Report

Executive summary for **Phase 6A-4.2 — Transformation Chains, Advanced Movement & Tier 3 Character Expansion** (`0.1.0-phase6a4.2`).

---

## 1. Delivered Scope

1. **6A-4.2A — Tier-3 Audit (`27 -> 15` Remaining) & AS3/ABC Scans**:
   - Exported & audited `rukia`, `toushirou`, `ichigo_zero`, `ulquiorra`, `kenshin`, `sasuke` (`6` pairs = `12` variants) + `gin` & `obito` (`*ckm` probes). Verified `moveTarget` (`16` forms) and `getAction()` (`8` forms) across all `48` SWFs; verified `orochimaru::zzz1`/`snake` & `deidara::su` SWF gaps transparently ([PHASE6A_4_2_AUDIT.md](./PHASE6A_4_2_AUDIT.md)).
2. **6A-4.2B — Core Mechanics (`moveTarget`, `SetActionSlot`, `DoWanKai` Reset, Attackers & `*ckm`)**:
   - Implemented deterministic `MoveTargetParamVO` (`MoveTargetState`, `follow_anchors`, gravity suspend/restore, wall clamp, cancel on `endAct`/`idle`/`doHurt`), `SetActionSlot` without `getAction()` leakage, `DoWanKai` `initMc->idle` cleanup, `AttackerSpawnParams` `range_x/y` + `followTarget`/`stopFollowTarget`, and `*ckm` `FrameCollision::check_rects` (`28` Supported / `3` Partial / `15` Unsupported).
   - Added transitive closure fingerprinting (`compute_config_fingerprint_with_closures`, `compute_match_asset_fingerprint_with_closures`) and `CharacterRegistry::ensure_loaded_closure`.
   - Bumped `PIPELINE_VERSION = "6A-4.2"`, `MATCH_STATE_VERSION = 7`, preserved untouched `v3..v6` historical fixtures, and exported `tests/fixtures/bvn_3600f_replay_fixture_v7.json` (`0x47f6f23849c5a55f`).
3. **6A-4.2C — Batch 2 Conversion (`16 -> 28` Native Variants) & `CharacterSelection` Scroll UI**:
   - Converted 6 pairs (`rukia`/`rukia_shikai`, `toushirou`/`toushirou_bankai`, `ogihci`/`ogihci_bankai`, `ulquiorra`/`ulquiorra_resurreccion`, `kenshin`/`kenshin_slash`, `sasuke`/`sasuke_mantra`): 2x `--force` SHA-256 bit-identical, incremental skip OK, `validate_native_assets.py` `34/34 OK`, `0` unsupported events across all 12 parity reports.
   - Upgraded `CharacterSelection` ([src/ui/menus.rs](../src/ui/menus.rs)) with `CharSelectScrollContainer` (`Overflow::scroll_y()`, mouse wheel + keyboard cursor auto-scroll, `31` slots at `28+3` without overflow at `800×600`..`2560×1440`), fixed `"sasuke_mantra"` submenu parent, and added all 12 ASCII UI labels.
4. **6A-4.2D–G — Release Profiling, Rollback/Socket Tests & Bundle `0.1.0-phase6a4.2`**:
   - Controlled 6-run Release benchmark proved real startup stays `1.01 ms` (`metadata_only = 0.47 ms`) and lazy 2-fighter closure loading runs `8.90 ms` with `0` FD leaks (`fds = 4 -> 4`).
   - Added 6 new Rust integration suites (`phase6a4_2_transformations`, `phase6a4_2_advanced_movement`, `phase6a4_2_conditional_combat`, `phase6a4_2_character_batch`, `phase6a4_2_rollback`, `phase6a4_2_asset_scalability`) + verified real 2-process 3600f UDP LAN (`kenshin vs ogihci`, `toushirou vs ulquiorra`) & `Noise_XX` Invite/Reply (`sasuke vs rukia`, `rukia vs kenshin`), `--internet-fallback-test`, and 3-rematch soak.
   - Packaged `/tmp/bvn-native-0.1.0-phase6a4.2` (`410M`) verified outside workspace with `--verify-replay-fixture`, `--synctest`, `--rollback-test`, `--internet-invite-test`, `--internet-fallback-test`, and 4s Wayland RTX 3050 Vulkan boot.

---

## 2. Remaining Pending Acceptances (Honest Status)

- Manual 2-window interactive Wayland/Niri GUI acceptance (mouse wheel scrolling, P1/P2 selection, transformation match playthrough).
- Physical LAN 2-machine verification (Ethernet/Wi-Fi).
- Real two-network Internet P2P acceptance ([REAL_INTERNET_ACCEPTANCE.md](./REAL_INTERNET_ACCEPTANCE.md)).
- Windows `x86_64` MSVC native build & deterministic verification.
- Original Flash Player runtime comparison (`Original Runtime Comparison Pending` per `AGENTS.md`).
