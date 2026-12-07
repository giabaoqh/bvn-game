# Kakashi Kamui (`kakashi_kamui`) Native Port — Phase 6A-5.2

Biến thể Tier-4 Batch 2 được chuyển đổi từ `imported/assets/fighter/kakashi.swf` thông qua pipeline `6A-5.2`.

## 1. Thông số & Chỉ số Cơ bản

- **ID / Tên**: `kakashi_kamui` (`旗木·卡卡西 神威`), `SubmenuOnly` (con của `kakashi`), `comic_type = 1`, `defense_type = 1`
- **Source SWF**: `fighter/kakashi.swf`, `sprite_id = 659`, `root_frame = 3`, `start_frame = 2`, `timeline_frames = 1623`
- **Atlas & Clips**: `50` clips (`30 FPS` animation / `60 Hz` sim), `3` atlas pages, `38` skills
- **Movement (`MovementStats`)**: `speed = 12.0`, `jump_power = 16.0`, `heavy = 3.0`, `jump_times = 2`, `air_hit_times = 1`
- **Gameplay Fingerprint (`SHA-256`)**: `dbc30c61c3b065596ecbae69129ca286c9494515d11505dd20ad8e335dedb3af`

## 2. Cơ chế Đặc biệt & Đảm bảo Parity

- **Biến Timeline `parent.yh` & `switch`**: Hỗ trợ đầy đủ phân nhánh nguyên tố (`0..=3`) qua `SetTimelineVar("yh", ...)` và `ConditionExpr::VarCmp`.
- **Biến Timeline `parent.dist` & `MoveOnceScaledVar`**: Hỗ trợ đếm giảm `--parent.dist` và di chuyển tất định `(parent.dist * 20) / 3` (cả chiều thuận và biến thể `* -1` từ stack FFDec ở `人物全动作_16.as:4641,4756,5119`).
- **Hạn chế công khai (`Partial`)**: Attacker `wei` và `xg1` thiếu shape hitbox `*atm` hợp lệ trong dictionary của `fighter/kakashi.swf` gốc nên được ghi nhận trung thực là `Partial` trong báo cáo parity.
- **`EventCategory::Unsupported`**: `0` (`unsupported_events_count = 0`).
- **Kiểm thử**: [phase6a5_2_special_movement.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_2_special_movement.rs), [phase6a5_2_character_batch.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_2_character_batch.rs).
