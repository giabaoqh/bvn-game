# Karin (`karin`) Native Port — Phase 6A-5.2

Biến thể Tier-4 Batch 2 được chuyển đổi từ `imported/assets/fighter/karin.swf` thông qua pipeline `6A-5.2`.

## 1. Thông số & Chỉ số Cơ bản

- **ID / Tên**: `karin` (`漩涡·香磷`), `RootGrid`, `comic_type = 1`, `defense_type = 1`
- **Source SWF**: `fighter/karin.swf`, `sprite_id = 201`, `root_frame = 2`, `start_frame = 1`, `timeline_frames = 1268`
- **Atlas & Clips**: `40` clips (`30 FPS` animation / `60 Hz` sim), `1` atlas page, `26` skills
- **Movement (`MovementStats`)**: `speed = 10.0`, `jump_power = 15.0`, `heavy = 3.0`, `jump_times = 2`, `air_hit_times = 1`
- **Gameplay Fingerprint (`SHA-256`)**: `35612e02d648c2c8fc8e8240bc8208202e64c388fe487a9d69525287931a3108`

## 2. Cơ chế Đặc biệt & Đảm bảo Parity

- **Bulk Cancel (`SetAllAct`)**: Hỗ trợ `setAllAct()` (`卡卡西_2.as:3495`) mở khóa toàn bộ cancel windows trong chuỗi kết liễu.
- **Vòng lặp có Điều kiện `loops < 10`**: Trích xuất `SetTimelineVar("loops", 0)`, `AddTimelineVar("loops", 1)`, và `ConditionExpr::VarCmp` (`loops < 10`), đồng thời sửa `build_animation_clips` không ghi đè loop vô hạn khi `loop()` mang điều kiện.
- **Attacker `招1刀光副本2_15`**: Hỗ trợ `setCrossMap(true)`, `stop()`, và `moveToTarget(0)`.
- **Hồi máu (`AddHpPercent`)**: Ánh xạ `addHpPercent(0.03)` từ mã nguồn gốc.
- **`EventCategory::Unsupported`**: `0` (`unsupported_events_count = 0`).
- **Kiểm thử**: [phase6a5_2_special_movement.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_2_special_movement.rs), [phase6a5_2_attacker_lifecycle.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_2_attacker_lifecycle.rs).
