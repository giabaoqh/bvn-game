# Native Engine & Bevy Renderer (Phase 3)

Tài liệu mô tả kiến trúc engine Rust native & tầng Bevy 2D Renderer cho **BVN Native Online**.

## 1. Phiên bản Bevy & Cấu hình Dependencies

- **Bevy**: `0.20.1` (`default-features = false`, `features = ["2d", "ui"]`).
  - Feature `2d` + `ui` bao gồm `default_app`, `default_platform` (đã kích hoạt sẵn `wayland`, `x11`, `bevy_winit`, `bevy_gilrs`, `default_font`), `2d_bevy_render` (`bevy_sprite`, `bevy_sprite_render`, `bevy_gizmos_render`, `png`, `bevy_text`) và `ui_bevy_render`, tránh biên dịch cụm 3D/PBR/audio chưa dùng tới.
- **Serialization**: `serde` (`1.0`, `derive`) và `serde_json` (`1.0`).
- **Tối ưu build dev**: `[profile.dev] opt-level = 1` và `[profile.dev.package."*"] opt-level = 3` để đạt tốc độ render 60+ FPS mượt mà ngay trong bản debug.

## 2. Kiến trúc Module (`src/`)

- [src/assets.rs](file:///home/giabaoqh/Projects/bvn-native/src/assets.rs): Deserialization typed JSON (`character.json`, `animations.json`, `atlas.json`, `collision.json`, `conversion_report.json`), kiểm tra bounds của từng rect so với kích thước từng atlas page và sự tồn tại của ảnh PNG.
- [src/character/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/character/mod.rs): `CharacterRegistry` nạp `ichigo` và `ichigo_bankai` từ `generated/characters/`, tổng hợp cảnh báo tài nguyên.
- [src/simulation/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/simulation/mod.rs): Mô phỏng sandbox tất định ở `60 Hz` dùng fixed-point số nguyên (`FP_SCALE = 256`), tách biệt hoàn toàn khỏi rendering/windowing, hỗ trợ `snapshot()`, `restore()` và `state_hash()` (FNV-1a 64-bit).
- [src/animation/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/animation/mod.rs): Animation player `30 FPS` chạy theo nhịp `60 Hz` (`TICKS_PER_ANIM_FRAME = 2`), hỗ trợ `loop`, `end_to_idle`, `stop_at_end`, `TypedAnimationEvent`, `AnimationEventDispatcher` (ghi nhận các event chưa hỗ trợ thay vì bỏ qua âm thầm), và chuyển đổi tọa độ SWF (Y-down) ↔ Bevy (Y-up) có đối xứng ngang (`flip_x`).
- [src/input/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/input/mod.rs): Thu thập input bàn phím trong `Update` vào `BufferedSandboxInput`, tách biệt với bước tiêu thụ trong `FixedUpdate`.
- [src/rendering/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/rendering/mod.rs): Cửa sổ `800x600` (tỷ lệ gốc của `main.swf`), `Camera2d` với `ScalingMode::AutoMin { min_width: 800.0, min_height: 600.0 }`, `ImagePlugin::default_nearest()`, chuyển đổi nhiều atlas page (`atlas_0.png`..`atlas_N.png`), ẩn frame rỗng (`Visibility::Hidden`).
- [src/debug/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/debug/mod.rs): HUD thông số thời gian thực + Gizmos vẽ stage `800x600`, sàn, pivot crosshair, frame bounds, hurtbox (`bdmn`), hitbox (`*atm`) và AI sensor (`AImain`).

## 3. Điều khiển Sandbox

- `A` / `D` hoặc `Left` / `Right`: Di chuyển trái/phải (lật hướng sprite theo pivot).
- `W` / `Up` / `Space`: Nhảy và tiếp đất (vật lý sandbox, **không phải** thông số nhảy gốc của BVN).
- `J`: Phát thử animation đánh `砍1`.
- `Q` / `E` hoặc `[` / `]`: Chuyển qua lại giữa toàn bộ animation clip đã trích xuất.
- `P`: Tạm dừng / tiếp tục simulation.
- `.` hoặc `N`: Tiến từng frame animation một (frame step).
- `C`: Bật / tắt lớp debug collision (`bdmn`, `*atm`, `AImain`).
- `F1`: Bật / tắt Debug Overlay & Gizmos.
- `F2`: Chuyển đổi qua lại giữa `ichigo` và `ichigo_bankai`.
- `F11`: Bật / tắt chế độ toàn màn hình (Borderless Fullscreen).
- `Escape`: Thoát ứng dụng.

## 4. Giới hạn hiện tại (Sandbox Phase 3)

- Hành vi di chuyển/nhảy trong `simulation` là **sandbox behavior** để kiểm chứng renderer, chưa port physics và combat frame-data từ `FighterMain.as` / `GameConfig.as`.
- Các nested MovieClip tự chạy (`currentFrameLabel != "stop"`) và phần lớn `AnimationEvent` (`moveToTarget`, `setCross`, `fire`, `setAttack`, hiệu ứng hạt/vệt chém) được ghi nhận qua `AnimationEventDispatcher` và log cảnh báo, chưa thực thi gameplay.
- 4 frame trống của `ichigo_bankai` (`608, 609, 610, 1112`) đã xác minh từ SWF gốc là frame không có instance trên display list (`0` instances), được render là `Visibility::Hidden`.
