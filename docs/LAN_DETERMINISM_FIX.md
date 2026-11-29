# LAN Determinism Fix — BVN Native Online (Phase 5B-1.1)

## 1. Triệu chứng ban đầu
Khi chạy hai OS process độc lập (`--lan-host` và `--lan-join`, `frames = 300`, `input_delay = 2`):
- Host (`rollbacks = 0`): `target_hash = 0xa942b7aa3cd53207`
- Guest (`rollbacks = 7`): `target_hash = 0xd3377593b297a849`
- `GGRS desyncs = 0` trên cả hai phía.

## 2. Nguyên nhân gốc (đã chứng minh bằng JSONL log)
1. So sánh log JSONL (`--diag-log`) từng frame giữa Host và Guest cho thấy **0 frame sai lệch** trên toàn bộ các frame đã chạy (`0..=298`), nhưng Guest chỉ chạy `AdvanceFrame` tới `frame = 298` (`max_frame = 298`), trong khi Host chạy tới `frame = 299`.
2. Kiểm tra mã nguồn `ggrs =0.13.0` (`src/sessions/p2p_session.rs::advance_rollback_frame`) cho thấy khi đạt ngưỡng `frames_ahead >= max_prediction` (`PredictionThreshold`), GGRS **không** trả về `Err(GgrsError::PredictionThreshold)` mà trả về `Ok(requests)` **không có `GgrsRequest::AdvanceFrame`** (chỉ chứa `SaveGameState` lặp lại ở cùng `current_frame`, ví dụ `frame = 8` lặp 8 lần trên Guest).
3. `LanP2pDriver::try_advance_frame` trước đây coi mọi `Ok(reqs)` là đã tiến 1 frame (`Ok(true)`), khiến `run_lan_headless_match` tăng `idx += 1` dù GGRS không tăng `session.current_frame()`. Kết quả là Guest kết thúc ở `idx = 300` khi mới mô phỏng tới `frame = 298`, và `LanMatchReport` fallback về `state_hash()` của `frame = 298`.

## 3. Khắc phục & Quy ước Frame thống nhất
- **Quy ước frame**:
  - `SaveGameState { frame: F }` lưu `RollbackSnapshot` **trước** khi thực thi `AdvanceFrame` cho frame `F`.
  - `AdvanceFrame` thực thi input frame `F`, cập nhật `sim.tick` (`F -> F + 1`) và `host.current_frame` (`F -> F + 1`).
  - `target_frame_hash` là `sim.state_hash()` **sau** khi `AdvanceFrame` cho `frame == target_frame` hoàn tất.
- **Sửa lỗi trong [lan_session.rs](file:///home/giabaoqh/Projects/bvn-native/src/netcode/lan_session.rs) và [rollback.rs](file:///home/giabaoqh/Projects/bvn-native/src/netcode/rollback.rs)**:
  - `try_advance_frame` kiểm tra `let advanced = self.session.current_frame() > frame_before;` — chỉ trả về `Ok(true)` khi GGRS thực sự tiến frame; nếu `advanced == false`, tăng `prediction_threshold_hits` và giữ nguyên `idx`.
  - `LoadGameState { frame }` xóa `target_frame_hash = None` nếu `frame <= target_frame` để không giữ hash predicted cũ sau rollback.
  - `run_lan_headless_match` chỉ kết thúc khi `idx >= inputs.len()`, `confirmed_frame() >= target_frame`, và `host.current_frame > target_frame` (kèm drain ngắn cuối trận); báo lỗi nếu `target_frame_hash` là `None`.
