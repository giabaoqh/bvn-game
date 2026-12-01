# Peer Connection Protocol & Out-of-Band Descriptor (Phase 5C-1)

Implementation: [src/netcode/internet_peer.rs](../src/netcode/internet_peer.rs) & [src/netcode/transport_abstraction.rs](../src/netcode/transport_abstraction.rs)

---

## 1. Mô hình Endpoint (`PeerEndpoint` & `TransportAddressSet`)

Phân tách tường minh bốn địa chỉ trong vòng đời kết nối:
- `bind_addr`: địa chỉ OS socket bind (ví dụ `0.0.0.0:7200` hoặc `127.0.0.1:7200`).
- `local_endpoint`: địa chỉ thực tế sau khi bind OS (port khác `0`).
- `remote_endpoint`: endpoint mục tiêu của peer; **từ chối tuyệt đối** `0.0.0.0`, port `0`, và IPv6 chưa hỗ trợ trong Phase 5C-1 (`LanTransportError::InvalidAddress` / `Ipv6NotSupported`).
- `validated_endpoint`: chỉ được gán sau khi `Noise_XX` hoàn thành xác thực định danh peer.

`PeerEndpoint` mở rộng hỗ trợ:
- `UdpIpv4(SocketAddr)` (LAN trực tiếp).
- `SecurePeer(Box<VerifiedPeerEndpoint>)` (gồm `connection_id`, local/remote/validated endpoints, `authenticated_peer_pubkey`, `SelectedTransportPath`, `local_candidates` / `remote_candidates` cho 5C-2).
- `PlannedPeerToken(String)`.

---

## 2. Manual Out-of-Band Peer Connection Descriptor (`BVN5C1:`)

Dành cho quy trình developer/test Phase 5C-1 trao đổi trực tiếp ngoài băng (copy/paste text hoặc file JSON) trước khi xây dựng mã phòng thân thiện ở phase sau:

| Trường | Ý nghĩa & Kiểm định |
|---|---|
| `protocol_version` | Bắt buộc khớp `INTERNET_CONN_PROTOCOL_VERSION = 1` |
| `build_compat` | Bắt buộc khớp `BUILD_COMPAT_ID` (`"bvn-native-0.1.0-phase5b1"`) |
| `sim_version` | Bắt buộc khớp `MATCH_STATE_VERSION = 3` |
| `input_protocol_version` | Bắt buộc khớp `INPUT_PROTOCOL_VERSION = 1` |
| `connection_id` | `u64` CSPRNG (`getrandom`), cấm bằng `0` |
| `role` | `Host` hoặc `Guest` |
| `endpoint` | Chuỗi IPv4 `ip:port` hợp lệ (không `0.0.0.0`, không port `0`) |
| `public_key_hex` | Khóa công khai X25519 (64 ký tự hex = 32 bytes) |
| `created_unix_s`, `expires_unix_s` | TTL giới hạn (`MAX_DESCRIPTOR_TTL_SECS = 86400`), từ chối descriptor quá hạn |
| `ice_candidates` | Danh sách candidate cho Phase 5C-2 |

- Giới hạn kích thước đầu vào tối đa `MAX_DESCRIPTOR_TEXT_BYTES = 4096` bytes **trước khi** parse JSON.
- **Tuyệt đối không** chứa khóa bí mật (`private_key`) và **không** chứa asset game.

---

## 3. Tích hợp LAN Lobby (`LanLobbyRuntime`)

`LanLobbyRuntime` ([src/netcode/lobby.rs](../src/netcode/lobby.rs)) hoạt động chung cho cả LAN và Internet thông qua `LobbyControlTransport`:
- `host_new_with_transport` & `guest_connecting_with_transport` **chặn hoàn toàn** việc tạo hoặc xử lý lobby nếu `is_ready_for_lobby() == false` (chưa xác thực Noise).
- Khi khớp cấu hình qua `MatchConfigOffer` / `MatchConfigAccept` / `StartMatch` / `StartMatchAck`, `take_gameplay_socket()` chuyển quyền sở hữu `SecurePeerTransport` thành `BoxedGameplaySocket` cho `build_p2p_session_with_socket`.
