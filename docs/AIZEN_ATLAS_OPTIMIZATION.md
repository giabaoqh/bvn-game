# Aizen Atlas Audit, Shared Tall-Page Packing & RTX 3050 GPU Profiling

## 1. Phân tích Nguyên nhân Gốc `82` Trang Atlas của `aizen`

Trước Phase 6A-5.2, `generated/characters/aizen/atlas.json` có **`82` trang PNG** (`1,730` frames, `458` unique sprites, tổng `43.83 MiB` PNG, `568.87 MiB` decoded RGBA):
1. **`22` trang hẹp siêu cao đơn lẻ** (`2` trang `(73x6950)` và `(69x6950)`, cùng `20` trang `(159..171)x4399`):
   `pack_sprites_shelf` trong `tools/build_atlas.py` trước đây mở một **trang riêng chỉ chứa 1 sprite** mỗi khi `req_h > max_size (2048)`, lãng phí `22` GPU texture allocations.
2. **`60` trang `<= 2048x2048`**: Chứa ~`100+` khung hình hiệu ứng toàn màn hình `1216x896`, xếp vừa tối đa `2` sprite mỗi trang `(1220x1798)`. Lưu ý thử nghiệm nhồi các sprite nhỏ vào lề phải trống `832x896` đã làm phình trang từ `1220px` thành `2048px`, khiến RGBA tăng ngược lên `613.6 MiB` nên đã bị loại bỏ.

## 2. Tối ưu Packing & Kết quả Đo đạc Thực tế

Cập nhật `pack_sprites_shelf` trong `tools/build_atlas.py`: giữ nguyên tight-cropping cho mọi trang `<= 2048`, đồng thời **ghép ngang các sprite siêu cao hẹp (`req_w <= max_size && req_h > max_size`) lên các trang cao dùng chung**:
- **`aizen` Atlas Pages**: **`82 -> 62` trang** (`-20` trang, giảm `24.4%`), trong đó `22` sprite siêu cao nằm gọn trên **chỉ `2` trang** `(0: 1949x6950, 1: 1461x4399)`.
- **PNG trên đĩa**: `43.83 MiB -> 43.62 MiB`.
- **Decoded RGBA**: `568.87 MiB -> 585.79 MiB` (tăng nhẹ `+16.92 MiB` do các sprite `4395px` ghép vào trang đầu `6950px`; hoàn toàn nằm trong giới hạn GPU `<= 2048x8192`).
- **`gameplay_fingerprint_sha256`**: **Không đổi** (`3ec0fd50af4ec73995c129a83e4d15b30834ca75cc5617916db5ca7f2f7bf16d`), toàn bộ `50` nhân vật không có sprite siêu cao giữ nguyên 100% atlas cũ và xác minh build 2 lần `--force` của `aizen` khớp `SHA-256` bit-for-bit.

## 3. Đo đạc Đồ họa Wayland + NVIDIA RTX 3050 Laptop GPU (`4096 MiB` VRAM, Driver `620.73.04`, Vulkan)

Chạy binary Release trực tiếp qua Bevy GUI trên Wayland (`--direct --stage desert`, desktop baseline `21 MiB` VRAM):

| Matchup | Process RSS (`VmRSS`) | Peak RSS (`VmHWM`) | Open FDs | RTX 3050 Peak VRAM | VRAM Delta |
| --- | --- | --- | --- | --- | --- |
| `kakashi vs karin` (incl. `kakashi_kamui` closure) | `633.5 MiB` | `633.5 MiB` | `81` | `511 MiB` | `+490 MiB` |
| `ichigo vs naruto` | `866.8 MiB` | `909.3 MiB` | `81` | — | — |
| `aizen vs aizen` | `1273.8 MiB` | `1284.6 MiB` | `81` | `1085 MiB` | `+1064 MiB` |
| `aizen vs ichigo` | `1452.6 MiB` | `1452.6 MiB` | `81` | `1341 MiB` | `+1320 MiB` |

- Không có crash, không rò rỉ file descriptor (`81` FDs ổn định), và trận nặng nhất `aizen vs ichigo` tiêu thụ `32.7%` tổng VRAM `4096 MiB` trên RTX 3050 Laptop GPU.
- Kiểm thử tự động: [phase6a5_2_atlas_scalability.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_2_atlas_scalability.rs).
