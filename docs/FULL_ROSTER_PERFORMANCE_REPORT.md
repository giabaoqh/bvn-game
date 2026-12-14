# Đo hiệu năng Release trên roster 65 fighter (Phase 6A-5.4)

Lệnh `./target/release/bvn-native --perf-profile` (`MATCH_STATE_VERSION = 12`, `65` native fighters, `1.616` audio cues) đo trên Arch Linux (CPU Intel Core i5-11400H, 15.4 GiB RAM, không có build song song):

| Chỉ số | Kết quả (`65` fighters) |
| --- | ---: |
| Catalog discovery | `2,34 ms` |
| Metadata-only discovery | `1,13 ms` |
| Lazy closure load (2 fighters + deps) | `9,08 ms` |
| Eager load toàn bộ `65` fighters | `163,05 ms` |
| Fingerprint dependency closure | `0,004 ms` |
| Simulation trung bình (`3600f`) | `976 ns/tick` (`median 0 us`, `p95 1 us`, `max 28 us`) |
| SyncTest `1.200` frame, `dist=2` | `12,02 ms` |
| Rollback snapshot struct (`snap_struct_bytes`) | `1.904 B` |
| Snapshot heap ước tính (`snap_heap_est_bytes`) | `153 B` (`364 B` SyncTest) |
| Snapshot JSON (`snap_serialized_json_bytes`) | `4.590 B` (`5.270 B` SyncTest) |
| RSS đầu → sau assets → cuối/peak | `37.888 → 108.920 → 312.264 KiB` |
| File descriptor đầu → cuối | `30 → 30` |
| Bevy ECS headless (`baseline / peak / cuối`) | `101 / 371 / 102 entities` |

- Kịch bản thực hiện 3 trận P2P `Noise_XX` (`Match 1 -> Secure Rematch -> ReturnToRoom -> Match 3`) với **`desyncs = 0`** (`match_hashes = 0x6c260ea80c76fa7a`, `noise_connect_ms = 255,68 ms`).
- Kết quả JSON đầy đủ lưu tại `generated/reports/phase6a5_4_checks/performance_final.json`. Chạy soak `gaara vs sasuke_susanoo @ desert` cũng đạt `desyncs = 0` (`match_hashes = 0x6c260ea80c76fa7a`, `noise_connect_ms = 255,56 ms`).
- Khởi chạy bản portable `/tmp/bvn-native-0.1.0-phase6a5.4` (4s Wayland smoke launch) tạo cửa sổ thành công trên `NVIDIA GeForce RTX 3050 Laptop GPU` (`Vulkan`, driver `620.85.02`); đo FPS/VRAM liên tục qua hai cửa sổ tương tác trên Wayland/Niri vẫn giữ trạng thái `NOT_RUN`.
