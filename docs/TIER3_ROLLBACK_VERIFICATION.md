# BVN Native Online — Phase 6A-4.1 Tier 3 Rollback & Multiplayer Verification

Deterministic simulation, GGRS SyncTest, real dual-process UDP LAN, and encrypted `Noise_XX` Internet verification results for Phase 6A-4.1 ([tests/phase6a4_1_tier3_pilots.rs](../tests/phase6a4_1_tier3_pilots.rs), [tests/phase6a4_1_rollback.rs](../tests/phase6a4_1_rollback.rs)).

---

## 1. Snapshot Version `MATCH_STATE_VERSION = 6` & Fixtures

- **Bump Rationale**: Added `CancelWindows::bisha_air` and `hit_vo_overrides` hashing in `MatchSimState::state_hash()` plus structured conditional events in extracted `animations.json` (`naruto` `bs1`/`sbs`, `ichigo_bankai`, and Tier-3 pilots).
- **Historical Fixtures Untouched & Rejected**:
  - `tests/fixtures/bvn_3600f_replay_fixture.json` (`v3`: `0x79deff82a8ca4aa5`) -> strictly rejected
  - `tests/fixtures/bvn_3600f_replay_fixture_v4.json` (`v4`: `0x551261e5b8f78674`) -> strictly rejected
  - `tests/fixtures/bvn_3600f_replay_fixture_v5.json` (`v5`: `0x533e89b8348f37e3`) -> strictly rejected
- **Canonical `v6` Fixture**: `tests/fixtures/bvn_3600f_replay_fixture_v6.json` -> **`final_sim_hash = 0xf706d3b285be6c58`**, **`final_checksum = 0xb1fccf908b4218acc838aad5601c05fc`** (`12` checkpoints PASS).

---

## 2. GGRS `SyncTestSession` Matrix (`dist = 2, 4, 6, 8`)

| Matchup | Frames | Stage / Assists | Verified Result |
| --- | ---: | --- | :--- |
| `grimmjow` vs `renji` | `300` | `shuangji` / `kon`, `uryuu` | Bit-identical hashes & checksums (`dist = 2, 4, 6, 8`) |
| `deidara` vs `deidara_old` | `300` | `desert` / `kon`, `uryuu` | Bit-identical hashes & checksums (`dist = 2, 4, 6, 8`) |
| `naruto_hermit` vs `grimmjow` | `1800` | `shuangji` / `kon`, `uryuu` | Bit-identical hashes & checksums (`dist = 2, 4, 6, 8`) |
| `naruto_hermit` -> `naruto_kurama` vs `renji` | `3600` | `shuangji` / `kon`, `uryuu` | `doWanKai` transform + bit-identical (`dist = 2, 4, 6, 8`) |
| `deidara` vs `grimmjow` | `3600` | `desert` / `kon`, `uryuu` | Active proj/atk/assists + bit-identical (`dist = 2, 4, 6, 8`) |

---

## 3. Dual-Process 3600-Frame Real Socket Runs (`input-delay=2`)

- **Real 2-Process UDP LAN (`grimmjow` vs `renji`, `shuangji`, `3600`f)**:
  - Host & Guest converged identically at `target_hash = 0x4bc3fd1f5eab724d` (`confirmed = 3601`, `target_frame = 3599`, Guest `rollbacks = 7`, `max_dist = 6`, `desyncs = 0`, `dup_entities = false`).
- **Real 2-Process Encrypted `Noise_XX` Invite/Reply (`naruto_hermit` vs `deidara`, `desert`, `3600`f)**:
  - Invite (`1099` chars) / Reply (`1101` chars), `DirectUdpIpv4`: Host & Guest converged identically at `target_hash = 0x9c73e3567f2a49b0` (`confirmed = 3601`, `overhead_bytes = 46`, `desyncs = 0`, `dup_entities = false`).
- **Encrypted Fallback Recovery (`--internet-fallback-test`, `deidara` vs `grimmjow`, `desert`, `1200`f)**:
  - `PASS frames=1200 gen=2 path=Secure Virtual LAN hash=0xdf0a06d772ed2f8e` (`desyncs = 0`).
