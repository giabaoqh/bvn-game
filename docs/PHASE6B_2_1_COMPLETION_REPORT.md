# BVN Native Online — Phase 6B-2.1 Completion Report

**Phase**: `Phase 6B-2.1 — Assist Architecture, Catalog Extraction & Batch 1 Conversion (2 -> 14 / 37)`  
**Portable Linux Preview Bundle**: `0.1.0-phase6b2.1` (`809M` with local test assets at `/tmp/bvn-native-0.1.0-phase6b2.1`; `95M` engine-only at `/tmp/bvn-native-0.1.0-phase6b2.1-engine`, binary `98,524,072` B stripped)  
**Asset Pipeline Version**: `PIPELINE_VERSION = "6B-2.1"`  
**Rollback State Version**: `MATCH_STATE_VERSION = 13` (canonical `V13` replay locked; historical `V3–V12` fixtures preserved untouched)

---

## 1. Executive Summary (`2 -> 14 / 37` Native Playable Assists)

- **Catalog & Bytecode Audit (`37` Playable Assists)**: ([docs/PHASE6B_2_1_AUDIT.md](file:///home/giabaoqh/Projects/bvn-native/docs/PHASE6B_2_1_AUDIT.md), [generated/catalog/assist_catalog.json](file:///home/giabaoqh/Projects/bvn-native/generated/catalog/assist_catalog.json), [generated/catalog/assist_dependency_plan.json](file:///home/giabaoqh/Projects/bvn-native/generated/catalog/assist_dependency_plan.json))
  - Audited `imported/assets/config/assist.xml` (`40` total XML entries = `37` playable assists + `3` random selector slots; `6` unlinked `fz/*.swf` files cleanly separated).
  - Implemented bounded AVM2 bytecode reader ([tools/assist_abc.py](file:///home/giabaoqh/Projects/bvn-native/tools/assist_abc.py)) to decode `AssisiterCtrler` frame timelines, conditional branches, HitVO assignments, and runtime helper calls.
- **Deterministic Assist Simulation & Validation**: ([docs/ASSIST_SYSTEM_ARCHITECTURE.md](file:///home/giabaoqh/Projects/bvn-native/docs/ASSIST_SYSTEM_ARCHITECTURE.md), [src/assist/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/assist/mod.rs), [src/simulation/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/simulation/mod.rs))
  - Implemented level-triggered assist summon (`fzqi` consumption persisted across round resets), `ASSIST_GAMEPLAY_METHODS` (`attackUp`, `bisha`, `damping`, `endAct`, `endBisha`, `finish`, `move`, `moveToTarget`, `removeSelf`, `setApplyG`, `slowDown`), implicit `totalFrames - 1` termination, `ASSIST_PRESENTATION_METHODS`, and strict load-time validation rejecting unknown methods or orphan hitboxes.
  - Wired deterministic Assist `sha256` fingerprinting per match selection and lazy texture/atlas upload on `MatchLoading` (`unselected` assist atlases stay unloaded).
- **Batch 1 Conversion (`12` New Assists -> `14 / 37` Native)**: ([docs/ASSIST_BATCH_1.md](file:///home/giabaoqh/Projects/bvn-native/docs/ASSIST_BATCH_1.md))
  - Upgraded prior `2` (`kon`, `uryuu`) and added **`12` Batch 1 assists**: `gin`, `grimmjow`, `halibel`, `hinata`, `hiruko`, `ichigo_padipata`, `ino`, `jiraiya`, `kenpachi`, `obito_trueColors`, `starrk`, `suigetsu`, with `14` machine-readable parity reports (`generated/reports/assist_*_parity_report.json`).
  - `23` playable assists remain unported for `Phase 6B-2.2`: `byakuya`, `gaara`, `ichigo_hollow`, `ikkaku`, `itachi`, `kimimaro`, `madara`, `minato`, `nemu`, `orihime`, `rangiku`, `sai`, `sakura`, `shikamaru`, `shishio`, `soifon`, `temari`, `tenten`, `tsuchikage`, `tsunate`, `yachiru`, `yamamoto`, `yoruichi`.

---

## 2. Final Verification Results (Checkpoint Re-Verification)

| Check | Result | Scope / Key Output |
| --- | --- | --- |
| `cargo fmt --check` | **PASS** | Zero diffs |
| `cargo clippy --all-targets -j 1 -- -D warnings` | **PASS** | Zero warnings across all workspace targets |
| `cargo build --locked -j 1` & `--release --locked -j 1` | **PASS** | Clean debug and release builds |
| `cargo test -j 1` | **PASS (`238 / 238`)** | `68` test binaries (`0` failed, `0` ignored), including `14` tests in [tests/phase6b2_1_assists.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6b2_1_assists.rs) |
| Release `--synctest` & `--rollback-test` | **PASS** | `dist=2,4,6,8` converged identically (`hash=0x8b593ca8eaf15e70`, `snap_bytes=1904`, `snap_struct=1904`, `snap_heap=63`, `snap_json=4194`, `dup_entities=false`) |
| Canonical V13 Replay Verify | **PASS** | [tests/fixtures/bvn_3600f_replay_fixture_v13.json](file:///home/giabaoqh/Projects/bvn-native/tests/fixtures/bvn_3600f_replay_fixture_v13.json): `3600` frames (`12` checkpoints), `final_sim_hash=0xc6e768f5207a647d`, `final_checksum=0x90bc47ba14f86596e159305c8338bb36` (`V3–V12` intact) |
| Non-mutating Python `unittest` suites (`15` checks) | **PASS (`65 / 65`)** | `14` full non-mutating test modules (incl. `test_phase6b2_1.py` & `PYTHONPATH=tools` `test_package_linux_bundle.py`) + `test_ui_manifest_textures_font_and_mp3_sfx` (`test_phase4e::test_incremental_pipeline_skips_ui_when_unchanged` marked `NOT_RUN` to keep workspace cache immutable) |
| `python3 tools/validate_native_assets.py` | **PASS (`100 / 100 OK`)** | `65` characters + `19` stages + `14` assists + `audio/manifest` + `ui` |
| `validate_native_assets.py --check-completeness` | **65/65 chars, 19/19 stages, 14/37 assists** | Discloses `23` missing assists and `10/65` open `attacker_hitbox_integrity` fighter review flags |
| `audit_character_roster.py --strict` | **PASS** | `65` playable (`42` root + `7` dual + `11` sub + `5` old), `11` NPCs, `37` assists, `19` `doWanKai` + `2` internal stance edges |
| Baseline Dual-Process Network Suites (`5` scripts) | **PASS (`34 / 34`)** | `14` LAN + `5` `Noise_XX` + `5` ICE + `5` Invite/Reply + `5` Secure Fallback (`0` desyncs) |
| `tools/test_phase6b2_1_network.py` | **PASS (`6 / 6`)** | `3` LAN (`0x66dd4d0eec45105d`, `0x9bdb4084544897f4`, `0x208649a376f871c9`) + `3` `Noise_XX` Invite (`0x6effabb5a17b6d67`, `0x383370a822342082`, `0xe70eb66d7b7103a1`), `0` desyncs |
| Portable Preview `0.1.0-phase6b2.1` | **PASS** | Standalone `/tmp/bvn-native-0.1.0-phase6b2.1-engine` (`95M`, `--asset-root` V13 verify) & `/tmp/bvn-native-0.1.0-phase6b2.1` (`809M`, V13 verify, `--synctest`, `--internet-invite-test`, RTX 3050 Vulkan boot) |

---

## 3. Known Limitations & Pending Scope

- **`hit_cooldown = 6` Approximation**: Batch 1 uses a native cooldown throttle before per-activation target hit memory (`Assister.getCurrentHits` / `justHit`) arrives in `Phase 6B-2.2a` ([docs/KNOWN_ISSUES.md](file:///home/giabaoqh/Projects/bvn-native/docs/KNOWN_ISSUES.md)).
- **`23` Unported Assists**: Scheduled for `Phase 6B-2.2a` (`10`), `6B-2.2b` (`7`), and `6B-2.2c` (`6`) per [docs/PHASE6B_2_2_PLAN.md](file:///home/giabaoqh/Projects/bvn-native/docs/PHASE6B_2_2_PLAN.md).
- **`10 / 65` Fighter `attacker_hitbox_integrity` Review Disclosures Preserved**: `deidara`, `gaara`, `itachi`, `kakashi_kamui`, `konan`, `orochimaru`, `pain`, `sasuke_susanoo`, `starrk`, `uryuu_ginreigojiaku`.
- **External Acceptance Pending**: Interactive Wayland multi-window UI testing, Windows `x86_64` MSVC build check, and physical two-machine Internet/LAN playtests remain outside localhost CI.
