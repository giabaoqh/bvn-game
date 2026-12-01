# Physical LAN Testing Procedure & Matrix (Phase 5B-4)

## 1. Môi trường & Giả định

- Giao thức LAN: Direct UDP (`PKT_KIND_HANDSHAKE = 0x01`, `PKT_KIND_GGRS = 0x02`, `PKT_KIND_LOBBY = 0x03`, `PKT_KIND_DISCOVERY = 0x04`).
- Chi phí máy chủ: **0 đồng**.
- Không tự sửa firewall, router hoặc yêu cầu quyền `root`/`Administrator`.

---

## 2. Xử lý sự cố mạng LAN vật lý phổ biến

1. **Nhiều card mạng / VPN / Adapter ảo**:
   - `enumerate_local_ipv4_interfaces()` phân loại `Ethernet > Wi-Fi > LAN > Virtual/VPN > Loopback`.
   - Tuyệt đối chia sẻ IP Ethernet/Wi-Fi nội bộ (ví dụ `192.168.1.56`), **không** chia sẻ IP VPN (`CloudflareWARP`, `wg*`, `waydroid0`, `docker0`).
2. **Router bật Client Isolation / AP Isolation**:
   - Hai máy cùng Wi-Fi không thấy nhau hoặc rớt 100% gói UDP → tắt AP/Client Isolation trên router hoặc kiểm thử qua dây Ethernet / chung AP nội bộ.
3. **UDP Broadcast bị chặn (`Discover LAN Rooms` trống)**:
   - Một số Wi-Fi chặn broadcast `255.255.255.255:7070`. Chuyển sang **Join LAN Room** nhập thủ công IPv4 của Host + Port (`7000`).
4. **Firewall chặn UDP đến**:
   - Người dùng tự cho phép tạm thời UDP port `7000` (Game) và `7070` (Discovery) trong firewall cá nhân khi test LAN.
5. **Chẩn đoán tại chỗ**:
   - Vào **Multiplayer Menu -> Connection Diagnostics**, bấm `REFRESH [R]` hoặc `EXPORT JSON + TXT [E]` để lưu báo cáo cục bộ vào `$XDG_CONFIG_HOME/bvn-native/diagnostics/` (`%APPDATA%\bvn-native\diagnostics\`).

---

## 3. Quy trình kiểm thử hai máy vật lý & Trạng thái hiện tại

| Scenario | Host OS | Guest OS | Trạng thái trên workspace hiện tại |
|---|---|---|---|
| **Scenario A** | Linux | Linux | **Pending Physical Acceptance** (môi trường hiện tại chỉ có 1 máy Linux) |
| **Scenario B** | Linux | Windows | **Pending Physical Acceptance** |
| **Scenario C** | Windows | Linux | **Pending Physical Acceptance** |
| **Scenario D** | Windows | Windows | **Pending Physical Acceptance** |

*(Lưu ý: Không giả lập kết quả máy vật lý khi chưa chạy trực tiếp trên 2 máy riêng biệt.)*

---

## 4. Manual Acceptance Checklist cho mỗi Scenario (A / B / C / D)

Thực hiện tuần tự trên 2 máy riêng biệt và đánh dấu `[x]` khi đạt:

- [ ] **1. Host tạo phòng**: `Online Multiplayer -> Host LAN Room`, xác nhận hiển thị đúng Physical LAN IPv4 (Ethernet/Wi-Fi), Bind `0.0.0.0:7000`, `Create Room`.
- [ ] **2. Guest tìm phòng (`Discovery`)**: `Discover LAN Rooms`, xác nhận thấy tên phòng + IP:Port của Host (không tự kết nối).
- [ ] **3. Manual IP Join**: Quay lại `Join LAN Room`, thử nhập sai/rỗng/0.0.0.0 kiểm tra thông báo lỗi rõ ràng, sau đó nhập đúng `<HOST_LAN_IP>:7000` (Port Bind `0`).
- [ ] **4. Đồng bộ chọn Character/Assist/Stage & Random**: Đổi nhân vật (kể cả Random), Assist P1/P2, Stage; kiểm tra revision tăng và cả 2 màn hình hiển thị **cùng 1 nhân vật**.
- [ ] **5. Ready System**: Bấm Ready rồi đổi Stage/Character → cả 2 bên tự reset về `NOT READY`; `START MATCH` chỉ mở khi cả 2 cùng `READY`.
- [ ] **6. Start Match & MatchLoading**: Host bấm `START MATCH`, cả 2 chuyển qua `MatchLoading -> InMatch` giữ nguyên kết nối UDP (`No rebind`, không kẹt nếu một máy load chậm hơn).
- [ ] **7. Gameplay Input Ownership & Rollback**: Máy Host chỉ điều khiển P1, máy Guest chỉ điều khiển P2; thử đánh/skill/bisha/assist trong 1–2 phút.
- [ ] **8. Network Overlay**: Bật/tắt qua `F1` và `Network Settings -> Show Overlay`, kiểm tra `RTT` thật, `Confirmed`, `Prediction`, `Rollbacks`, `Desync=0`.
- [ ] **9. Round & Match Completion**: Đấu hết Best-of-3 tới `MatchResult`.
- [ ] **10. Mutual Rematch & Return to Lobby**: Kiểm tra một bên bấm `REMATCH` chỉ hiện vote `Pending` ở đối phương; cả hai cùng bấm `REMATCH` mở `session_id` mới; trận tiếp theo test `RETURN TO ROOM LOBBY`.
- [ ] **11. Disconnect & Rejoin**: Đóng một máy hoặc bấm `LEAVE ROOM` / `Esc -> Q`; máy còn lại chuyển trạng thái an toàn và mở/vào lại phòng mới trên cùng port `7000` bình thường.
