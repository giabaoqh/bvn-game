# Yoruichi (`yoruichi`) Native Port — Phase 6A-5.2

Biến thể Tier-4 Batch 2 được chuyển đổi từ `imported/assets/fighter/yoruichi.swf` thông qua pipeline `6A-5.2`.

## 1. Thông số & Chỉ số Cơ bản

- **ID / Tên**: `yoruichi` (`四枫院·夜一`), `RootGrid`, `comic_type = 0`, `defense_type = 1`
- **Source SWF**: `fighter/yoruichi.swf`, `sprite_id = 533`, `root_frame = 2`, `start_frame = 1`, `timeline_frames = 1516`
- **Atlas & Clips**: `51` clips (`30 FPS` animation / `60 Hz` sim), `3` atlas pages, `31` skills, `total_bytes = 4,685,751` B
- **Projectiles & Attackers**: projectiles `tkxatm`, `kj1atm`, `sh22atm`, `cbsatm`; attackers `shunhong`, `feng`
- **Movement (`MovementStats`)**: `speed = 13.0`, `jump_power = 16.0`, `heavy = 1.0`, `jump_times = 2`, `air_hit_times = 1`
- **Gameplay Fingerprint (`SHA-256`)**: `8b339cd3761920ff7e79d5da9541801aa4aaa28ab8461b9081d1659afd088249`

## 2. Cơ chế Đặc biệt & Đảm bảo Parity

- **Tăng tốc Tất định (`SpeedUp`)**: Hỗ trợ `speedUp(1.5, 12)` quy đổi từ giây sang `60 Hz` (`720` ticks, lưu `speed_buff_rate_fp` & `speed_buff_ticks` trong rollback snapshot), cập nhật điều kiện `ConditionExpr::SpeedBuffActive`, và áp dụng công thức ngược `movePercent` (`1.6 + 13.5 / speed`) từ `夜一全动作_2.as` thành tốc độ tương đương thực tế dưới buff.
- **Năng lượng Đặc biệt (`FighterEnergyCmp` & `AddEnergy`)**: Hỗ trợ đọc `energy` (`>= 70`) và cộng dồn `energy += 10` (clamp `[0, 100]`) trong simulation tất định.
- **Khử Lỗi `§§push(getAction())` qua Decoy Branch (`跳招上@394`, `上必杀@1145`)**: Bổ sung phân tích stack split cho `§§push(parent.$mc_ctrler.getAction()); ... §§pop().<slot> = §§pop();` trong [tools/extract_animations.py](../tools/extract_animations.py) để chuyển `跳招上@394` (`setActionSlot("zhao1", "null")`) và `上必杀@1145` (`setActionSlot("bishaSUPER", "null")`) sạch sẽ.
- **`EventCategory::Unsupported`**: `0` (`90` parity checks, `unsupported_events_count = 0`).
- **Kiểm thử**: [phase6a5_2_special_movement.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_2_special_movement.rs), [phase6a5_2_character_batch.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_2_character_batch.rs).
