# Training Mode — BVN Native Online

## 1. Đối chiếu từ `TrainingCtrler.as`
- Theo [TrainingCtrler.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/ctrl/game_ctrls/TrainingCtrler.as):
  - Bắt đầu trận đấu với `qi = qiMax` (`300`) và `round_time_secs = -1` (không giới hạn thời gian).
  - Sau `2` giây (`120` simulation ticks ở `60 Hz`) không còn trạng thái bị đánh (`!f.state.is_hurting()`), nếu bật tương ứng thì tự hồi đầy `HP`, `Qi`, và thanh Assist `fzqi`.

## 2. Tính năng hỗ trợ
- **Dummy Mode** (`F4` hoặc Pause Menu): `Dummy(Stand)`, `Dummy(Guard)`, `Human` (P2 tự điều khiển).
- **Reset nhanh**: `F5` hoặc Pause Menu -> `Reset Positions & Resources`.
- **Infinite Resources**: Pause Menu -> `Toggle Infinite Qi/HP` hoặc `F6` nạp nhanh `300 Qi` & đầy Assist.
- **Collision & Frame Stepping**: `F3` bật/tắt khung Hitbox/Hurtbox/FloorVO, `F10` tạm dừng và bước từng frame animation `30 FPS` (`2` simulation ticks/bước), `[`/`]` xem clip `DevClipPreviewState` (tự động tắt ngay khi bấm phím điều khiển).

## 3. Cách ly khỏi Local Multiplayer
- Toàn bộ cấu hình luyện tập nằm trong `TrainingConfig` ([src/config/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/config/mod.rs)) và nhánh `apply_training_mode_rules` chỉ chạy khi `MatchConfig.mode == GameModeKind::Training`.
- Luật Best-of-3 và `MatchSimState` của Local Multiplayer không bị biến đổi bởi debug hay Training Mode.
