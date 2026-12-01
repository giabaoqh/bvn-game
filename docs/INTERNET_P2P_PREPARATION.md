# Internet P2P Preparation & Phase 5C Status (Zero-Server Cost)

> **Cập nhật Phase 5C-1**: Đã triển khai tầng kết nối Internet P2P trực tiếp được mã hóa & xác thực (`Noise_XX_25519_ChaChaPoly_BLAKE2s` qua `snow 0.10.3`) tại [internet_transport.rs](../src/netcode/internet_transport.rs) và [internet_peer.rs](../src/netcode/internet_peer.rs). STUN, TURN, ICE hole punching và signaling server vẫn chờ **Phase 5C-2**.

---

## 1. Kiến trúc tách lớp đã chuẩn bị

Xem traits tại [src/netcode/transport_abstraction.rs](../src/netcode/transport_abstraction.rs):

| Lớp | LAN (5B) | Internet trực tiếp (5C-1) | Mở rộng ở Phase 5C-2 (NAT / Signaling) | Không cần viết lại |
|---|---|---|---|---|
| **Endpoint (`PeerEndpoint`)** | `UdpIpv4(SocketAddr)` | `SecurePeer(VerifiedPeerEndpoint)` | `IceCandidate` / `PlannedPeerToken` | `MatchSimState`, `RollbackSnapshot` |
| **Endpoint Discovery (`RoomDiscoveryProvider`)** | `LanDiscoveryListener` (UDP broadcast) | `PeerConnectionDescriptor` (`BVN5C1:`) trao đổi ngoài băng | `CandidateGatherer` / Friend code | `CharacterSelection`, `ReadySystem`, HUD |
| **Control Channel (`LobbyControlTransport`)** | `PKT_KIND_LOBBY` trên `LanUdpSocket` | `INNER_LOBBY` trong Noise AEAD (`SecurePeerTransport`) | WebRTC / ICE DataChannel | `LobbySyncState`, `SelectionRevision` |
| **Gameplay Transport (`ggrs::NonBlockingSocket`)** | `LanUdpSocket` (`PKT_KIND_GGRS`) | `SecurePeerTransport` -> `BoxedGameplaySocket` | UDP hole-punched socket (STUN/ICE) | `ggrs::P2PSession`, `LanP2pDriver` |
| **Authentication** | Chưa có (chỉ compat handshake) | `Noise_XX` + `PeerIdentityKeypair` + `ct_eq` pinning | Authenticated ICE + session secret | Deterministic physics core |

---

## 2. Phân biệt khái niệm mạng Internet

- **Direct P2P (UDP Hole Punching)**: Hai peer nối trực tiếp IP:Port ngoài NAT. Chi phí server = 0 sau lúc bắt tay. **Không cam kết** nối được qua mọi loại NAT (ví dụ Symmetric NAT hai phía hoặc CGNAT khắt khe vẫn có thể thất bại).
- **Signaling**: Kênh trao đổi SDP / ICE candidate / IP:Port công khai ban đầu để hai peer biết nhau (có thể dùng room-code copy/paste miễn phí, hoặc signaling server tự host siêu nhẹ / public serverless miễn phí).
- **Relay (TURN)**: Trung gian chuyển tiếp dữ liệu gameplay khi cả hai peer không đục lỗ NAT được; tốn băng thông nếu tự host.

---

## 3. So sánh phương án chi phí 0 đồng cho Phase 5C

| Phương án | Chi phí server | Độ ổn định qua NAT | Độ phức tạp | Ghi chú |
|---|---|---|---|---|
| **STUN công khai miễn phí + Copy/Paste Room Code (Out-of-band)** | **0 đồng** | Tốt với Cone NAT; kém với Symmetric NAT đôi | Thấp | Người chơi gửi room code qua Discord/Zalo |
| **Self-host Signaling nhẹ (peer/VPS miễn phí tier hoặc LAN bridge) + ICE Direct P2P** | 0 đồng (miễn phí tier/cục bộ) | Tốt với Cone NAT; giới hạn nếu không có TURN | Trung bình | Khuyến nghị giai đoạn đầu 5C |
| **WebRTC DataChannel (`matchbox` / `webrtc-rs`) + Public STUN** | 0 đồng (chỉ cần signaling nhẹ) | Tương đương ICE; mượt trên cross-platform | Cao hơn UDP thô | Dễ mở rộng tới relay fallback sau này |
| **TURN Relay miễn phí / P2P VPN ngoài (tùy chọn người dùng)** | 0 đồng | Xuyên được cả Symmetric NAT | Thấp về code | Cần cảnh báo bảo mật khi dùng mạng ảo ngoài |
