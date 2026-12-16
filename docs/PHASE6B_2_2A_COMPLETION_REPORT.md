# BVN Native Online — Phase 6B-2.2a Completion Report

**Phase**: `Phase 6B-2.2a — Assist Animation Transitions, Hit Memory, Healing & Defense Mechanics (14 -> 24 / 37)`  
**Portable Linux Preview Bundle**: `0.1.0-phase6b2.2a` (`813M` with local assets at `/tmp/bvn-native-0.1.0-phase6b2.2a`; `95M` engine-only at `/tmp/bvn-native-0.1.0-phase6b2.2a-engine`, binary `98,540,456` B stripped)  
**Asset Pipeline Version**: `PIPELINE_VERSION = "6B-2.2a"` (`ASSIST_PIPELINE_VERSION = "6B-2.2a"`)  
**Rollback State Version**: `MATCH_STATE_VERSION = 14` (canonical `V14` replay locked; historical `V3–V13` fixtures preserved untouched and cleanly rejected)

---

## 1. Phase 6B-2.1 Checkpoint Summary

Before implementing Batch 2a, the workspace Phase 6B-2.1 baseline (`V13`, `14/37` assists) passed full verification (`238/238` Rust tests, `65/65` non-mutating Python checks, `100/100` asset validation, `34/34` baseline + `6/6` Batch-1 network runs, zero broken links, portable `0.1.0-phase6b2.1` at `809M` / `95M`), and [docs/PHASE6B_2_1_COMPLETION_REPORT.md](file:///home/giabaoqh/Projects/bvn-native/docs/PHASE6B_2_1_COMPLETION_REPORT.md) was written.

---

## 2. Phase 6B-2.2a Mechanics & Conversion (`14 -> 24 / 37` Assists)

### Implemented Mechanics (Original AS3 Evidence)
- **`gotoAndPlay` (`AssisiterCtrler.gotoAndPlay`)** ([docs/ASSIST_TRANSITIONS_AND_GOTOANDPLAY.md](file:///home/giabaoqh/Projects/bvn-native/docs/ASSIST_TRANSITIONS_AND_GOTOANDPLAY.md)): label & numeric frame resolution (`AssistDef::resolve_frame_target`), synchronous target jump skipping remaining source-frame events and preventing trailing `anim_frame += 1` double-advance or unbounded loops.
- **`setHitTarget` & `setDirectToTarget` (`AssisiterCtrler.renderCheckTargetHit`, `setDirectToTarget`)** ([docs/ASSIST_HIT_TARGET_AND_DIRECT.md](file:///home/giabaoqh/Projects/bvn-native/docs/ASSIST_HIT_TARGET_AND_DIRECT.md)): `60 Hz` sensor rect detection (`check_rects_by_frame` in `AssistDef` & `extract_assists.py`) against alive opponent hurtboxes clearing checker/action on trigger, and facing-only target orientation (`a.facing_right = a.x_fp < opp_x`) without position mutation.
- **`justHit` & Per-Activation Hit Memory (`AssisiterCtrler.justHit`, `FighterMcCtrler.doDefenseHit`)** ([docs/ASSIST_JUSTHIT_AND_HIT_MEMORY.md](file:///home/giabaoqh/Projects/bvn-native/docs/ASSIST_JUSTHIT_AND_HIT_MEMORY.md)): `AssistEntityState::hit_records: Vec<AssistHitRecord>` hashed in `state_hash()`, paired with active target `last_hurt_hit_id`/`last_defense_hit_id` and distinct `BeHitOutcome::GuardBroken`, preventing cross-player or cross-summon hit leakage.
- **`addHp` & `defenseUp` (`BaseGameSprite.addHp`, `FighterBuffCtrler.defenseUp`, `BaseGameSprite.loseHp`)** ([docs/ASSIST_HEAL_AND_DEFENSE_BUFF.md](file:///home/giabaoqh/Projects/bvn-native/docs/ASSIST_HEAL_AND_DEFENSE_BUFF.md)): AVM2 `Trait_Const` parsing (`tsunate.ADD_HP = 7.5`) in [tools/assist_abc.py](file:///home/giabaoqh/Projects/bvn-native/tools/assist_abc.py), deterministic `hp_frac_fp` accumulator (`8 × 7.5 = 60` HP, clamped to `hp_max`, no KO resurrection), and `buff_defense_bonus_pct` / `buff_defense_ticks_left` (`(100 - bonus).clamp(10, 100)`, refresh without stacking, cleared on `reset_sim_for_next_round`).

### Version Bump (`13 -> 14`) Justification
- Adding `FighterSimState::{buff_defense_bonus_pct, buff_defense_ticks_left, hp_frac_fp}` and `AssistEntityState::{hit_target_checker, hit_target_action, hit_records}` into `MatchSimState::state_hash()` changes snapshot serialization and frame-0 hashes while leaving all `V13` combat checkpoints (`p1_hp`, `p2_hp`, `round_number` across `12` checkpoints) identical (`V13 vs V14 gameplay checkpoints identical: True`). `V3–V13` fixtures remain untouched on disk and rejected across replay, LAN handshake, ICE/Invite descriptor, Discovery beacon, Lobby envelope, and Noise prologue.

### Batch 2a Converted Assists (`10`)
`ichigo_hollow`, `yachiru`, `nemu`, `ikkaku`, `tsunate`, `tsuchikage`, `minato`, `kimimaro`, `sakura`, `shishio` ([docs/ASSIST_BATCH_2A.md](file:///home/giabaoqh/Projects/bvn-native/docs/ASSIST_BATCH_2A.md), `10` parity reports in `generated/reports/assist_*_parity_report.json`, `10` `docs/ASSIST_*_NATIVE_PORT.md` docs).

---

## 3. Final Verification Results

| Check | Result | Scope / Key Output |
| --- | --- | --- |
| `cargo fmt --check` | **PASS** | Zero diffs |
| `cargo clippy --all-targets -j 1 -- -D warnings` | **PASS** | Zero warnings across all targets |
| `cargo build --locked -j 1` & `--release --locked -j 1` | **PASS** | Clean debug + release builds |
| `cargo test -j 1` | **PASS (`247 / 247`)** | `69` binaries (`0` failed, `0` ignored), incl. `9` tests in [tests/phase6b2_2a_assists.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6b2_2a_assists.rs) |
| Release `--synctest` & `--rollback-test` | **PASS** | `dist=2,4,6,8` converged identically (`hash=0xaac014593b761f53`, `snap_struct=1920`, `snap_heap=63`, `snap_json=4335`, `dup_entities=false`) |
| Canonical `V14` Replay Verify | **PASS** | [tests/fixtures/bvn_3600f_replay_fixture_v14.json](file:///home/giabaoqh/Projects/bvn-native/tests/fixtures/bvn_3600f_replay_fixture_v14.json): `final_sim_hash=0xbd8adecdca48b14a`, `final_checksum=0xad58e11d5bc63b6cdffc122535fe48f4` (`V3–V13` untouched) |
| `2×` SHA-256 Batch-2a Reproducibility | **PASS** | `40 / 40` generated assist files (`0` diffs); `kon` / `gin` unchanged in `test_phase6b2_1.py` |
| Python non-mutating `unittest` (`15` modules + `test_phase4e`) | **PASS (`72 / 72`)** | Includes [tools/test_phase6b2_2a.py](file:///home/giabaoqh/Projects/bvn-native/tools/test_phase6b2_2a.py) (`7/7 OK`); `test_phase4e::test_incremental_pipeline_skips_ui_when_unchanged` `NOT_RUN` (cache safety) |
| `python3 tools/validate_native_assets.py` | **PASS (`110 / 110 OK`)** | `65` chars + `19` stages + `24` assists + `audio/manifest` + `ui` |
| `validate_native_assets.py --check-completeness` | **24 / 37 assists** | Discloses `13` pending assists (`6B-2.2b`/`2.2c`) and `10/65` open fighter `attacker_hitbox_integrity` review disclosures |
| `audit_character_roster.py --strict` | **PASS** | `65` playable fighters, `11` NPCs, `37` assists, `19` `doWanKai` + `2` stance edges |
| `examples/assist_matrix.rs --frames 360 --jobs 6` | **PASS (`3,576 / 3,576`)** | `3,120 / 3,120` `fighter_assist` (`2,468` hit) + `456 / 456` `assist_stage` (`336` hit), `0 FAIL`, `0 NOT_COVERED`, `0 INCOMPLETE` |
| Dual-Process Network Suites (`7` scripts, `3600f`) | **PASS (`49 / 49`)** | `34/34` baseline + `6/6` Batch-1 + `9/9` Batch-2a (`4` LAN + `4` Noise Invite + `1` Secure Fallback), `0` desyncs |
| Release `--perf-profile` | **PASS** | `assets=213.21ms`, `sim_3600f_ns_avg=1426`, `synctest_1200f=12.78ms`, `fds 29->29`, `rss_peak=315368 KiB`, 3-match Encrypted P2P Rematch/ReturnToRoom `0` desyncs (`0x3112364361d6073d`) |
| Portable Preview `0.1.0-phase6b2.2a` | **PASS** | Verified standalone V14 replay (`95M` engine + `813M` full), `--synctest`, `--internet-invite-test`, and 5s Wayland boot |

---

## 4. Next Steps (`6B-2.2b` & Remaining Disclosures)

- **`13` Pending Playable Assists**: `7` Batch-2b targets (`soifon`, `rangiku`, `gaara`, `tenten`, `sai`, `madara`, `shikamaru`) documented in [docs/PHASE6B_2_2B_PLAN.md](file:///home/giabaoqh/Projects/bvn-native/docs/PHASE6B_2_2B_PLAN.md), followed by `6` Batch-2c targets (`orihime`, `yamamoto`, `byakuya`, `temari`, `itachi`, `yoruichi`).
- **`10 / 65` Fighter `attacker_hitbox_integrity` Review Flags**: Preserved honestly without suppression.
- **External Acceptance Pending**: Interactive Wayland multi-window GUI checks, Windows `x86_64` MSVC build verification ([tools/build_windows.ps1](file:///home/giabaoqh/Projects/bvn-native/tools/build_windows.ps1) bumped to `0.1.0-phase6b2.2a`), and physical 2-machine LAN/Internet P2P playtests remain outside localhost CI.
