# Byakuya Bankai (`byakuya_bankai`) Native Port — Phase 6A-5.1

Biến thể `DualListed` (chọn trực tiếp trên lưới gốc và là đích biến hình `doWanKai` từ `byakuya`) được trích xuất từ `imported/assets/fighter/byakuya.swf`.

## 1. Thông số & Chỉ số Cơ bản

- **ID / Role**: `byakuya_bankai`, `DualListed` (parent: `byakuya`, xuất hiện cả trên lưới gốc lẫn submenu)
- **Source SWF**: `fighter/byakuya.swf`, `sprite_id = 78`, `root_frame = 3`, `start_frame = 2`, `timeline_frames = 1186`
- **Atlas & Clips**: `38` clips (`30 FPS` animation / `60 Hz` sim), `5` atlas pages, `20` skills
- **Movement (`MovementStats`)**: `speed = 13.0`, `jump_power = 17.0`, `heavy = 3.0`, `jump_times = 2`, `air_hit_times = 1`
- **Gameplay Fingerprint (`SHA-256`)**: `fa935a006393139a2b2c21e74fd8488401f8016e1daf4e6c11202fe35593f42b`

## 2. Cơ chế Đặc biệt & Chuỗi `doWanKai`

- **Transformation Edge**: Hoàn thiện cặp `byakuya -> byakuya_bankai` trong đồ thị `doWanKai`.
- **Counter (`setHurtAction`)**: `招3` đặt `setHurtAction("招31")`.
- **`EventCategory::Unsupported`**: `0` (`Partial` chung của engine: `moveToTarget`).
- **Kiểm thử**: [phase6a5_1_counter.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_1_counter.rs), [phase6a5_1_character_batch.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_1_character_batch.rs), [phase6a5_1_rollback.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_1_rollback.rs).
