# BVN Native Online — Tier 3 Batch 2 Rollback & Socket Multiplayer Verification

Rollback determinism and live dual-process socket verification for Phase 6A-4.2 (`MATCH_STATE_VERSION = 7`).

---

## 1. Snapshot Versioning & Historical Fixture Integrity

- **`MATCH_STATE_VERSION = 7`** adds continuous `MoveTargetState` and projectile `follow_target_x/y` fields into `state_hash()` and `RollbackSnapshot`.
- Historical canonical fixtures stay untouched on disk and are explicitly rejected cleanly against local `v7`:
  - `tests/fixtures/bvn_3600f_replay_fixture.json` (`v3` != `7`)
  - `tests/fixtures/bvn_3600f_replay_fixture_v4.json` (`v4` != `7`)
  - `tests/fixtures/bvn_3600f_replay_fixture_v5.json` (`v5` != `7`)
  - `tests/fixtures/bvn_3600f_replay_fixture_v6.json` (`v6` != `7`)
- New canonical `v7` fixture ([tests/fixtures/bvn_3600f_replay_fixture_v7.json](../tests/fixtures/bvn_3600f_replay_fixture_v7.json)):
  - `PASS: 3600 frames verified (12 checkpoints)`
  - `final_sim_hash = 0x47f6f23849c5a55f`
  - `final_checksum = 0xe72d8c89702f27180fa3717c6644c6ea`

---

## 2. Multi-Distance GGRS SyncTest & 6 New Rust Suites

- [tests/phase6a4_2_rollback.rs](../tests/phase6a4_2_rollback.rs):
  - `kenshin vs ogihci @ shuangji` (`1800f`, `doWanKai` + `moveTarget`) converged identically across `dist = 2, 4, 6, 8`.
  - `toushirou vs ulquiorra @ desert` (`3600f`, `dist = 2` vs `6`): identical convergence.
  - `sasuke vs rukia @ shuangji` (`3600f`, `dist = 2` vs `8`): identical convergence, `0` duplicate entities.
- CLI `--synctest` & `--rollback-test`: `dist = 2, 4, 6, 8` (`1800f`, `snap_bytes = 1896`, `dup_entities = false`) converged at `0x8494df57109bc8f7`.

---

## 3. Live Dual-Process Socket Verification (`target/release/bvn-native`)

- **2-Process UDP LAN (`3600f`)**:
  - `kenshin vs ogihci @ shuangji`: Host, Guest & Ref converged identically (`hash = 0x1327a1ed197d0df6`).
  - `toushirou vs ulquiorra @ desert`: Host, Guest & Ref converged identically (`hash = 0xf5233804a7c2ad32`).
- **2-Process Encrypted `Noise_XX` Invite/Reply (`3600f`, Local STUN)**:
  - `sasuke vs rukia @ shuangji`: Host, Guest & Ref converged identically (`hash = 0x4b9050d10e4e9bc4`).
  - `rukia vs kenshin @ desert`: Host, Guest & Ref converged identically (`hash = 0xff9691edf11b03ab`).
- **Encrypted Fallback & 3-Rematch Soak**:
  - `--internet-fallback-test --frames 300 --p1 ogihci --p2 sasuke --stage shuangji`: `PASS`, `path=Secure Virtual LAN`, `gen=2`, `desyncs=0`, `hash=0x95b46fdcd7c73dd5`.
  - `--perf-profile --p1 kenshin --p2 rukia --stage desert`: 3 consecutive encrypted matches (`Match 1 -> Secure Rematch -> Match 2 -> ReturnToRoom -> Match 3`), `desyncs=0`.
