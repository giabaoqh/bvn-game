# Main Menu & Điều hướng — BVN Native Online

## 1. Cấu trúc đối chiếu từ `MenuState.as` & `22.swf` (`title`)
- BGM khởi động: `imported/assets/bgm/op.mp3`.
- Hình nền: `generated/ui/title_bg.png`, lớp nhân vật `title_art_bleach.png`, `title_art_naruto.png`, và logo `title_logo_gold.png`.
- Nhóm nút chính ([src/ui/menus.rs](file:///home/giabaoqh/Projects/bvn-native/src/ui/menus.rs)):
  1. **LOCAL MULTIPLAYER**: Mở `CharacterSelection` với chế độ `GameModeKind::LocalMultiplayer` (`2P VS`, Best-of-3, `60s`).
  2. **TRAINING MODE**: Mở `CharacterSelection` với chế độ `GameModeKind::Training` (`round_time_secs = -1`, `TrainingConfig`).
  3. **ONLINE MULTIPLAYER**: Đánh dấu `Coming Soon (Phase 5 P2P/GGRS)` và **disabled** (không có nút kết nối giả lập).
  4. **SETTINGS**: Mở `AppState::Settings` (ghi nhớ đường về `MainMenu` hoặc `Paused`).
  5. **EXIT GAME**: Gửi `AppExit::Success`.

## 2. Điều khiển Main Menu
- `W` / `S` hoặc `ArrowUp` / `ArrowDown`: di chuyển lựa chọn kèm `menu_select.mp3`.
- `Enter` / `J` / `Space` / Click chuột trái: xác nhận mục hợp lệ kèm `menu_enter.mp3`.
- Không cho phép nhấn `Online Multiplayer` kích hoạt chuyển màn hình.
