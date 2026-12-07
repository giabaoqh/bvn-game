# BVN Native Online — Tier-3 Batch 3 Rollback & Multi-Process Verification (Phase 6A-4.3)

Deterministic GGRS SyncTest, dual-process UDP LAN, and encrypted `Noise_XX` Internet Invite/Reply verification across the newly converted Tier-3 matchups (`43` native variants, `MATCH_STATE_VERSION = 8`).

---

## 1. Multi-Distance GGRS SyncTest & Rollback (`tests/phase6a4_3_rollback.rs`)

- **Canonical `v8` Replay Fixture (`tests/fixtures/bvn_3600f_replay_fixture_v8.json`)**:
  - Verified `3600` frames (`12` checkpoints): `final_sim_hash = 0x855fa986a962b0a8`, `final_checksum = 0x059671026905dff03f5e56cd5cbfc933`, `features = ["assist_summon", "bisha_freeze", "projectile_active", "round_transition_2"]`.
  - First divergent checkpoint vs untouched `v7` fixture: frame `299` (`v7 = 9797506062903434897`, `v8 = 14435617749255393854`); `v3..v7` fixtures remain preserved and cleanly rejected (`UnsupportedVersion` / version mismatch).
- **Binary Self-Checks (`--synctest` / `--rollback-test`)**:
  - `check_dist = 2, 4, 6, 8` (`1800f`, `snap_bytes = 1944`): PASS (`hash = 0xfc70e3eb074f7a38`, `dup_entities = false`).
- **New Tier-3 Roster Rollback Suite (`synctest_convergence_across_distances_and_3600f_new_tier3_matchups`)**:
  - `obito vs pain @ shuangji` across `check_dist = 2, 4, 6, 8` (`1800f`, verifying `obito -> obito_trueColors` transform + `pain` attacker probes): PASS with zero divergence.
  - `ichigo_zero vs byakuya @ desert` (`check_dist = 2` vs `6`, `3600f`, verifying `ichigo_zero -> ogihci` transform): PASS with zero divergence.
  - `sasuke_susanoo_old vs lee_domen @ shuangji` (`check_dist = 2` vs `6`, `3600f`): PASS with zero divergence.

---

## 2. Release Dual-Process 3600f Network Verification (`./target/release/bvn-native`)

| Matchup | Stage | 3600f UDP LAN Hash | 3600f `Noise_XX` Invite/Reply Hash | Extra Checks (`300f`) |
| --- | --- | --- | --- | --- |
| `obito` vs `pain` | `shuangji` | `0xbe27750606ebeaf0` (`desyncs=0`) | `0xbe27750606ebeaf0` (`desyncs=0`) | `--internet-invite-test` PASS (`0xb5334340e61523b8`, `invite_len=1491`, `reply_len=1493`) |
| `ichigo_zero` vs `byakuya` | `desert` | `0x284616ff1cfb141c` (`desyncs=0`) | `0x284616ff1cfb141c` (`desyncs=0`) | `--internet-fallback-test` PASS (`0x5cde6a2847558779`, `gen=2`, `Secure Virtual LAN`) |
| `sasuke_susanoo_old` vs `lee_domen` | `shuangji` | `0x69d62cf5aebd2f41` (`desyncs=0`) | `0x69d62cf5aebd2f41` (`desyncs=0`) | — |

---

## 3. Multi-Cycle Resource Soak & RSS Plateau (`multi_cycle_resource_soak_and_rss_plateau`)

Executed `10` consecutive match/socket cycles across `50` character/assist configuration switches over all `43` loaded bundles (`120f` simulated steps + UDP loopback socket bind/close per cycle):
- **Cycle 1 (`5` switches)**: `VmRSS = 109,784 KiB`, `fds = 21`
- **Cycle 5 (`25` switches)**: `VmRSS = 110,340 KiB`, `fds = 21`
- **Cycle 10 (`50` switches)**: `VmRSS = 111,308 KiB`, `fds = 21`

RSS plateaus within `+1,524 KiB` (`~1.5 MiB`) once registries are resident and open file descriptors remain strictly constant (`21 -> 21 -> 21`), confirming zero socket or asset handle leaks.
