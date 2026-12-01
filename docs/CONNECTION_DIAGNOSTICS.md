# Connection Diagnostics Guide (Phase 5B-4)

## 1. Mục đích

Giúp người chơi và QA tự chẩn đoán lỗi kết nối LAN vật lý (đa card mạng, VPN, tường lửa, Wi-Fi client isolation, packet drop, RTT cao) mà **không** thu thập thông tin cá nhân không cần thiết và **không** gửi telemetry lên Internet.

Mã nguồn: [src/netcode/net_diag.rs](../src/netcode/net_diag.rs) và UI tại [src/ui/multiplayer.rs](../src/ui/multiplayer.rs) (`AppState::ConnectionDiagnostics`).

---

## 2. Thông số hiển thị (17 trường chẩn đoán)

- **Network Interfaces**: `local_ipv4_addresses` (phân loại `Ethernet`, `Wi-Fi`, `LAN`, `Virtual/VPN`, `Loopback`, tự động đánh dấu `*PREFERRED*`) kèm cảnh báo đa adapter / VPN.
- **Endpoints & Socket**: `selected_bind_address`, `local_udp_port`, `remote_endpoint`, `socket_state`.
- **Protocol & Session**: `handshake_status`, `lobby_state`, `ggrs_session_state`.
- **Latency & Counters**: `rtt_ms` (`None` → `N/A`), `packet_counters` (`udp_packets_sent`, `udp_packets_received`), `invalid_packet_counters` (`udp_malformed`, `udp_filtered`, `udp_oversized`, `discovery_malformed`, `discovery_incompatible`, `discovery_oversized`).
- **Simulation Telemetry**: `current_frame`, `confirmed_frame`, `prediction_window`, `rollback_count`, `max_rollback_distance`, `desync_count`.

---

## 3. Xuất báo cáo cục bộ

Trong màn hình **Multiplayer Menu -> Connection Diagnostics**, bấm `EXPORT JSON + TXT [E]` để lưu đồng thời 2 file cục bộ:
- Linux: `$XDG_CONFIG_HOME/bvn-native/diagnostics/connection_diag_<timestamp>.{json,txt}` (hoặc `~/.config/bvn-native/diagnostics/`)
- Windows: `%APPDATA%\bvn-native\diagnostics\connection_diag_<timestamp>.{json,txt}`
