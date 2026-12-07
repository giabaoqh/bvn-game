# Uryuu Ginreigojiaku (`uryuu_ginreigojiaku`) Native Port — Phase 6A-5.2

Biến thể Tier-4 Batch 2 được chuyển đổi từ `imported/assets/fighter/uryuu.swf` thông qua pipeline `6A-5.2`.

## 1. Thông số & Chỉ số Cơ bản

- **ID / Tên**: `uryuu_ginreigojiaku` (`石田·雨龙 银岭弧雀`), `SubmenuOnly` (nằm trong submenu `moreFighter` của `uryuu` theo `select.xml:27`), `comic_type = 0`, `defense_type = 1`
- **Source SWF**: `fighter/uryuu.swf`, `sprite_id = 81`, `root_frame = 3`, `start_frame = 2`, `timeline_frames = 1440`
- **Atlas & Clips**: `47` clips (`30 FPS` animation / `60 Hz` sim), `2` atlas pages, `32` skills
- **Transformation (`doWanKai`)**: Đích cuối của `uryuu -> uryuu_ginreigojiaku` (hoàn tất **`19/19` (100%)** cạnh `doWanKai` trong toàn roster gốc!)
- **Gameplay Fingerprint (`SHA-256`)**: `3ead009be0bae2b2495e4c8ef04707bd3c7790c03e565fe47df998721a292da8`

## 2. Cơ chế Đặc biệt & Đảm bảo Parity

- **Hút & Chuyển Qi Đối thủ**: Hỗ trợ `ConditionExpr::TargetQiCmp` (`getTargetSP().qi >= N`), `AddTargetQi(-N)`, và `TransferTargetQiToSelf` tại `雨龙2_19.as:3455-3625` & `5128-5290` (kể cả biến thể `§§pop().qi = ... - 5` ở frame 674).
- **Biến đếm `Loop_num` (`招1_loop`)**: Hỗ trợ `SetTimelineVar("Loop_num", 0)`, `AddTimelineVar("Loop_num", 1)` qua `if` decoy ở frame 373, và rẽ nhánh `招10` (`== 1`) / `招12` (`== 2`).
- **`DefineHitVo` (`defineAction("zh2", {...})`)**: Ghi đè `HitVO` của chiêu `"zh2"` khi `getTargetState() == 22`.
- **Attacker `stopFollowTarget`**: Hỗ trợ ngắt theo dõi mục tiêu trên `wixg复制_30.as:77`.
- **Hạn chế công khai (`Partial`)**: Attacker `sumc`, `wimc2` thiếu shape hitbox `*atm` hợp lệ trong SWF gốc nên giữ nhãn `Partial`.
- **`EventCategory::Unsupported`**: `0` (`unsupported_events_count = 0`).
- **Kiểm thử**: [phase6a5_2_target_control.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_2_target_control.rs), [phase6a5_2_character_batch.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_2_character_batch.rs).
