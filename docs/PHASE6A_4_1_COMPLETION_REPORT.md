# BVN Native Online — Phase 6A-4.1 Completion Report

Executive engineering report for **Phase 6A-4.1 — Advanced Combat Mechanics Foundation & Tier 3 Pilot Batch** (`0.1.0-phase6a4.1`).

---

## 1. Delivered Scope

1. **6A-4.1A — Determinism & Frame-0 Audit**:
   - Fixed `pending_enter_frame0` loop-wrap double-fire, spurious `"end_to_idle"` frame-0 idle trigger, and `cadence == 1` `.extend(...)` overwrite ([src/animation/mod.rs](../src/animation/mod.rs)).
   - Added dynamic `projectiles.json` empty-hitbox inspection in `app_state.rs` (`orochimaru`: `"Partial (empty SWF hitbox: zzz1, snake)"`; `deidara`: `"Partial (empty SWF hitbox: su)"`) while keeping legacy `deidara_old` cleanly selectable ([tests/phase6a4_1_registry_determinism.rs](../tests/phase6a4_1_registry_determinism.rs)).
2. **6A-4.1B — Full 35-Form Tier 3 Dependency Graph**:
   - Created [tools/generate_tier3_plan.py](../tools/generate_tier3_plan.py) -> `generated/catalog/tier3_dependency_plan.json` covering all `35` Tier-3 forms (`native = 8`, `remaining = 27`, strictly disjoint Phase 6A-4.2 batches; `minato` & `form_susanoo` excluded).
3. **6A-4.1C & D — Core Tier-3 Mechanics & Structured AS3 Conditional AST Extractor**:
   - Promoted `setBishaAIR`, `justHit`, `getTargetState`, and `targetInRange` cleanly to `Supported` (**`27` Supported / `3` Partial / `15` Unsupported**), plus `HitVoOverride` (`hurtType`/`isBreakDef`) and bounded (`MAX_CONDITION_EVAL_DEPTH = 16`) conditional AST evaluation across clip and attacker events (`PIPELINE_VERSION = "6A-4.1"`, `MATCH_STATE_VERSION = 6`, `bvn_3600f_replay_fixture_v6.json`).
4. **6A-4.1E & F — Tier 3 Pilot Conversion (`11 -> 16` Native Variants) & Rollback/Network Verification**:
   - Exported & converted `deidara`, `grimmjow`, `naruto_hermit`, `naruto_kurama`, and `renji` (SHA-256 bit-identical, `22/22 OK` bundle validation, `select.xml` `naruto_hermit`/`naruto_kurama` fix), passing multi-distance (`2,4,6,8`) 3600f GGRS SyncTest + dual-process UDP LAN & `Noise_XX` Invite/Reply.
5. **6A-4.1G — Release Profiling (`--perf-profile`) & Portable Bundle `0.1.0-phase6a4.1`**:
   - Release binary profiled cleanly (`asset_load_ms = 584.16 ms`, `sim_3600f_ns_avg = 571 ns/tick`, `canonical_3600f_ms = 42.78 ms`, `synctest_1200f_dist2_ms = 9.28 ms`, 3-match `Noise_XX` soak `0` desyncs, `rss_end = 119,828 KiB`, `fds = 21 -> 21`).
   - Packaged standalone bundle `/tmp/bvn-native-0.1.0-phase6a4.1` (`359M`) verified outside workspace with `--synctest`, `--verify-replay-fixture bvn_3600f_replay_fixture_v6.json`, and 4s Wayland RTX 3050 Vulkan boot.

---

## 2. Remaining Pending Acceptances (Honest Status)

- Manual 2-window interactive Wayland/Niri GUI acceptance.
- Physical LAN 2-machine verification (Ethernet/Wi-Fi).
- Real two-network Internet P2P acceptance ([REAL_INTERNET_ACCEPTANCE.md](./REAL_INTERNET_ACCEPTANCE.md)).
- Windows `x86_64` MSVC native build & deterministic verification.
- Original Flash Player runtime comparison (`Original Runtime Comparison Pending` per `AGENTS.md`).
