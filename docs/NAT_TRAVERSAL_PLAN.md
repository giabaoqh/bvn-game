# NAT Traversal Plan & Phase 5C-2 Preparation

Interface chuẩn bị sẵn trong: [src/netcode/transport_abstraction.rs](../src/netcode/transport_abstraction.rs) và [src/netcode/internet_peer.rs](../src/netcode/internet_peer.rs)

---

## 1. Giới hạn cố ý của Phase 5C-1

- Phase 5C-1 chỉ xác minh kết nối **trực tiếp** khi hai peer có thể liên lạc tới endpoint UDP của nhau (ví dụ localhost, LAN routable, hoặc môi trường không bị Symmetric NAT chặn).
- Phase 5C-1 **chưa** triển khai:
  - STUN client (`StunServerConfig::validate_5c1_disabled` chặn bật trong 5C-1).
  - ICE connectivity check / hole punching.
  - TURN relay.
  - UPnP, NAT-PMP hay tự động chỉnh router/firewall.

---

## 2. Interfaces đã chuẩn bị cho Phase 5C-2

| Thành phần (`transport_abstraction.rs`) | Vai trò trong Phase 5C-2 |
|---|---|
| `IceCandidate`, `IceCandidateKind` (`Host`, `ServerReflexive`, `PeerReflexive`, `Relay`) | Thu thập địa chỉ cục bộ và reflexive IP:Port từ STUN RFC 8489 |
| `StunServerConfig` | Cấu hình STUN server miễn phí công cộng / tự host (chi phí 0 đồng) |
| `CandidateGatherer` trait | Gathering không đồng bộ/non-blocking trước bước `Connecting` |
| `IceAgentPrep` trait | Trao đổi candidate, connectivity checks RFC 8445, nomination, NAT binding keepalive (`send_nat_keepalive`), và `relay_fallback_available` |
| `SelectedTransportPath` (`DirectUdpIpv4`, `DirectUdpIpv6Planned`, `IceHolePunched`, `RelayFallback`) | Gắn nhãn tuyến vận chuyển thực tế đã chọn trong `VerifiedPeerEndpoint` |
| `PeerConnectionDescriptor.ice_candidates` | Cho phép đính kèm nhiều ICE candidate ngay trong out-of-band descriptor hoặc friend code tương lai |

---

## 3. Hiện trạng Phase 5C-2 (STUN / ICE Hole Punching — Đã triển khai phần mềm)

1. Triển khai STUN Binding request non-blocking RFC 8489 ([src/netcode/stun_client.rs](../src/netcode/stun_client.rs), `stun-types = "2.0.5"`) trên chính socket UDP dùng cho game để thu thập `ServerReflexive` candidate, kèm `LocalTestStunServer` cho CI offline (chi phí 0 đồng; STUN ngoài loopback bắt buộc người dùng đồng ý tường minh qua `user_consented`).
2. Triển khai Sans-IO RFC 8445 ICE qua `is = "0.12.1"` ([src/netcode/ice_session.rs](../src/netcode/ice_session.rs)): trao đổi `BVN5C2:` candidate descriptor (`Host` + `ServerReflexive`), giải quyết 487 Role Conflict, chạy connectivity checks, giữ socket cố định + đệm `early_bvns` và bàn giao thẳng vào `SecurePeerTransport` (`Noise_XX` xác thực 2 chiều) và `LanLobbyRuntime`.
3. Người chơi sau Symmetric NAT kép / firewall chặn hole punching được thông báo rõ `DIRECT_P2P_UNAVAILABLE_MSG` (`"Direct P2P connection unavailable. Relay or virtual LAN fallback may be required."`). Xem chi tiết tại [STUN_INTEGRATION.md](STUN_INTEGRATION.md), [ICE_ARCHITECTURE.md](ICE_ARCHITECTURE.md), và [REAL_INTERNET_ACCEPTANCE.md](REAL_INTERNET_ACCEPTANCE.md).
