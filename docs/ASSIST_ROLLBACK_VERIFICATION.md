# Assist Rollback Verification (Phase 6B-2.1)

## Release CLI (`target/release/bvn-native`, `MATCH_STATE_VERSION = 13`)
| Command | Result |
|---|---|
| `--synctest 2,4,6,8` (1800f, ichigo+kon vs naruto+uryuu @ xianshi) | PASS, all distances `0x8b593ca8eaf15e70`, rollbacks 1797/1795/1793/1791, max_dist = d, `dup_entities=false` |
| `--rollback-test 2,4,6,8` | PASS, same hash |
| `--verify-replay-fixture tests/fixtures/bvn_3600f_replay_fixture_v13.json` | PASS, 12 checkpoints, `0xc6e768f5207a647d` / `0x90bc47ba14f86596e159305c8338bb36`, features `assist_summon, bisha_freeze, projectile_active, round_transition_2` |

Snapshot size 1904 bytes (struct), JSON 4194 bytes, peak resimulation 74 µs at d=8.

## Tests
- `tests/phase6b2_1_assists.rs::ggrs_synctest_covers_assist_spawn_cost_and_removal_frames`: every batch assist paired, d = 2, 4, 6, 8; final hash and 128-bit checksum equal a plain run; exactly 2 spawns; `rollback_count > 0`; `max_rollback_distance == d`.
- `snapshot_restore_mid_activation_is_bit_identical`: clone and JSON restore in the middle of an activation.
- `examples/assist_matrix.rs`: 2086 cells, each with dual-run and mid-run snapshot restore checksum equality.
- Existing rollback suites (`phase6a4_1_rollback`, `rollback_determinism`, tier pilots) pass on v13.

## SyncTest hash history (spec item 2)
| Phase | Hash | Stage used by `--synctest` |
|---|---|---|
| 6A-5.4 | `0x7e39dff817d025c9` | first registry stage with 2 bundles (`desert`, `shuangji`) |
| 6B-1 | `0xdebbfb0e6b0f8edd` | first stage in `map.xml` order = `xianshi` |
| 6B-2.1 | `0x8b593ca8eaf15e70` | `xianshi`, now pinned by id; `MATCH_STATE_VERSION` 13 |

Cause: `run_cli_synctest` took `stage_reg.stages.first()`. Phase 6B-1 added 17 stages and ordered the registry by `map.xml`, so the scenario silently changed stage. It is not a determinism regression: every phase converged across all distances. Evidence is the code path plus the 6A-5.4/6B-1 stage inventories; the old hashes cannot be recomputed now (no Git history, and v13 mixes the version into the hash). The stage is now pinned to `xianshi` (`src/main.rs`), so future registry growth cannot move the hash.

The 6B-2.1 change itself comes from v13 semantics (see `ASSIST_SYSTEM_ARCHITECTURE.md`) and the version byte in `state_hash`.

## Fixtures
V3–V12 fixtures unchanged (V12 SHA-256 unchanged, rejected with `fixture sim_version 12 != local 13`). V13 has the same inputs and config as V12 except `schema_version`; all checkpoints differ from frame 299 (version byte). Semantic divergence audit: `generated/reports/assist_v13_divergence.json` (first behavioural divergence f537, kon removed at frame 101 instead of 102).
