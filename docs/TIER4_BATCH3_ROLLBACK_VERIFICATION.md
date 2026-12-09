# BVN Native Online — Tier 4 Batch 3 Rollback & Multiplayer Verification

Deterministic SyncTest (`distances = 2, 4, 6, 8`), snapshot restoration, and Release dual-process network convergence across all 9 Batch-3 fighters (`MATCH_STATE_VERSION = 11`).

---

## 1. SyncTest Matchup Matrix ([tests/phase6a5_3_rollback.rs](../tests/phase6a5_3_rollback.rs))

Every Batch-3 matchup ran across `check_distance` `2`, `4`, `6`, and `8` with mid-match snapshot mutation/restore checks (`t % 120 == 10`) and entity ID duplication assertions:

| Matchup | Stage | Frames | SyncTest Distances | Result |
| --- | --- | ---: | --- | --- |
| `sasuke_susanoo vs starrk` | `desert` | `3600` | `2, 4, 6, 8` | **PASS** (`saw_stance3 = true`, `duplicate_ids_found = false`) |
| `itachi vs gaara_old` | `shuangji` | `1800` | `2, 4, 6, 8` | **PASS** (`duplicate_ids_found = false`) |
| `soifon vs temari` | `desert` | `1800` | `2, 4, 6, 8` | **PASS** (`duplicate_ids_found = false`) |
| `jiraiya vs mayuri` | `shuangji` | `1800` | `2, 4, 6, 8` | **PASS** (`duplicate_ids_found = false`) |
| `juggo vs sasuke_susanoo` | `desert` | `300` | `2, 4, 6, 8` | **PASS** (`saw_stance3 = true`, `duplicate_ids_found = false`) |

---

## 2. Release Dual-Process UDP LAN & Encrypted `Noise_XX` Matches

Executed with `./target/release/bvn-native` against deterministic GGRS `SyncTest` reference hashes (`0` desyncs, `dup_entities = false` across every peer):

| Transport | Matchup & Stage | Frames / Delay / Script | Converged Hash (Host = Guest = Ref) | Telemetry Highlights |
| --- | --- | --- | --- | --- |
| Localhost UDP LAN | `sasuke_susanoo vs starrk @ shuangji` | `3600f`, `d=0`, `stance` | `0xc876cda015223b22` | `p1_s3 = 1731`, Guest `rb = 335`, `max_dist = 8` |
| Localhost UDP LAN | `itachi vs gaara_old @ desert` | `3600f`, `d=2`, `default` | `0x0072a8b3e2f89527` | Guest `rb = 7`, `max_dist = 6` |
| Localhost UDP LAN | `soifon vs temari @ shuangji` | `3600f`, `d=2`, `default` | `0xbb91b2f559182d88` | Guest `rb = 7`, `max_dist = 6` |
| STUN/ICE + `Noise_XX` Invite/Reply | `sasuke_susanoo vs jiraiya @ desert` | `3600f`, `d=0`, `stance` | `0x8c2346522b4cb760` | `p1_s3 = 2031`, Host `rb = 308`, `invite = 1491 B` |
| STUN/ICE + `Noise_XX` Invite/Reply | `mayuri vs juggo @ shuangji` | `3600f`, `d=2`, `default` | `0x73568607924b870a` | `stun_served = 2`, `46 B` overhead |
| STUN/ICE + `Noise_XX` Invite/Reply | `starrk vs itachi @ shuangji` | `3600f`, `d=2`, `default` | `0xb1e650c479ad9c86` | `stun_served = 2`, `46 B` overhead |
| Secure Virtual LAN Fallback | `sasuke_susanoo vs itachi @ desert` | `300f`, `d=2`, `stance` | `0xdfe5552fb7044980` | `p1_s3 = 146`, `gen = 2` |
| `--perf-profile` 3-Cycle P2P Soak | `sasuke_susanoo vs starrk @ shuangji` | `3x` cycles (Rematch + `ReturnToRoom`) | `0x09021b2b49b8909f` (`3/3`) | `noise_connect = 255.96 ms`, `desyncs = 0`, `fds = 21->21` |
| Python Matrix Suite (`5` scripts) | Baseline dual-process suite | `34 / 34` runs | `0x3d1ba9d21c3733d4` (`3600f`) | `14` LAN + `5` Noise + `5` ICE + `5` Invite + `5` Fallback |
