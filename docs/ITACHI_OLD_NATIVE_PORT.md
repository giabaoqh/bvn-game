# Itachi Old (`itachi_old`) Native Port — Phase 6A-5.1

Biến thể `LegacyOldVariant` dưới `itachi` trên `select.xml`, được chuyển đổi từ `imported/assets/fighter/itachi_old.swf`.

## 1. Thông số & Chỉ số Cơ bản

- **ID / Tên**: `itachi_old` (`[旧版] 宇智波·鼬`), `LegacyOldVariant` (parent: `itachi`), `comic_type = 1`, `defense_type = 1`
- **Source SWF**: `fighter/itachi_old.swf`, `sprite_id = 234`, `root_frame = 2`, `start_frame = 1`, `timeline_frames = 1145`
- **Atlas & Clips**: `36` clips (`30 FPS` animation / `60 Hz` sim), `8` atlas pages, `26` skills
- **Movement (`MovementStats`)**: `speed = 10.0`, `jump_power = 16.0`, `heavy = 4.0`, `jump_times = 2`, `air_hit_times = 1`
- **Gameplay Fingerprint (`SHA-256`)**: `e60a4b3c536fb9625938d1d2f0ae01b00e67a3516afcaec417f7560ab8694a57`

## 2. Cơ chế Đặc biệt & Roster Rules

- **Counter (`setHurtAction`)**: `招2` đặt `setHurtAction("招21")`.
- **Roster Filter**: Không nằm trong `Random` (`RosterSelectRole::LegacyOldVariant`), chỉ chọn được từ submenu của `itachi`.
- **`EventCategory::Unsupported`**: `0` (`Partial` chung của engine: `addAttacker`, `moveToTarget`).
