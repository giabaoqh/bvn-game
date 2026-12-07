# Lee (`lee`) Native Port — Phase 6A-5.1

Biến thể Tier-4 Batch 1 được chuyển đổi từ `imported/assets/fighter/lee.swf` thông qua pipeline `6A-5.1`.

## 1. Thông số & Chỉ số Cơ bản

- **ID / Tên**: `lee` (`李·洛克`), `RootGrid`, `comic_type = 1`, `defense_type = 1`
- **Source SWF**: `fighter/lee.swf`, `sprite_id = 501`, `root_frame = 2`, `start_frame = 1`, `timeline_frames = 1224`
- **Atlas & Clips**: `47` clips (`30 FPS` animation / `60 Hz` sim), `1` atlas page, `27` skills
- **Movement (`MovementStats`)**: `speed = 10.0`, `jump_power = 15.0`, `heavy = 3.0`, `jump_times = 2`, `air_hit_times = 1`
- **Gameplay Fingerprint (`SHA-256`)**: `6970e2c15323cfafcece1888bf70cf6e20844635d2ca7cff02dc1ddec06c8301`

## 2. Biến hình `doWanKai` & Cơ chế Đặc biệt

- **Transform Target**: `万解@1219` -> `lee_domen` (`target_root_frame = 3`, `target_start_frame = 2`), mở khóa cạnh chuyển đổi từ `lee` sang biến thể `lee_domen` đã port từ Phase 6A-4.3.
- **Điều kiện HP & Self-Damage**: Sử dụng `ConditionExpr::FighterHpCmp { op: Gt, value: 300 }` (`parent.$fighter_ctrler.hp > 300`) để kích hoạt `fighter_ctrler::loseHp` (`100` / `200`).
- **Catch / Combo**: Đầy đủ `摔1` / `摔2` (`hitType = 11, isBreakDef = true`).
- **`EventCategory::Unsupported`**: `0` (`Partial` chung của engine: `addAttacker`, `moveToTarget`).
- **Kiểm thử**: [phase6a5_1_resources.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_1_resources.rs), [phase6a5_1_catch.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_1_catch.rs), [phase6a5_1_character_batch.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_1_character_batch.rs).
