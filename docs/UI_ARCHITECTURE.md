# Kiến trúc UI & Application State — BVN Native Online

Tài liệu mô tả lớp giao diện native Bevy `0.20.1` từ Phase 4E tới Phase 5C-5 ([src/ui/theme.rs](../src/ui/theme.rs), [src/ui/components.rs](../src/ui/components.rs), [src/ui/navigation.rs](../src/ui/navigation.rs), [src/ui/menus.rs](../src/ui/menus.rs), [src/ui/multiplayer.rs](../src/ui/multiplayer.rs), [src/ui/internet.rs](../src/ui/internet.rs)), tách biệt hoàn toàn khỏi lõi mô phỏng tất định (`MatchSimState`).

## 1. Biểu đồ `AppState` (25 Trạng thái)

```text
Boot -> AssetValidation
            |-- (CLI flags --p1/--stage/...) --> MatchLoading -> InMatch
            '-- (Khởi chạy bình thường) ------> MainMenu
                                                  |-- Local Multiplayer ---> CharacterSelection -> AssistSelection -> StageSelection -> MatchLoading -> InMatch
                                                  |-- Online Multiplayer --> MultiplayerMenu
                                                  |                            |-- Host LAN Room ----> HostRoom ----+
                                                  |                            |-- Discover LAN -----> DiscoverRooms-+-> RoomLobby -> MatchLoading -> InMatch
                                                  |                            |-- Join LAN Room ----> JoinRoom -----+
                                                  |                            |-- Create Internet --> CreateInternetRoom --(ICE/Noise)-> RoomLobby
                                                  |                            |-- Join Internet ----> JoinInternetRoom ----(ICE/Noise)-> RoomLobby
                                                  |                            |                         '-- (Direct Failed) -> InternetFallback
                                                  |                            |-- Network Settings -> NetworkSettings
                                                  |                            '-- Diagnostics ------> ConnectionDiagnostics
                                                  |-- Training Mode -------> CharacterSelection -> AssistSelection -> StageSelection -> MatchLoading -> InMatch
                                                  |-- Settings ------------> Settings (Display, Audio, Controls, Network/Diagnostics shortcuts)
                                                  '-- Exit Game
```

Trong trận đấu & hậu trận:
- `InMatch <-> Paused` (`Esc`)
- `InMatch -> RoundResult -> InMatch` (hết hiệp chưa đủ `wins_to_win = 2`)
- `InMatch -> MatchResult`: hỗ trợ Rematch, Return to Room Lobby (`LAN` & `Encrypted Internet Noise_XX` qua `ReclaimedInternetTransport`), hoặc Leave Room (`LanDisconnected` -> `MainMenu` / `MultiplayerMenu`).
- Tuyệt đối không hạ cấp từ Internet mã hóa xuống `LanUdpSocket` không mã hóa.

## 2. Design System, Tách lớp & Khả năng chạy Portable (Phase 5C-5)
- **Design System & Scale**: [src/ui/theme.rs](../src/ui/theme.rs) định nghĩa bảng màu BVN, `NetworkQualityTier`, `compute_responsive_ui_scale` (`UiScale` neo chuẩn `800×600`, clamp `[0.85, 2.2]`); [src/ui/components.rs](../src/ui/components.rs) dựng card/step-bar/header/footer; [src/ui/navigation.rs](../src/ui/navigation.rs) xử lý `UiTextFocus` (chặn `M`, `-`, `=`, `[`, `]` khi đang nhập text) và `hover_newly_entered` (tránh chuột đứng yên ghi đè phím).
- **Portable Asset Resolution (`AssetRoot`)**: `UiAssetsResource::load_from_catalog_at(..., Some(&asset_root))` ([src/ui/mod.rs](../src/ui/mod.rs)) giải quyết toàn bộ portrait, stage thumb và BVN UI PNG qua `AssetRoot` thay vì đường dẫn tương đối CWD, giúp portable bundle chạy trực tiếp từ bất kỳ thư mục nào.
- **Dọn tài nguyên**: Mọi UI root dùng `screen_root_bundle(AppState)` gắn `DespawnOnExit(AppState)`, bảo toàn đúng 1 `Camera2d` bền vững (`ScalingMode::AutoMin { min_width: 800, min_height: 600 }`) và 1 `BgmTrackMarker` duy nhất.
- State UI, BGM handles, GPU textures, và `SettingsConfig` không bao giờ chạm vào `MatchSimState::state_hash()`.

## 3. Tài nguyên UI gốc đã chuyển đổi ([tools/extract_ui_assets.py](../tools/extract_ui_assets.py))
- Textures (`generated/ui/*.png` chuyển từ `imported/modules/{9,12,15,17,22}.swf`): nền Title (`800x600`), logo BVN vàng/tím, key art Ichigo/Naruto, nút menu thường/hover, mũi tên xanh (`menu_arrow.png`), nền Select (`17.swf`), con trỏ chọn P1/P2 (`104.png`/`106.png`), khung chọn map (`100.png`), màn hình & thanh Loading (`15.swf`), khung HP/Energy/Face (`12.swf`).
- Font gốc: `imported/assets/font/font1.png` + `font1.xml` -> `generated/ui/font1.json` (`87` ký tự glyph).
- SFX gốc từ `main.swf` (đọc read-only): `menu_select.mp3` (`snd_menu1`), `menu_confirm.mp3` (`snd_menu2`), `menu_enter.mp3` (`snd_menu5`), `ko.mp3` (`snd_ko`), `ko_bisha.mp3` (`snd_ko_bs`), `gameover.mp3` (`snd_gameover`), `over_hit.mp3`, `ghost_jump.mp3`.
