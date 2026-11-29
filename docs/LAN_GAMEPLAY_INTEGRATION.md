# LAN Gameplay Integration — BVN Native Online (Phase 5B-2)

## 1. Luồng trạng thái Bevy (`AppState`)
- `Boot -> AssetValidation`: Khi khởi chạy với `--lan-host --gui` hoặc `--lan-join --gui`, `LanGuiModeConfig` đưa ứng dụng vào `AppState::LanConnecting`.
- `AppState::LanConnecting` ([src/netcode/lan_gui.rs](file:///home/giabaoqh/Projects/bvn-native/src/netcode/lan_gui.rs)):
  - Chạy `HostHandshakeMachine` / `GuestHandshakeMachine` non-blocking trong `Update` (không block render thread).
  - Sau khi thỏa thuận `LanAgreedSession` (`MatchConfig`, `asset_fingerprint`, `session_id`), gọi `MatchLoadingState::prepare_for_config` và chuyển sang `AppState::MatchLoading`.
- `AppState::MatchLoading -> AppState::InMatch`:
  - `setup_lan_in_match` (`OnEnter(AppState::InMatch)`) khởi tạo `P2PSession` (`LanP2pDriver`) và `LanSessionRuntime`, xóa `LanHandshakeRuntime`.
  - Trong `FixedUpdate` (60 Hz), `step_lan_fixed_simulation` là nguồn điều khiển simulation duy nhất (`step_fixed_simulation` bị tắt khi `LanSessionRuntime` tồn tại).
- `AppState::LanDisconnected`:
  - Khi timeout, `Rejected`, `Disconnected`, hoặc `DesyncDetected`, dọn toàn bộ resource/entity trận đấu và hiển thị lý do rõ ràng kèm nút quay về `MainMenu`.
