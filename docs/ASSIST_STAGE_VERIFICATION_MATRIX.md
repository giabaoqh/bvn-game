# Assist × Stage Verification Matrix (Phase 6B-2.1)

Runner: `examples/assist_matrix.rs`. Report: `generated/reports/assist_stage_matrix.json`.

14 native assists × 19 playable stages = **266 cells**, `ichigo` (P1, owner) vs `naruto`, same per-cell checks as the fighter matrix (real summon, cost, ownership, ids, floor bound, removal frame, dual-run and snapshot-restore checksums).

| Status | Cells |
|---|---|
| PASS | 266 |
| FAIL | 0 |
| NOT_COVERED | 0 |
| INCOMPLETE | 0 |

`target_damaged`: 215/266. No damage: `kon` (19 stages), `starrk` (18), and 7 other assists only on `louding` and `senlin`. On those two stages the owner spawn position and stage bounds change the 160 px placement; the cause is not analysed further in this phase (informational only).

## Partial
The assist floor check uses `playerBottom`; multi-floor `FloorVO` contact for assists is not implemented (see `ASSIST_COMBAT_AND_COLLISION.md`). The matrix verifies only that an assist never goes below `playerBottom`.
