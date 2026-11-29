# LAN Input Ownership — BVN Native Online (Phase 5B-2)

## 1. Ánh xạ Role & Handle
- **Host**: `local_handle = 0` (điều khiển fighter P1 trong `MatchSimState.fighters[0]`).
- **Guest**: `local_handle = 1` (điều khiển fighter P2 trong `MatchSimState.fighters[1]`).
- Thứ tự P1/P2 trong `MatchSimState` không bao giờ bị đảo ngược.

## 2. Bàn phím cục bộ & Focus
- `sample_local_lan_net_input` ([src/netcode/lan_gui.rs](file:///home/giabaoqh/Projects/bvn-native/src/netcode/lan_gui.rs)) đọc `SettingsConfig.p1_bindings` trên **cả hai máy** Host và Guest để mỗi người chơi dùng cùng bộ phím quen thuộc (`A/D/W/S/J/K/L/U/I/O`).
- Chỉ mã hóa trạng thái nút giữ (`NetInput` `u16`); các cờ `*_just_pressed` được suy luận deterministic bên trong `RollbackGameHost` từ `prev_buttons`.
- Khi cửa sổ mất focus (`!window.focused`) hoặc mở local pause overlay (`Esc`), trả về `NetInput::default()` để tránh kẹt phím.
- Vô hiệu hóa các phím dev/training chỉnh sửa state cục bộ (`F2`, `F4`, `F5`, `F6`, `F7`, `F8`, `F9`, `F10`, `[`, `]`) trong LAN mode.
