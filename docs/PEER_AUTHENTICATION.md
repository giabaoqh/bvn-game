# Peer Authentication & Security Model (Phase 5C-1)

Implementation: [src/netcode/internet_peer.rs](../src/netcode/internet_peer.rs) & [src/netcode/internet_transport.rs](../src/netcode/internet_transport.rs)

---

## 1. Handshake & Mật mã

- **Pattern**: **`Noise_XX_25519_ChaChaPoly_BLAKE2s`** thông qua crate `snow = "0.10.3"` (không tự viết thuật toán mã hóa hay thiết kế giao thức mật mã mới).
- **Ký hiệu & Thuật toán**:
  - Trao đổi khóa: **X25519** (`use-curve25519`) cho cả khóa ephemeral (`e`) và static phiên (`s`).
  - Mã hóa xác thực (AEAD): **ChaCha20-Poly1305** (`use-chacha20poly1305`).
  - Băm & KDF: **BLAKE2s** (`use-blake2`, cùng `sha2` hỗ trợ).
  - Sinh ngẫu nhiên: OS CSPRNG (`getrandom 0.4` / `use-getrandom`).

---

## 2. Cơ chế xác thực danh tính 2 chiều

1. **Prologue Domain Separation (`build_noise_prologue`)**:
   - Cả Initiator (Guest) và Responder (Host) nạp cùng prologue vào Noise state trước `msg1`:
     `b"BVN-5C1|" || INTERNET_CONN_PROTOCOL_VERSION || connection_id || BUILD_COMPAT_ID || MATCH_STATE_VERSION || INPUT_PROTOCOL_VERSION`.
   - Mọi sai lệch `connection_id` hoặc phiên bản khiến transcript hash khác nhau và bước giải mã Noise tự động thất bại.
2. **Xác thực khóa công khai ngoài băng (Out-of-Band Pinning)**:
   - Guest nhận `PeerConnectionDescriptor` (`BVN5C1:` hoặc `BVN5C2:`) từ Host (qua kênh ngoài băng an toàn của người chơi) chứa `public_key_hex` của Host (`require_remote_pubkey_pin = true`).
   - Trong chế độ ICE Phase 5C-2 (`InternetTransportConfig::for_ice_mutual`), cả Host và Guest đều ghim khóa công khai đối phương từ descriptor đã trao đổi trước khi bắt tay Noise_XX, kết hợp với `ice_ufrag`/`ice_pwd` có Custom `Debug` redaction (`[REDACTED]`).
   - Sau `Noise_XX` msg2 (`<- e, ee, s, es`), bên khởi tạo đọc `hs.get_remote_static()` và so sánh **constant-time** (`PeerPublicIdentity::ct_eq`) với khóa công khai đã ghim. Nếu sai -> chuyển ngay sang `InternetConnectionState::Failed`.
   - Phía Host 5C-1 (direct non-ICE) vẫn hỗ trợ ghim khóa Guest 2 chiều (`--peer-info guest_desc.json` hoặc `--peer-pubkey <hex>`). Khi chưa ghim trước khóa Guest ở chế độ non-ICE, Host vẫn xác thực quyền sở hữu khóa ephemeral/static của Guest qua msg3 (`-> s, se`).
3. **Bảo vệ khóa bí mật**:
   - `PeerIdentityKeypair` không implement `Serialize`, tự động che `[REDACTED]` trong `Debug`, và thực hiện `write_volatile` xóa vùng nhớ private scalar trong `Drop`.
   - Tuyệt đối không ghi private key hay khóa phiên vào `SecureTransportMetrics`, diagnostic JSON/TXT hoặc logs.
4. **Tính tất định Simulation**:
   - Không đưa cryptographic key, nonce hay handshake randomness vào `MatchSimState` hay `RollbackSnapshot`.

---

## 3. Hạn chế bảo mật hiện tại (Security Limitations)

- **Chưa trải qua audit bảo mật độc lập** từ bên thứ ba (unit/integration tests cục bộ chỉ xác minh hành vi giao thức đã cài đặt).
- **Bảo mật kênh trao đổi Descriptor & Connection Code ngoài băng**: Toàn bộ độ tin cậy xác thực phụ thuộc việc người chơi trao đổi `PeerConnectionDescriptor` (`BVN5C1:`/`BVN5C2:`) hoặc Connection Code Phase 5C-3 (`BVN-INVITE1:`/`BVN-REPLY1:`) qua kênh ngoài băng không bị kẻ tấn công thay thế (nếu kẻ tấn công chỉnh được mã mời trước khi nhập vào máy Guest, nó có thể thay `public_key_hex` của mình). Cả `InviteOffer` và `InviteAnswer` đều REDACT `ice_pwd` / trường bí mật trong `Debug`, và Bevy UI ([src/ui/internet.rs](../src/ui/internet.rs)) không bao giờ tự đọc clipboard khi chưa có thao tác Paste tường minh và không ghi raw Invite/Reply code ra log.
- **Không hạ cấp Rematch hoặc Fallback sang LAN thuần**: Mọi kết nối qua `DirectLocalNetwork` hay `VirtualLan` fallback đều bắt buộc hoàn tất `Noise_XX` mutual authentication trên `SecurePeerTransport` và không chuyển sang `LanUdpSocket` không mã hóa. Trong `MatchResult`, tính năng **Secure Internet Rematch** ([INTERNET_REMATCH_SECURITY.md](INTERNET_REMATCH_SECURITY.md)) chỉ mở khi thu hồi được an toàn chính `SecurePeerTransport` (`SharedControlTransport` / `ReclaimableGameplaySocket` với nonce đơn điệu không đặt lại); nếu không thu hồi được an toàn, trò chơi từ chối Rematch và yêu cầu Invite mới.
- **Handshake Rate Limiting / Cookie DoS**: `Noise_XX` msg1 trên Host thực hiện một lần X25519 trên mỗi `connection_id` hợp lệ từ một source `SocketAddr` đang chờ; chưa có Stateless Retry Cookie (kiểu WireGuard Mac2) cho máy chủ công khai lưu lượng lớn, và khuyến cáo người chơi chỉ chia sẻ descriptor cho bạn bè tin cậy.
- **Chưa mã hóa đầu cuối toàn cục ở tầng UDP discovery**: LAN Discovery (`BVND`) vẫn giữ nguyên cho mạng nội bộ LAN tách biệt hoàn toàn khỏi `BVNS`.
