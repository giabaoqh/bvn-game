# GGRS Integration — BVN Native Online (Phase 5A)

## 1. Phiên bản & Cấu hình
- Crate: `ggrs = "=0.13.0"` với feature `sync-send`, `bytemuck = "1.21"`.
- `BvnGgrsConfig` ([src/netcode/rollback.rs](file:///home/giabaoqh/Projects/bvn-native/src/netcode/rollback.rs)): dùng cho `SyncTestSession` và `SimulatedNetworkHub` (`Address = NetPeerId`).
- `BvnLanGgrsConfig` ([src/netcode/lan_session.rs](file:///home/giabaoqh/Projects/bvn-native/src/netcode/lan_session.rs)): dùng cho cả UDP LAN (`LanUdpSocket`) và Internet P2P (`SecurePeerTransport` qua `BoxedGameplaySocket`, alias `BvnInternetGgrsConfig`), sử dụng `Address = SocketAddr` đã xác thực qua `build_p2p_session_with_socket`. Tái sử dụng hoàn toàn `NetInput`, `PredictRepeatLast`, `RollbackSnapshot` và `RollbackGameHost::process_requests<C>`.

## 2. Tham số Rollback Tuning (`RollbackTuningConfig`)
- `fps = 60` (`SIMULATION_HZ`)
- `input_delay = 2` (mặc định; hỗ trợ `0 / 2 / 4`)
- `max_prediction_window = 8`
- `check_distance = 2` (cho `SyncTestSession`, kiểm thử `2, 4, 6, 8`)
- `desync_detection_interval = 1` (`DesyncDetection::On { interval: 1 }`)

## 3. Xử lý cạn Prediction Window
- Trong `ggrs 0.13.0`, khi `frames_ahead >= max_prediction_window`, `P2PSession::advance_frame()` có thể trả về `Ok(requests)` **không chứa `AdvanceFrame`** thay vì `Err(GgrsError::PredictionThreshold)`.
- `LanP2pDriver::try_advance_frame` kiểm tra `session.current_frame() > frame_before` để phát hiện stall chính xác, không tăng `idx` hay làm mất input, đồng thời tiếp tục `poll_remote_clients()`.
