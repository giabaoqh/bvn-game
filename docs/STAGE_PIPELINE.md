# Stage Asset Pipeline (`Phase 4D-2A`)

Quy trình trích xuất và đóng gói sàn đấu gốc từ `imported/assets/config/map.xml` và các file `imported/assets/map/<id>.swf` qua [tools/extract_stages.py](file:///home/giabaoqh/Projects/bvn-native/tools/extract_stages.py).

## 1. Manifest & Dữ liệu chuẩn hóa `MapMain.initlize()`

- `generated/stages/manifest.json`: Liệt kê toàn bộ `20` `<map>` từ `map.xml` và gắn cờ `has_swf_geometry` cho các sàn đã export SWF (`desert`, `shuangji`).
- Công thức chuẩn hóa từ [MapMain.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/map/MapMain.as):
  - `shift_y = GAME_HEIGHT (600) - line_bottom.y`.
  - `player_bottom = line_player_bottom.y + shift_y`.
  - `p1_spawn`, `p2_spawn` dịch tọa độ Y theo `shift_y`.
  - Các platform trên không trong sprite `floor` (`initFloor(shift_y)`):
    - `x_from = floor.x + child.x + bounds.xmin * scale_x`
    - `x_to = x_from + bounds.w * scale_x`
    - `y = floor.y + child.y + shift_y`

## 2. Hai sàn đấu mẫu đã xuất

| Sàn đấu | Biên X (px) | `player_bottom` | Điểm xuất phát (`p1` / `p2`) | Số `FloorVO` | Layers / Atlas |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `desert` | `0.0 .. 2000.0` | `570.0` | `(974.2, 569.8)` / `(1237.2, 569.8)` | `0` | `bg`, `map` (`320,930` B) |
| `shuangji` | `0.0 .. 1000.0` | `572.0` | `(374.1, 571.85)` / `(637.1, 571.85)` | `3` (`ban2`, `ban3`, `ban4`) | `bg`, `map`, `floor` (`220,527` B) |

- Mỗi thư mục `generated/stages/<id>/` gồm: `stage.json`, `floors.json`, `layers.json`, `atlas.json`, `atlas_0.png`, `conversion_report.json`.
- Runtime Rust tải qua [`StageRegistry`](file:///home/giabaoqh/Projects/bvn-native/src/stage/mod.rs).
