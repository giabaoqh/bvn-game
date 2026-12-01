# LAN GUI Testing — BVN Native Online (Phase 5B-2)

## 1. Khởi chạy 2 cửa sổ LAN trên localhost
Có thể chạy qua `cargo run` hoặc chạy trực tiếp executable `./target/debug/bvn-native` (tự động resolve `generated/` & `imported/`, hoặc truyền `--asset-root <dir>` / `BEVY_ASSET_ROOT`):

Terminal 1 (Host — điều khiển P1):
```bash
./target/debug/bvn-native --lan-host --gui --bind 127.0.0.1:7000 --p1 ichigo --p2 naruto --stage shuangji --p1-assist kon --p2-assist uryuu
```
Terminal 2 (Guest — tự động nhận `MatchConfig` từ Host, điều khiển P2):
```bash
./target/debug/bvn-native --lan-join --gui --bind 127.0.0.1:7001 --peer 127.0.0.1:7000
```

## 2. Manual Acceptance Checklist (Wayland/Niri)
1. Cả hai cửa sổ mở với tiêu đề `LAN Host (P1)` và `LAN Guest (P2)`, vượt qua `LanConnecting -> MatchLoading -> InMatch`.
2. Sau khi banner `Synchronizing with LAN peer...` biến mất, nhấn `A`/`D`/`J`/`U`/`I`/`O` ở từng cửa sổ: Host chỉ điều khiển P1, Guest chỉ điều khiển P2, cả hai màn hình hiển thị khớp nhau.
3. Nhấn `F1` để kiểm tra `Rollback[LAN ...]` hiển thị RTT thật (`ms RTT` hoặc `N/A`), `Conf`, `Pred`, `RBs`, `Sum`, `Desync=0`.
4. Nhấn `Esc` trên một cửa sổ mở local overlay (`Q = Leave Match`) hoặc đóng một cửa sổ: cửa sổ còn lại chuyển sang `LanDisconnected` an toàn và nhấn `Enter`/`Esc` về `MainMenu` không crash.

---

## 3. Khởi chạy từ Main Menu UI (Phase 5B-3 — Không cần CLI flags)

1. Mở 2 cửa sổ ứng dụng độc lập: `./target/debug/bvn-native` (cửa sổ A và cửa sổ B).
2. Cửa sổ A (Host): `MainMenu -> ONLINE MULTIPLAYER -> HOST LAN ROOM`:
   - Kiểm tra hiển thị **Detected Local LAN IPv4**, **Bind Address** (`0.0.0.0` vs `127.0.0.1`), **Port** (`7000`), **Input Delay** (`2`), **Max Prediction** (`8`), và nút **Copy Share Address**.
   - Nhấn **CREATE ROOM & WAIT FOR GUEST** để vào `RoomLobby`.
3. Cửa sổ B (Guest): `MainMenu -> ONLINE MULTIPLAYER -> DISCOVER LAN ROOMS` (hoặc `JOIN LAN ROOM`):
   - Trong `DiscoverRooms`: xác nhận phòng của Host xuất hiện (không tự kết nối), nhấn nút `[JOIN]` tương ứng (hoặc nhập `127.0.0.1` / LAN IP trong `JoinRoom`).
   - Kiểm tra khả năng Cancel Connection nếu Host chưa sẵn sàng hoặc nhập sai IP (`0.0.0.0` bị chặn với thông báo rõ).
4. Trong `RoomLobby`:
   - Xác nhận P1 (Host) và P2 (Guest) đổi Character (kể cả Random) / Assist / Stage / Rules đồng bộ trên cả hai màn hình; mỗi thay đổi reset cả hai nút `READY` về `NOT READY`.
   - Nút `START MATCH` bị khóa cho đến khi cả hai cùng `READY`.
   - Khi Host nhấn `START MATCH`: cả hai chuyển mượt qua `MatchLoading -> InMatch` giữ nguyên kết nối UDP vào GGRS `P2PSession`.
5. Kết thúc Best-of-3 (`MatchResult`):
   - Một bên nhấn `REMATCH (NEEDS BOTH)` chỉ đánh dấu vote của bên đó (`Pending` bên kia) và **không** tự reset trận.
   - Khi cả hai nhấn `REMATCH`: mở `session_id` mới qua `MatchLoading -> InMatch`.
   - `RETURN TO ROOM LOBBY` quay lại `RoomLobby` giữ phòng; `LEAVE ROOM` / `MainMenu` đóng socket sạch sẽ.

---

## 4. Connection Diagnostics & Kiểm thử 2 máy vật lý (Phase 5B-4)
- Từ `MultiplayerMenu`, mở `CONNECTION DIAGNOSTICS` để kiểm tra danh sách network adapter (Ethernet / Wi-Fi / VPN / Virtual / Loopback), cảnh báo bind `0.0.0.0` và nút xuất báo cáo chẩn đoán cục bộ (JSON + TXT).
- Trong `HostRoom`, nút `Refresh Interfaces` cập nhật danh sách adapter trực tiếp và hiển thị cảnh báo nếu IP mặc định nằm trên dải VPN/Virtual (`CloudflareWARP`, `waydroid0`, v.v.).
- Xem chi tiết quy trình nghiệm thu 2 máy LAN vật lý tại [PHYSICAL_LAN_TESTING.md](PHYSICAL_LAN_TESTING.md) và [CONNECTION_DIAGNOSTICS.md](CONNECTION_DIAGNOSTICS.md).
