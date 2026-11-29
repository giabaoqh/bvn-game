# Local Multiplayer (2P Versus) — BVN Native Online

## 1. Luật thi đấu đối chiếu từ `GameCtrl.as` & `ConfigVO.as`
- Chế độ `GameMode.SINGLE_VS_PEOPLE = 21` trong [GameCtrl.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/ctrl/game_ctrls/GameCtrl.as#L734-L742):
  - **Best of 3 (First to 2 Round Wins)**: `wins_to_win = 2`. Khi một đấu sĩ đạt `2` trận thắng, trận đấu kết thúc chuyển sang `MatchResult`.
  - **Thời lượng mỗi hiệp**: `60` giây (`ConfigVO.fightTime = 60`). Hết giờ (`fightTimeover`): bên nhiều HP hơn thắng hiệp; bằng HP là **Draw Game** (không cộng điểm thắng, bước tiếp sang hiệp kế).
- Kết quả mỗi hiệp được quản lý bởi `MatchSeriesState` ([src/app_state.rs](file:///home/giabaoqh/Projects/bvn-native/src/app_state.rs)) hoàn toàn bên ngoài `MatchSimState`, giữ nguyên cấu trúc snapshot rollback `MATCH_STATE_VERSION = 3`.

## 2. Luồng chơi 2P trên một máy
```text
MainMenu -> CharacterSelection -> AssistSelection -> StageSelection -> MatchLoading
    -> InMatch <-> Paused (Esc)
    -> RoundResult (2s hoặc Skip bằng J/Space/Enter) -> InMatch (Round tiếp theo)
    -> MatchResult (Rematch / Character Select / Main Menu)
```

## 3. Điều khiển & Chống lặp phím
- P1 và P2 dùng hai bộ `PlayerBindings` tách biệt trong `SettingsConfig` và ghi nhận song song trong `BufferedMatchInput`.
- Xác nhận nút menu dùng cạnh lên (`just_pressed` / `Pressed::is_added`) và `sim_buf.clear()` khi rời/vào màn chơi để không lọt phím giữ từ menu sang frame đầu trận đấu.
- Battle HUD (`src/ui/mod.rs`) đọc trực tiếp HP/Energy/Qi/Assist/Timer/WinPips/Combo từ `MatchSimState` và `MatchSeriesState`.
