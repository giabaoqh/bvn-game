# LAN Transport — BVN Native Online (Phase 5B-1)

## 1. Kiến trúc UDP Socket (`src/netcode/udp_transport.rs`)
- Sử dụng `LanUdpSocket` bọc `std::net::UdpSocket` (IPv4, `set_nonblocking(true)`) và triển khai `ggrs::NonBlockingSocket<SocketAddr>`.
- Hỗ trợ bind địa chỉ IPv4 tùy biến (`127.0.0.1:7000`, `0.0.0.0:7000`, hoặc `:0` ephemeral port cho test).
- Giới hạn kích thước gói tin `MAX_UDP_PACKET_BYTES = 2048`.
- Đóng socket tự động khi `LanUdpSocket` bị drop.

## 2. Xử lý lỗi & An toàn gói tin
- Từ chối IPv6 (`LanTransportError::Ipv6NotSupported`), địa chỉ sai định dạng (`InvalidAddress`), cổng đang bận (`PortInUse`), và gói vượt giới hạn (`PacketTooLarge`).
- Khi đã khóa session (`set_session_filter(session_id, peer_addr)`), mọi gói sai magic `BVN5`, sai loại gói, sai `src_addr`, sai `session_id` hoặc lỗi `bincode::deserialize` đều bị loại bỏ an toàn và ghi nhận vào `UdpSocketCounters` (`malformed_packets`, `filtered_packets`, `oversized_packets`).
- Không tự động mở port router hay thay đổi firewall hệ thống.
