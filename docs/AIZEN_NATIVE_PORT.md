# Aizen (`aizen`) Native Port — Phase 6A-5.1

Biến thể Tier-4 Batch 1 được chuyển đổi từ `imported/assets/fighter/aizen.swf` thông qua pipeline `6A-5.1`.

## 1. Thông số & Chỉ số Cơ bản

- **ID / Tên**: `aizen` (`蓝染·惣右介`), `RootGrid`, `comic_type = 0`, `defense_type = 0`
- **Source SWF**: `fighter/aizen.swf`, `sprite_id = 634`, `root_frame = 2`, `start_frame = 1`, `timeline_frames = 1730`
- **Atlas & Clips**: `44` clips (`30 FPS` animation / `60 Hz` sim), `82` atlas pages (`45,954,283` B atlas PNGs, `457` unique sprites, max dedicated tall page `69x6950` for Kurohitsugi / frame 695), `31` skills, `2` attackers (`dk`, `bsmc`), `48,271,059` B total bundle size
- **Movement (`MovementStats`)**: `speed = 13.0`, `jump_power = 15.0`, `heavy = 3.0`, `jump_times = 2`, `air_hit_times = 1`
- **Gameplay Fingerprint (`SHA-256`)**: `3ec0fd50af4ec73995c129a83e4d15b30834ca75cc5617916db5ca7f2f7bf16d`

## 2. Cơ chế Đặc biệt & Đảm bảo Parity

- **Counter (`setHurtAction`)**: `砍技1@431` đặt `setHurtAction("砍技12")` (`TypedAnimationEvent::SetHurtAction`).
- **Target Gravity Override (`setTargetApplyG`)**: `上必杀@938` gọi `getTargetSP().getCtrler().getMcCtrl().isApplyG(false)` trong nhánh điều kiện `justHit("sbs1")` -> `TypedAnimationEvent::SetTargetApplyG(false)`, bảo toàn quyền sở hữu trọng lực khi kết hợp `moveTarget`.
- **Catch & `moveTarget`**: `摔2` (`747`, `760`) dùng `moveTarget` với `MoveTargetState::prev_target_apply_g`.
- **`EventCategory::Unsupported`**: `0` sự kiện không hỗ trợ across `52` generated test cases (`addAttacker`, `moveToTarget` vẫn giữ trạng thái `Partial` chung của engine).
- **Reproducibility & Parity**: Xác minh 2x `--force` SHA-256 bit-identical trên toàn bộ `102` file bundle; kiểm thử trong [phase6a5_1_counter.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_1_counter.rs), [phase6a5_1_character_batch.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_1_character_batch.rs), [phase6a5_1_rollback.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_1_rollback.rs).
