# Kakashi (`kakashi`) Native Port — Phase 6A-5.2

Biến thể Tier-4 Batch 2 được chuyển đổi từ `imported/assets/fighter/kakashi.swf` thông qua pipeline `6A-5.2`.

## 1. Thông số & Chỉ số Cơ bản

- **ID / Tên**: `kakashi` (`旗木·卡卡西`), `RootGrid`, `comic_type = 1`, `defense_type = 1`
- **Source SWF**: `fighter/kakashi.swf`, `sprite_id = 1131`, `root_frame = 2`, `start_frame = 1`, `timeline_frames = 1497`
- **Atlas & Clips**: `45` clips (`30 FPS` animation / `60 Hz` sim), `1` atlas page, `27` skills
- **Movement (`MovementStats`)**: `speed = 10.0`, `jump_power = 16.0`, `heavy = 3.0`, `jump_times = 2`, `air_hit_times = 1`
- **Transformation (`doWanKai`)**: `kakashi -> kakashi_kamui` (cạnh thứ `18/19`)
- **Gameplay Fingerprint (`SHA-256`)**: `c33a68927234362efed894d87f5fee61d08ce8eaac760ff3b6ca16b9cfc08b5d`

## 2. Cơ chế Đặc biệt & Đảm bảo Parity

- **Generic `getAttacker("dog1")`**: Trích xuất điều kiện `ConditionExpr::HasAttacker { name: "dog1" }` từ `卡卡西全动作_2.as:1589` ngăn gọi trùng lặp nhẫn khuyển khi `dog1` đang hoạt động.
- **`TargetIsInAir` (`moveY` có điều kiện)**: Ánh xạ từ `卡卡西全动作_2.as:2917-2930` (`moveToTarget(50, 0, true)` khi đối thủ ở mặt đất, `moveToTarget(50, 50, true)` khi đối thủ đang trên không).
- **Kamui (`shenwei` attacker — `元件19_11.as:385,403,542`)**: Hỗ trợ `justHit("cbs1") -> setTargetApplyG(false)`, `!isHit -> removeSelf()`, và `setTargetApplyG(true)` ở frame 55.
- **`EventCategory::Unsupported`**: `0` (`unsupported_events_count = 0`).
- **Kiểm thử**: [phase6a5_2_attacker_queries.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_2_attacker_queries.rs), [phase6a5_2_character_batch.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_2_character_batch.rs).
