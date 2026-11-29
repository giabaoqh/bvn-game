# Desync Diagnostics — BVN Native Online (Phase 5A)

## 1. Checksum & Phát hiện sai lệch
- `compute_rollback_checksum(&RollbackSnapshot) -> u128` ([src/netcode/checksum.rs](file:///home/giabaoqh/Projects/bvn-native/src/netcode/checksum.rs)) tính checksum FNV-1a + SplitMix64 và truyền vào `GameStateCell::save(frame, Some(snapshot), Some(checksum))`.
- Trong `P2PSession`, `DesyncDetection::On { interval: 1 }` đối chiếu checksum cục bộ và từ peer mỗi frame.

## 2. Báo cáo Desync (`DesyncDiagnosticReport`)
Khi nhận `GgrsEvent::DesyncDetected { frame, local_checksum, remote_checksum, .. }`, `DesyncDiagnosticReport::from_host` ([src/netcode/diagnostics.rs](file:///home/giabaoqh/Projects/bvn-native/src/netcode/diagnostics.rs)) ghi lại:
- `frame`, `sim_tick`, `local_checksum_hex`, `remote_checksum_hex`, `asset_fingerprint_hex`
- `next_entity_id`, `projectile_count`, `assist_count`
- Trạng thái P1/P2 (`state`, `hp`, `x_fp`, `y_fp`, `vx_fp`, `vy_fp`, `facing_right`, `anim_clip`, `anim_frame`)

## 3. Debug Overlay & Frame-by-Frame JSONL Log
- Debug HUD (`F1`) hiển thị thông số rollback qua `RollbackOverlayStats`.
- CLI `--lan-host` / `--lan-join` hỗ trợ `--diag-log <path.jsonl>` ghi từng `SaveGameState`, `LoadGameState`, `AdvanceFrame` và `WaitRecommendation` (`FrameDiagnosticRecord`) để đối chiếu từng frame giữa Host và Guest.
