# Internet Encrypted UDP Transport (`SecurePeerTransport`)

Implementation: [src/netcode/internet_transport.rs](../src/netcode/internet_transport.rs)

---

## 1. Cấu trúc Wire Framing (`BVNS`)

Tách biệt hoàn toàn với LAN magic `BVN5` ([udp_transport.rs](../src/netcode/udp_transport.rs)):

### A. Handshake Packets (`PKT_NET_HS_INIT = 0x10`, `RESP = 0x11`, `FIN = 0x12`)
```text
Bytes 0..4   : Magic "BVNS"
Byte  4      : Packet Kind (0x10 | 0x11 | 0x12)
Bytes 5..13  : connection_id (u64 LE)
Bytes 13..17 : handshake_seq (u32 LE)
Bytes 17..   : Noise_XX handshake message bytes (<= 1024 bytes)
```

### B. Encrypted Transport Packets (`PKT_NET_ENCRYPTED = 0x20`)
```text
Outer Header (21 bytes — làm AAD cho ChaCha20-Poly1305):
  Bytes 0..4   : Magic "BVNS"
  Byte  4      : 0x20
  Bytes 5..13  : connection_id (u64 LE)
  Bytes 13..21 : explicit nonce (u64 LE, >= 1 monotonic)

AEAD Ciphertext (`Payload + 16B Poly1305 Tag`):
  Inner Byte 0    : inner_kind (`0x02 = GGRS`, `0x03 = Lobby`, `0x01 = Handshake`, `0x30 = Keepalive`, `0x31 = Disconnect`)
  Inner Bytes 1..9: active session_id (u64 LE)
  Inner Bytes 9.. : Payload (bincode GGRS `Message` hoặc `LobbyEnvelope`)
```

- **Overhead cố định**: `21 (outer) + 9 (inner) + 16 (Poly1305 tag) = 46 bytes/packet` (`+33 bytes` so với `BVN5` header 13 bytes trên LAN).
- **Giới hạn kích thước MTU**: `MAX_INTERNET_PACKET_BYTES = 1400 bytes` để tránh phân mảnh IPv4 qua Internet.

---

## 2. Chống Replay, Tampering & Giới hạn Bộ đệm

1. **AEAD trước Replay (`ReplayNonceWindow`)**:
   - Bên nhận luôn kiểm tra `StatelessTransportState::read_message_with_additional_data(nonce, &header_aad, ...)` **trước** khi cập nhật `ReplayNonceWindow`.
   - Kẻ tấn công giả mạo gói có `nonce = u64::MAX` không thể làm "nhiễm độc" cửa sổ trượt 64-bit vì chữ ký Poly1305 sai bị từ chối trước.
2. **Bảo toàn tính chất UDP cho GGRS**:
   - Không biến kênh gameplay thành reliable ordered stream gây head-of-line blocking; gói `INNER_GGRS` giải mã hợp lệ ở bất kỳ thứ tự nào trong cửa sổ `64` nonce đều giao thẳng cho `P2PSession`.
3. **Bounded Buffers**:
   - `MAX_BUFFERED_INTERNET_GGRS = 256`, `MAX_BUFFERED_INTERNET_LOBBY = 64`. Vượt quá giới hạn chỉ drop an toàn và tăng counter (`buffered_ggrs_drops`, `buffered_lobby_drops`), không tăng RAM vô hạn.

---

## 3. Vòng đời kết nối & Demux STUN/ICE (`InternetConnectionState`)

- Trạng thái non-blocking: `Idle` -> `Preparing` -> `GatheringCandidates` -> `WaitingForPeerInfo` -> `CheckingConnectivity` -> `NominatingPair` -> `Connecting` -> `Authenticating` -> `Connected` <-> `Interrupted` -> `Disconnected(reason)` / `Failed(reason)`.
- **Single-Socket Demux (`BVNS` vs STUN/ICE)**: Khi khởi tạo qua `IcePeerCoordinator::into_secure_transport`, `SecurePeerTransport` tiếp quản chính socket UDP đã STUN/ICE, vét bộ đệm `early_bvns` trước `recv_datagram`, và trong `handle_raw_datagram` tách gói STUN (`looks_like_stun_packet`) chuyển cho `IceAgent` đang đính kèm (`attach_ice_context` / `drive_ice_maintenance`) để duy trì consent kiểm tra đường truyền.
- Hỗ trợ `cancel()`, timeout bắt tay/mất tín hiệu (`DEFAULT_DISCONNECT_AFTER_MS = 5000`), và bounded retry (`DEFAULT_HANDSHAKE_RETRY_MS = 150`, `DEFAULT_MAX_HANDSHAKE_RETRIES = 40`). `InternetTransportConfig::for_ice_mutual` bật ghim khóa 2 chiều (`require_remote_pubkey_pin = true`).
