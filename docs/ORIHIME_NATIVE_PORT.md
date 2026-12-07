# Orihime (`orihime`) Native Port — Phase 6A-5.1

Biến thể Tier-4 Batch 1 được chuyển đổi từ `imported/assets/fighter/orihime.swf` thông qua pipeline `6A-5.1`.

## 1. Thông số & Chỉ số Cơ bản

- **ID / Tên**: `orihime` (`井上·织姬`), `RootGrid`, `comic_type = 0`, `defense_type = 1`
- **Source SWF**: `fighter/orihime.swf`, `sprite_id = 563`, `root_frame = 2`, `start_frame = 1`, `timeline_frames = 1200`
- **Atlas & Clips**: `41` clips (`30 FPS` animation / `60 Hz` sim), `2` atlas pages, `25` skills
- **Movement (`MovementStats`)**: `speed = 7.5`, `jump_power = 15.0`, `heavy = 1.0`, `jump_times = 2`, `air_hit_times = 1`
- **Gameplay Fingerprint (`SHA-256`)**: `14954d003c7488c7e39a7a1cef53578e20ba30f4142a03ec2a3aa044eb8d07c6`

## 2. Cơ chế Đặc biệt & Đảm bảo Parity

- **Counter (`setHurtAction`)**: `招2` đặt `setHurtAction("招22")`.
- **Healing (`addHpPercent`)**: Trích xuất đủ **`16`** sự kiện `§§pop().addHpPercent(§§pop())` -> `TypedAnimationEvent::AddHpPercent { percent_ppm: 5000 }`, xử lý số nguyên chính xác không mất độ chính xác Q24.8.
- **Catch**: `摔1` / `摔2` + `hitType = 11`.
- **`EventCategory::Unsupported`**: `0` sự kiện không hỗ trợ.
- **Tỷ lệ kiểm thử**: Xác minh hồi máu 1 lần/frame qua GGRS rollback trong [phase6a5_1_resources.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_1_resources.rs) và counter/batch/rollback trong [phase6a5_1_rollback.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_1_rollback.rs).
