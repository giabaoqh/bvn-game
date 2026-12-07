# Ichigo Vizored Half (`ichigo_vizored_half`) Native Port — Phase 6A-5.1

Biến thể `SubmenuOnly` / form trung gian trong chuỗi biến hình `doWanKai` của `ichigo` (`ichigo -> ichigo_vizored_half -> ichigo_vizored`), tách từ `imported/assets/fighter/ichigo.swf`.

## 1. Thông số & Chỉ số Cơ bản

- **ID / Tên**: `ichigo_vizored_half` (`黑崎·一护 半虚`), `SubmenuOnly` (parent: `ichigo`), `comic_type = 0`, `defense_type = 0`
- **Source SWF**: `fighter/ichigo.swf`, `sprite_id = 1682`, `root_frame = 4`, `start_frame = 3`, `timeline_frames = 1260`
- **Atlas & Clips**: `48` clips (`30 FPS` animation / `60 Hz` sim), `6` atlas pages, `25` skills
- **Movement (`MovementStats`)**: `speed = 12.0`, `jump_power = 16.0`, `heavy = 3.0`, `jump_times = 2`, `air_hit_times = 1`
- **Gameplay Fingerprint (`SHA-256`)**: `a3b611b636ea3e6a8a8864a4acf2419cfe09698acf500890b8688a9e81d4528a`

## 2. Chuỗi Biến hình `doWanKai` & Cơ chế Đặc biệt

- **Transform Target**: `万解@1254` biến tiếp sang `ichigo_vizored` (`target_root_frame = 5`, `target_start_frame = 4`), hoàn thiện chuỗi `ichigo -> ichigo_vizored_half -> ichigo_vizored` (đạt `17/19` native `doWanKai` edges).
- **Counter (`setHurtAction`)**: `招2` đặt `setHurtAction("招22")`.
- **Roster Filter**: Không xuất hiện trong `Random` (`RosterSelectRole::SubmenuOnly`).
- **`EventCategory::Unsupported`**: `0` (`Partial` chung của engine: `moveToTarget`).
