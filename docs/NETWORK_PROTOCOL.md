# Network Protocol — BVN Native Online (Phase 5B-1)

## 1. Wire Framing (`BVN5`)
Mọi datagram UDP đều bắt đầu bằng header 13 bytes:
- Bytes `0..4`: Magic `b"BVN5"`
- Byte `4`: Packet kind (`0x01 = PKT_KIND_HANDSHAKE`, `0x02 = PKT_KIND_GGRS`, `0x03 = PKT_KIND_LOBBY`, `0x04 = PKT_KIND_DISCOVERY`)
- Bytes `5..13`: `session_id` hoặc `room_id` (`u64` little-endian)
- Bytes `13..`: Payload (`serde_json` cho handshake, `bincode` cho `ggrs::Message` và `LobbyEnvelope`; Discovery LAN sử dụng datagram `BVND` riêng trên `discovery_port`)

## 2. Player Role Mapping (`LanPlayerRole`)
- **Host**: `local_handle = 0` (P1), `remote_handle = 1` (P2).
- **Guest**: `remote_handle = 0` (P1), `local_handle = 1` (P2).
- Cả hai peer luôn mô phỏng cùng `MatchConfig` và thứ tự P1/P2; không hoán đổi P1/P2 trong `MatchSimState`.

## 3. Thống kê mạng (`LanNetworkStatsSnapshot`)
Lấy trực tiếp từ `P2PSession::network_stats(remote_handle)`:
- `rtt_ms`: Round-Trip Time (RTT, ms) do GGRS đo trên cửa sổ trượt 1 giây (hiển thị `N/A` khi `GgrsError::NotEnoughData`, **không** phải one-way latency và **không** tạo ping giả).
- `local_frames_behind`, `remote_frames_behind`, `send_queue_len`, `confirmed_frame`, `predicted_frames`, `rollback_count`, `max_rollback_distance`, `desync_count`.

## 4. Transport Counters, Bounds & Abstraction (Phase 5B-4 -> Phase 5C-1)
- `LanUdpSocket` ([src/netcode/udp_transport.rs](../src/netcode/udp_transport.rs)) giới hạn `MAX_BUFFERED_GGRS = 256` gói đến sớm và cung cấp `counters()` thống kê gói nhận/lọc/trùng/vượt kích thước.
- Lớp trừu tượng ([src/netcode/transport_abstraction.rs](../src/netcode/transport_abstraction.rs)) tách `LobbyControlTransport`, `RoomDiscoveryProvider`, `PeerEndpoint` (`UdpIpv4` / `SecurePeer` / `PlannedPeerToken`), và `TransportBackendKind` (`LanUdpDirect`, `InMemorySimulated`, `InternetSecureUdp`, `InternetIceUdp`, `InternetP2pPlanned`), kèm `StunServerConfig` / `TurnRelayConfig`.
- Phase 5C-1 & 5C-2 bổ sung wire framing mã hóa **`BVNS`** (`SecurePeerTransport`) dùng `Noise_XX_25519_ChaChaPoly_BLAKE2s` (`46B/packet`) và demultiplex sạch gói STUN RFC 8489 / ICE RFC 8445 (`looks_like_stun_packet`, header magic cookie `0x2112A442`) trên cùng socket UDP qua `IcePeerCoordinator`. Xem thêm [STUN_INTEGRATION.md](STUN_INTEGRATION.md) và [ICE_ARCHITECTURE.md](ICE_ARCHITECTURE.md).
- Phase 5C-3 bổ sung tầng signaling thủ công không máy chủ trung gian (`BVN-INVITE1:` / `BVN-REPLY1:` trong [src/netcode/manual_signaling.rs](../src/netcode/manual_signaling.rs)) bọc quanh `BVN5C2:`, nối trực tiếp vào `LanLobbyRuntime` (mã hóa `PKT_KIND_LOBBY` qua `BVNS`) -> `MatchLoading` keepalive -> GGRS `P2PSession` (`BVNS`). Xem [MANUAL_SIGNALING.md](MANUAL_SIGNALING.md) và [INTERNET_INVITATION_FLOW.md](INTERNET_INVITATION_FLOW.md).
- Phase 5C-4 bổ sung [connection_fallback.rs](../src/netcode/connection_fallback.rs) (`DirectIce`, `DirectLocalNetwork`, `VirtualLan`, `RelayOptional` unconfigured), `ReclaimableGameplaySocket` (`SharedControlTransport`) giữ nguyên `Noise_XX` và monotonic AEAD nonce xuyên suốt Rematch, cùng `ConnectionRecoveryTracker`. Xem [CONNECTION_FALLBACK.md](CONNECTION_FALLBACK.md) và [INTERNET_REMATCH_SECURITY.md](INTERNET_REMATCH_SECURITY.md).
