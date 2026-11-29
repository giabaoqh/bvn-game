# Rollback Architecture — BVN Native Online (Phase 5A)

## 1. Tách biệt Simulation và Presentation
- **Simulation Core (`src/simulation/`, `src/combat/`, `src/animation/`)**:
  - Chạy tại `60 Hz` cố định (`SIMULATION_HZ = 60`), logic hoàn toàn deterministic bằng số nguyên / fixed-point Q24.8 (`FP_SCALE = 256`).
  - Không chứa handle GPU, Bevy `Entity`, `AudioSink`, `SystemTime`, `HashMap` hay `DefaultHasher`.
- **GGRS Rollback Layer (`src/netcode/`)**:
  - Dùng trực tiếp crate `ggrs = "=0.13.0"` (`sync-send`) thay vì `bevy_ggrs` để giữ simulation core độc lập hoàn toàn với Bevy ECS.
  - `RollbackSnapshot` (`Clone`, in-memory) gói `MatchSimState`, `prev_buttons: [u16; 2]` và `RollbackRoundState` để save/load mỗi frame không qua JSON serialization.

## 2. Luồng điều khiển GGRS
1. Thu thập `NetInput` (bitmask `u16` chỉ chứa trạng thái nút giữ) cho người chơi cục bộ.
2. Gọi `session.add_local_input(...)` và `session.advance_frame()`.
3. `RollbackGameHost::process_requests` xử lý đúng thứ tự `GgrsRequest`:
   - `SaveGameState`: tính FNV-1a/SplitMix64 checksum 128-bit và lưu `RollbackSnapshot` vào `GameStateCell`.
   - `LoadGameState`: khôi phục `RollbackSnapshot`, đặt `is_resimulating = true`, ghi nhận rollback distance.
   - `AdvanceFrame`: suy luận rising-edge `*_just_pressed` từ `prev_buttons ^ cur_buttons & cur_buttons`, chạy `MatchSimState::step_with_assists`, cập nhật `RollbackRoundState`, gắn cờ `(frame, is_resimulation)` cho audio events.

## 3. Chính sách Presentation Reconciliation
- **Audio**: `RollbackAudioReconciler` hỗ trợ `PredictWithResimSuppression` (phát ở lần thăm đầu, chặn phát lặp khi resimulate) và `ConfirmedOnly` (chỉ phát khi `frame <= confirmed_frame`).
- **Rendering & Outcomes**: `ConfirmedMatchOutcome` chỉ chốt KO, RoundResult và MatchResult khi frame đã được xác nhận (`frame <= confirmed_frame`). `inspect_entity_reconciliation` kiểm tra `next_entity_id` và tính duy nhất của `entity_id` cho projectile/assist sau rollback.
