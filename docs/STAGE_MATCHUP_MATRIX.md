# Full `65 × 19` Playable Fighter × Stage Matchup Matrix (`Phase 6B-1`)

- **Runner**: [examples/stage_matrix.rs](file:///home/giabaoqh/Projects/bvn-native/examples/stage_matrix.rs)
- **Machine Report**: [generated/reports/stage_roster_matrix.json](file:///home/giabaoqh/Projects/bvn-native/generated/reports/stage_roster_matrix.json)
- **Simulation Version**: `MATCH_STATE_VERSION = 12` (`60 Hz`, Q24.8 `FP_SCALE = 256`)

## 1. Summary Results

```json
{"FAIL": 0, "PASS": 1235, "frames": 300, "sim_version": 12, "total": 1235}
```

- Every combination across all `65` playable fighters × `19` playable stages (`1,235` ordered cells) ran `300` frames with scripted movement, jumps, `S+K` drop-through, skills, assists, and Bisha, serialized/restored a mid-match `RollbackSnapshot`, verified checksum identity against re-simulation from checkpoint (`0` replay divergences, `0` duplicate entity IDs), and verified zero out-of-stage boundary escapes.

## 2. Targeted Extended-Horizon Rollback & Dual-Process Matches (`600f–3600f`)

- **GGRS `SyncTestSession` (`tests/phase6b1_stages.rs`)**:
  - `sasuke_susanoo vs gaara @ woods` (`22` floors): `600f` across `dist = {2, 4, 6, 8}` converged identically (`0` divergence).
  - `ichigo vs naruto @ senlin` (`left=8, right=1607`, elevated spawn): `1800f` `dist = 4` vs `8` converged identically.
  - `gaara vs byakuya @ jingyantin` (`11` floors): `3600f` `dist = 2` vs `6` converged identically.
  - `kenpachi vs orihime @ jianchang` (`width=2047`): `1800f` `dist = 6` vs `2` converged identically.
- **Release `3600f` Dual-Process UDP LAN & `Noise_XX` Invite/Reply**:
  - `LAN 3600f`: `sasuke_susanoo vs gaara @ woods` (`0x5eb8cb57f08697f4`), `ichigo vs naruto @ senlin` (`0x727948b98667cbf7`), `kenpachi vs orihime @ jianchang` (`0x2448424bf4f9eae4`) — `0` desyncs.
  - `Noise_XX Invite/Reply 3600f`: `gaara vs byakuya @ jingyantin` (`0x5d8d6c81533117b8`), `yoruichi vs karin @ wenquan` (`0x948053db04ee71f5`), `lee vs kakashi_kamui @ louding` (`0x283b3ec8ebf7238f`) — `0` desyncs, `dup_entities=false`.
  - Built-in `--internet-fallback-test @ woods` (`600f`, `Secure Virtual LAN`, `0x8c5e242ec00e1676`) and `--internet-invite-test @ senlin` (`600f`, `0x7f88ae4543c57ffe`): PASS.
