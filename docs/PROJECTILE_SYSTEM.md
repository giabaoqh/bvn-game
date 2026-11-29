# Projectile & Skill Entity System (`Phase 4C-1`)

Tài liệu mô tả hệ thống thực thể kỹ năng/đạn đạo tất định (deterministic `SkillEntityState`) được port từ `Bullet.as`, `FighterAttacker.as`, `FighterAttackerCtrler.as` và `BaseFighterEventCtrl.as`.

## 1. Dữ liệu gốc đã xác minh từ SWF & AS3

- Qua tìm kiếm trên `exported/ichigo/scripts/`, cả `ichigo` và `ichigo_bankai` đều **không** gọi `$mc_ctrler.addAttacker(...)` (`FighterAttacker` chưa được sử dụng bởi 2 biến thể Ichigo).
- `ichigo` (Sprite `1541`) phát xạ đúng 2 loại projectile qua `$mc_ctrler.fire(id, params)` và được trích xuất vào [projectiles.json](file:///home/giabaoqh/Projects/bvn-native/generated/characters/ichigo/projectiles.json) cùng [projectile_atlas.json](file:///home/giabaoqh/Projects/bvn-native/generated/characters/ichigo/projectile_atlas.json):
  - **`tzatm`** (Sprite `1232`, `9` frames):
    - Labels: `loop = 4`, `hit = 5`, `loop_start_frame = 1`.
    - Hitbox cục bộ (`main` child): `x=-47, y=-36, w=52, h=73`.
    - Spawn offset mặc định: `x=25.65, y=28.65, scale_x=0.6884, scale_y=0.6884`.
    - Tham số `fire("tzatm", ...)`: `x={start:5, add:1, max:15}`, `y={start:5, add:1, max:15}`, `hold=60`, `hits=1`.
  - **`bsatm`** (Sprite `1858`, `47` frames):
    - Labels: `loop = 35`, `hit = 36`, `loop_start_frame = 1`.
    - Hitbox cục bộ (`main` child): `x=-48, y=-55, w=43, h=100`.
    - Spawn offset mặc định: `x=60.45, y=-16.75, scale_x=1.0, scale_y=1.0`.
    - Tham số `fire("bsatm", ...)`: `x={start:20, add:2, max:30}`, `y=0`, `hold=60`, `hits=1`, `hp=300`.
- `ichigo_bankai` (Sprite `499`) có `0` lệnh `fire(...)`; các marker `tzatm` và `bsatm` trỏ tới `DefineSprite_1347` (hitbox cận chiến 1 frame), do đó `projectiles` là danh sách rỗng.

## 2. Kiến trúc thực thể độc lập & Tất định

- Định nghĩa tại [`SkillEntityState`](file:///home/giabaoqh/Projects/bvn-native/src/simulation/mod.rs):
  - Sử dụng `entity_id: u32` cấp phát đơn điệu qua `MatchSimState::next_entity_id` (bắt đầu từ `1`, không tái sử dụng ID cũ, không phụ thuộc Bevy `Entity`).
  - Vận tốc và gia tốc dùng Q24.8 fixed-point (`FP_SCALE = 256`), nhân theo bước 60 Hz với `SPEED_PLUS_FP = 128` (`0.5`), gia tốc `ax_fp = add * 2 * 256` khớp `Bullet.as` (`addSpeed = add * 2`), lifetime `hold_ticks_left = hold * 60`.
  - Trạng thái tách biệt hoàn toàn khỏi fighter owner sau khi spawn: fighter bị đánh hoặc ngắt đòn không làm mất projectile đang bay.
  - Hỗ trợ `Bullet` va chạm sàn (`y_fp >= FLOOR_SWF_Y_FP`), ra khỏi biên sân khấu (`STAGE_LEFT_FP - 120` .. `STAGE_RIGHT_FP + 120`), hết `hold_ticks_left`, và chuyển sang nhãn `hit` (`hit_able = false, is_hit = true`) trước khi tự hủy ở cuối timeline.

## 3. Va chạm Projectile

- **Projectile vs Projectile** (`resolve_projectile_vs_projectile` tại 30 FPS): hai projectile khác `owner_fighter_id` đều còn `hit_able && !is_hit` khi giao nhau (`resolve_projectile_hit_rect`) sẽ trừ HP lẫn nhau theo `other.hp_max` (`bsatm` có `hp = 300` xuyên qua `tzatm` `hp = 100`).
- **Projectile vs Fighter** (`resolve_combat_hits` tại 30 FPS): kiểm tra giao cắt giữa `resolve_projectile_hit_rect` và hurtbox `bdmn` của đối thủ; cộng Qi cho owner theo `power * 0.1` (`QI_ADD_HIT_BULLET_RATE = 0.1` trong `GameConfig.as`), giảm `hits_left`, chuyển animation projectile sang `hit`.
