# Internet P2P Architecture (Phase 5C-1)

## 1. Mục tiêu & Ràng buộc
- Kết nối trực tiếp P2P qua Internet (chi phí máy chủ **0 đồng**, không thuê VPS, không signaling server bắt buộc, không relay/TURN trả phí).
- Giữ nguyên **100% deterministic simulation core** (`MatchSimState`, `RollbackSnapshot`, `NetInput`, `RollbackGameHost`, `MatchConfig`).
- Tái sử dụng [LanLobbyRuntime](../src/netcode/lobby.rs) (`LobbyEnvelope`, `LobbySyncState`, Ready/Random/Rematch/StartMatchAck hardening từ Phase 5B-4) và `ggrs = "=0.13.0"` `P2PSession` qua trait trừu tượng dùng chung.

---

## 2. Phân tách các lớp (Separation of Concerns)

| Lớp | Trách nhiệm | Implementation Phase 5C-1 |
|---|---|---|
| **Peer Discovery & Exchange** | Trao đổi thông tin kết nối ban đầu | Out-of-band `PeerConnectionDescriptor` ([internet_peer.rs](../src/netcode/internet_peer.rs)) cho developer/test; UI friend code để sau |
| **Signaling** | Chưa cần server signaling | Manual descriptor `BVN5C1:` (5C-1) / `BVN5C2:` kèm ICE candidate & creds (5C-2) qua `--export-info` / `--peer-info` |
| **Connection Lifecycle** | State machine non-blocking (`Idle -> Preparing -> GatheringCandidates -> WaitingForPeerInfo -> CheckingConnectivity -> NominatingPair -> Connecting -> Authenticating -> Connected <-> Interrupted -> Failed/Disconnected`) | `InternetConnectionState` trong [internet_transport.rs](../src/netcode/internet_transport.rs) và [ice_session.rs](../src/netcode/ice_session.rs) |
| **Peer Authentication** | Xác thực định danh phiên & trao đổi khóa Diffie-Hellman | `Noise_XX_25519_ChaChaPoly_BLAKE2s` (`snow 0.10.3`) + pinning `PeerPublicIdentity` + prologue binding (bắt buộc pinning 2 chiều ở chế độ ICE `for_ice_mutual`) |
| **Secure Datagram Transport** | Mã hóa ChaCha20-Poly1305, AAD header, anti-replay `ReplayNonceWindow`, buffer bounds | `SecurePeerTransport` ([internet_transport.rs](../src/netcode/internet_transport.rs)) trên `DatagramIo`, demux STUN/ICE giữ consent qua `drive_ice_maintenance` |
| **Lobby Control Channel** | Room sync, Ready, `MatchConfigOffer`, `StartMatchAck`, Rematch | `LobbyControlTransport` -> `LanLobbyRuntime::host_new_with_transport` / `guest_connecting_with_transport` |
| **GGRS Gameplay Channel** | Unreliable/unordered encrypted UDP inputs & sync | `SecurePeerTransport: NonBlockingSocket<SocketAddr>` -> `BoxedGameplaySocket` -> `build_p2p_session_with_socket` |
| **NAT Traversal Integration** | STUN RFC 8489 & ICE RFC 8445 non-blocking trên single-owned socket (TURN giữ disabled) | `StunBindingGatherer` ([stun_client.rs](../src/netcode/stun_client.rs)), `IcePeerCoordinator` ([ice_session.rs](../src/netcode/ice_session.rs)), `stun-types = "2.0.5"`, `is = "0.12.1"` |

---

## 3. Lựa chọn công nghệ & Crate

| Crate được đánh giá | Phiên bản / License | Đánh giá & Quyết định |
|---|---|---|
| **`snow`** (**ĐÃ CHỌN**) | `0.10.3`, `Apache-2.0 OR MIT` | Pure Rust Noise Protocol Framework (`use-chacha20poly1305`, `use-curve25519`, `use-blake2`, `use-sha2`, `use-getrandom`, `std`). Không phụ thuộc CMake/OpenSSL/`aws-lc-rs` trên Windows MSVC hay Linux. Có **`StatelessTransportState`** nhận nonce tường minh cho datagram UDP mất gói/đảo thứ tự. |
| **`getrandom`** (**ĐÃ CHỌN**) | `0.4`, `MIT OR Apache-2.0` | CSPRNG hệ điều hành (`connection_id` ngẫu nhiên 64-bit, keygen via `snow`). Đã có sẵn trong lockfile của Bevy. |
| **`dimpl`** (Không chọn ở 5C-1) | `0.9.0`, `MIT OR Apache-2.0` | Sans-IO DTLS 1.2/1.3, mặc định kéo `aws-lc-rs` + `rcgen` X.509 chứng chỉ nặng hơn đáng kể khi chưa có SDP/ICE của Phase 5C-2. |
| **`webrtc-dtls`** (Không chọn) | `0.12.0` | Thiết kế xoay quanh `tokio` async runtime; không khớp vòng lặp sync non-blocking của Bevy `FixedUpdate` + `ggrs::NonBlockingSocket`. |
