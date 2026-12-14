# Assist × Fighter Verification Matrix (Phase 6B-2.1)

Runner: `examples/assist_matrix.rs` (`cargo run --release --example assist_matrix -- --frames 360 --jobs 6`).
Report: `generated/reports/assist_fighter_matrix.json`. `sim_version` 13.

## Scope
65 playable fighters (`generated/catalog/character_catalog.json`) × 14 native assists × 2 slots (P1 owner, P2 owner) = **1820 cells**, stage `shuangji`. Opponent `naruto` (`ichigo` when the fighter is `naruto`), placed 160 px in front of the owner.

## Per-cell checks
- Owner holds the assist key 3 frames from t=6; the summon must really happen, otherwise `NOT_COVERED`.
- No duplicate entity id (`inspect_entity_reconciliation`), at most one assist, correct owner.
- `fzqi` is 0 on the spawn tick (full cost).
- Assist never below `playerBottom`.
- Removal at `total_frames - 1` or at an explicit early `finish`/`removeSelf`, nothing else.
- Second independent run reproduces every per-frame rollback checksum; mid-run JSON snapshot restore reproduces the rest.

## Result
| Status | Cells |
|---|---|
| PASS | 1820 |
| FAIL | 0 |
| NOT_COVERED | 0 |
| INCOMPLETE | 0 |

`target_damaged` (informational, not a pass gate): 1560/1820. All 260 cells without damage are `kon` (130) and `starrk` (130). At 160 px with an idle defender these hit boxes do not produce a non-empty `Rectangle.intersection` (starrk: near HitVOs end at y=-21, the same y as low idle `bdmn` tops). Hit connection for every batch assist is proven separately in `tests/phase6b2_1_assists.rs::batch_activation_cost_spawn_lifecycle_and_hit` (distance sweep, two defenders).

## Not covered here
Air activation, assist hit while the defender is guarding, and interaction with fighter-owned attackers are exercised only by the scripted GGRS and network scenarios, not per cell.
