# Connection Handshake — BVN Native Online (Phase 5B-1)

## 1. Mục đích & Giới hạn
Handshake (`src/netcode/handshake.rs`) kiểm tra tính tương thích phiên bản và đồng bộ cấu hình trận đấu trước khi khởi tạo `ggrs::P2PSession`.
- **Lưu ý**: Đây là handshake kiểm tra tương thích & điều phối session, **không** phải cơ chế xác thực bảo mật (authentication/encryption).

## 2. Thông số đối chiếu (`LanHandshakeSpec`)
Hai peer bắt buộc khớp:
- `protocol_version` (`LAN_PROTOCOL_VERSION = 1`)
- `build_compat` (`BUILD_COMPAT_ID = "bvn-native-0.1.0-phase5b1"`)
- `sim_version` & `snapshot_version` (`MATCH_STATE_VERSION = 3`)
- `input_protocol_version` (`INPUT_PROTOCOL_VERSION = 1`)
- `simulation_hz` (`60`)
- `input_delay` (`2` mặc định) & `max_prediction_window` (`8` mặc định)
- `asset_fingerprint` (hash 64-bit canonical của nhân vật, stage, assist)
- `MatchConfig` hợp lệ (kiểm định qua `MatchConfig::validate_against_catalog`)
- `session_id` (`u64`)

## 3. Luồng gói tin
1. Guest gửi `JoinHello` -> Host.
2. Host kiểm tra tương thích cơ bản và gửi `HostOffer { spec }` (hoặc `Reject`).
3. Guest kiểm định toàn bộ `spec` + `MatchConfig` + `asset_fingerprint` rồi gửi `GuestAccept { session_id }`.
4. Host gửi `HostStartAck { session_id }` và khóa socket filter. Các gói lặp lại được xử lý idempotent, không khởi động session 2 lần.
5. Không truyền SWF, PNG, MP3 hay asset bundle qua mạng.

## 4. Liên kết với LAN Lobby Protocol (Phase 5B-3)
Khi kết nối qua UI Room Lobby ([LAN_LOBBY_PROTOCOL.md](LAN_LOBBY_PROTOCOL.md)), `LanHandshakeSpec` được đối chiếu trực tiếp thông qua cặp gói `MatchConfigOffer` / `MatchConfigAccept` / `StartMatch` / `StartMatchAck` trên kênh `PKT_KIND_LOBBY = 0x03`, rồi chuyển giao thẳng `LanUdpSocket` và `LanAgreedSession` cho `setup_lan_in_match`. Cơ chế CLI `--lan-host` / `--lan-join` vẫn sử dụng `PKT_KIND_HANDSHAKE = 0x01` độc lập và giữ nguyên tính tương thích.
