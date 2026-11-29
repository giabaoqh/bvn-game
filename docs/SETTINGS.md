# Cài đặt & Cấu hình phím — BVN Native Online

## 1. Các tùy chọn trong `SettingsConfig` ([src/config/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/config/mod.rs))
- **Graphics**:
  - `WindowDisplayMode`: `Windowed` / `BorderlessFullscreen` (hỗ trợ Wayland/Niri và Windows; `F11` chuyển nhanh).
  - `Resolution`: `[800, 600]`, `[1024, 768]`, `[1280, 720]`, `[1600, 900]`.
  - `VSync`: `AutoVsync` / `AutoNoVsync`.
  - `Pixel-Art Filtering`: `Nearest` (sắc nét) / `Linear`.
- **Audio**: `Master Volume`, `BGM Volume`, `SFX Volume`, `Mute`. Đồng bộ tức thời với `AudioConfigResource`.
- **Controls (P1 & P2)**:
  - Rebind trực tiếp từng phím trong `Settings`, kiểm định **cấm trùng phím** giữa toàn bộ `20` phím P1/P2 và cấm gán đè phím hệ thống (`Esc`, `F1`, `F11`, `Enter`).
  - Hỗ trợ `Restore Default Controls` khôi phục bộ phím mặc định đối chiếu `ConfigVO.as`.
  - Gamepad/Controller chưa đánh dấu hoàn chỉnh ở Phase 4E do chưa có thiết bị kiểm thử thực tế.

## 2. Đường dẫn lưu cục bộ (XDG Base Directory)
- Linux: `$XDG_CONFIG_HOME/bvn-native/settings.json` (mặc định `~/.config/bvn-native/settings.json`). Không sửa đổi cấu hình hệ điều hành, Niri hay Noctalia.
- Windows: `%APPDATA%/bvn-native/settings.json`.
