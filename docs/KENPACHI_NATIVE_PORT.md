# Kenpachi (`kenpachi`) Native Port — Phase 6A-5.1

Biến thể Tier-4 Batch 1 được chuyển đổi từ `imported/assets/fighter/kenpachi.swf` thông qua pipeline `6A-5.1`.

## 1. Thông số & Chỉ số Cơ bản

- **ID / Tên**: `kenpachi` (`更木·剑八`), `RootGrid`, `comic_type = 0`, `defense_type = 0`
- **Source SWF**: `fighter/kenpachi.swf`, `sprite_id = 128`, `root_frame = 2`, `start_frame = 1`, `timeline_frames = 1261`
- **Atlas & Clips**: `41` clips (`30 FPS` animation / `60 Hz` sim), `2` atlas pages, `28` skills
- **Movement (`MovementStats`)**: `speed = 10.0`, `jump_power = 16.0`, `heavy = 5.0`, `jump_times = 2`, `air_hit_times = 1`
- **Gameplay Fingerprint (`SHA-256`)**: `50b762d3500a14f44485f0cf6a748df9e22208154585e07ce9649b292f1b0715`

## 2. Cơ chế Đặc biệt & Đảm bảo Parity

- **Counter (`setHurtAction`)**: `招2` kích hoạt `setHurtAction("招21")`.
- **Catch (`sh1` / `sh2`)**: Hỗ trợ ném `hitType = 11, isBreakDef = true` + chuỗi tiếp theo (`sh12`, `sh22`, `sh23`) và `moveToTarget` (`Partial` chung của engine).
- **`EventCategory::Unsupported`**: `0`.
- **Kiểm thử**: [phase6a5_1_counter.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_1_counter.rs), [phase6a5_1_character_batch.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_1_character_batch.rs), [phase6a5_1_rollback.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_1_rollback.rs).
