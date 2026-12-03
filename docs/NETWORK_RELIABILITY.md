# Network Reliability Audit & Condition Matrix (Phase 5B-4)

## 1. Các lỗi Lobby & Netcode đã phát hiện & khắc phục (5B-4A)

1. **`StartMatchAck` bị mất (Critical Race)**:
   - Trước đây Guest chuyển ngay sang `LobbyPhase::InMatch` khi nhận `StartMatch`, nếu gói `StartMatchAck` đầu tiên bị rớt, Host kẹt ở `StartingMatch`.
   - Đã sửa: Guest giữ trạng thái `LobbyPhase::StartingMatch` và retry `StartMatchAck` mỗi `120ms` cho tới khi Host phản hồi `StartMatchAck` (cả trong `RoomLobby` lẫn `poll_lan_loading_keepalive` trong `MatchLoading`) hoặc `LanUdpSocket::has_buffered_ggrs()` nhận được gói GGRS đầu tiên của Host.
2. **Mất gói `GuestSelection` / `ReadyState` đơn lẻ**:
   - Bổ sung `pending_guest_selection` và `pending_guest_ready` trên Guest: tự động retry theo revision hiện hành cho tới khi `LobbyState` từ Host phản hồi khớp trạng thái hoặc revision thay đổi.
3. **Double-increment `match_seed` khi Rematch**:
   - Trước đây Guest tự tăng `match_seed` lần thứ 2 sau khi đã nhận `sync_state` đã tăng từ Host. Đã sửa để Guest giữ nguyên `sync_state.match_seed` của Host.
4. **Mất `PostMatchResolution` (`Rematch` và `ReturnToRoom`)**:
   - `Rematch` dùng cơ chế xác nhận `StartMatchAck` 2 chiều với retry; `ReturnToRoom` lưu `last_returned_resolution` trên Host để resend ngay nếu Guest vẫn retry `RematchVote { ReturnToRoom }`.
5. **Bounded O(1) Sequence Window & Replay Buffer**:
   - Thay `HashSet<u64>` bằng `RemoteSeqWindow` (`u64` 64-bit sliding mask, chấp nhận out-of-order trong cửa sổ 64 gói, từ chối trùng/quá cũ) và giới hạn `resolved_rematch_sessions` tối đa `32` phần tử; giới hạn `MAX_BUFFERED_GGRS = 256`.
6. **Bug `PredictionThreshold` trong `run_p2p_simulated_pair` (`src/netcode/session.rs`)**:
   - Áp dụng đồng bộ fix từ Phase 5B-1.1 (`session.current_frame() > frame_before`) vào `step_simulated_peer` để harness giả lập không bỏ qua input dưới RTT cao (100–200ms).

---

## 2. Ma trận kiểm thử điều kiện mạng ([tests/phase5b_network_conditions.rs](../tests/phase5b_network_conditions.rs))

Tất cả chạy qua GGRS `P2PSession` + `SimulatedNetworkHub` (zero root, zero `tc`) và real UDP `127.0.0.1` sockets:

| Profile | Base Delay / RTT | Loss | Jitter / Reorder / Dup | Blackout | Input Delay | Kết quả xác nhận |
|---|---|---|---|---|---|---|
| `RTT_20ms_Loss0_Delay0` | 10ms / ~20ms | 0% | 2ms / 0% / 0% | — | 0 | Converged, 0 desyncs |
| `RTT_50ms_Loss1_Delay2` | 25ms / ~50ms | 1% | 6ms / 2% / 2% | — | 2 | Converged, 0 desyncs |
| `RTT_100ms_Loss3_Reorder10` | 50ms / ~100ms | 3% | 12ms / 10% / 5% | — | 2 | Converged, 0 desyncs |
| `RTT_150ms_Loss5_Dup15` | 75ms / ~150ms | 5% | 18ms / 12% / 15% | — | 2 | Converged, 0 desyncs |
| `RTT_200ms_Loss10_Delay4` | 100ms / ~200ms | 10% | 20ms / 15% / 10% | — | 4 | Converged, 0 desyncs |
| `TempInterruption_300msBlackout` | 25ms / ~50ms | 2% | 5ms / 5% / 5% | 1000–1300ms | 2 | Recovered & converged, 0 desyncs |
| Permanent Peer Drop (Real UDP) | Localhost | 100% after drop | — | Permanent | 2 | Clean `disconnected = true` + immediate port rebind |

---

## 3. Soak Test & Protocol Fuzzing Hygiene

- **Soak Test**: 3 chu kỳ liên tiếp Lobby → 180f GGRS `P2PSession` → `RematchVote` → rebind lại đúng cổng Host/Guest ban đầu, kiểm tra 0 entity trùng lặp và giải phóng port ngay lập tức sau ngắt kết nối.
- **Parser Validation**: Đã kiểm thử datagram magic sai, header cụt, gói > `MAX_UDP_PACKET_BYTES` / > `MAX_DISCOVERY_PACKET_BYTES`, packet kind lạ, wrong `session_id`, invalid enum/bincode, version mismatch, `MatchConfig` sai nhân vật/stage/assist, tuning ngoài giới hạn — không crash, không cấp phát không giới hạn.
- **Giới hạn bảo mật**: Cơ chế handshake / `session_id` trên LAN chỉ nhằm kiểm tra tương thích & phân tách session, **không** phải mã hóa/xác thực chống tấn công giả mạo trên Internet công cộng. Để bảo vệ traffic Internet P2P & Virtual LAN fallback, Phase 5C-1..5C-4 sử dụng `SecurePeerTransport` ([internet_transport.rs](../src/netcode/internet_transport.rs)) dùng `Noise_XX_25519_ChaChaPoly_BLAKE2s` + AAD header + `ReplayNonceWindow`, theo dõi gián đoạn/khôi phục (`ConnectionRecoveryTracker`: `interruption_count`, `recovery_duration_ms`, phân loại `TemporaryInterruption` vs `PeerApplicationExit` vs `PermanentDisconnect` vs `IcePathUnavailable`), và tách rõ thời gian chờ nhập mã thủ công (`1800s`) khỏi active ICE timeout (`12s`) ([tests/phase5c4_fallback.rs](../tests/phase5c4_fallback.rs)).
