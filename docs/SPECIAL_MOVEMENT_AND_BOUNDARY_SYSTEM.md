# Special Movement, Timeline Variables, Speed Buffs & Map Boundary Behavior

Tài liệu mô tả các cơ chế di chuyển đặc biệt, biến điều khiển timeline, buff tốc độ và điều kiện năng lượng/không gian hoàn thiện trong Phase 6A-5.2.

## 1. Bulk Cancel Unlock (`SetAllAct`) & Buff Tốc độ (`SpeedUp`)

- **`TypedAnimationEvent::SetAllAct`**:
  - Mở khóa đồng loạt toàn bộ cancel windows cơ bản (`attack`, `skill1`, `skill2`, `zhao1..3`, `dash`, `jump`, `air_move`, `bisha`, `bisha_up`, `bisha_super`, `bisha_air`, `attack_air`, `skill_air`), tương ứng mẫu combo tự do trong `karin` (`卡卡西_2.as:3495`).
- **`TypedAnimationEvent::SpeedUp { delta_fp, duration_ticks }`** (`FighterBuffCtrler.as:29-119`, `GameConfig.FPS_GAME = 60`):
  - Cộng `delta_fp` vào `effective_speed_fp()` trong đúng `duration_ticks = round(hold_secs * 60)` tick của mô phỏng `60 Hz` (ví dụ `yoruichi` `speedUp(1.5, 12)` -> `+384` Q24.8 trong `720` ticks).
  - Tự động đặt `speed_buff_active = true`, chỉ ảnh hưởng tới tốc độ di chuyển của fighter (không làm sai lệch `60 Hz` tick rate hay `slowDown`), và tự động khôi phục giá trị gốc khi hết hạn (`EndBuff_yoruichi`) hoặc reset vòng.
  - Kết hợp với `ConditionExpr::SpeedBuffActive`, `ConditionExpr::FighterEnergyCmp`, và `TypedAnimationEvent::AddEnergy` (`yoruichi` `energy >= 70` -> `energy += 10` và `movePercent(1.6 + 13.5 / speed, 0)`).

## 2. Biến Timeline Tất định & Di chuyển Tỉ lệ (`MoveOnceScaledVar`)

- **`FighterSimState::timeline_vars: BTreeMap<String, i32>`**:
  - Lưu các biến điều khiển khung hình trên timeline AS3 gốc như `yh`, `dist` (`kakashi_kamui`), `loops` (`karin`), `Loop_num` (`uryuu_ginreigojiaku`), được hash trực tiếp vào `state_hash()` và nhân bản nguyên vẹn qua GGRS rollback.
  - `TypedAnimationEvent::SetTimelineVar`, `TypedAnimationEvent::AddTimelineVar`, `ConditionExpr::VarCmp` hỗ trợ cả `if / else` lẫn `switch (parent.yh) { case K: ... }`.
  - `TypedAnimationEvent::MoveOnceScaledVar { var_name, num, den, dy_fp }`: Di chuyển một lần chính xác theo số học nguyên `((val * num * FP_SCALE) / den) * facing_sign` không qua `f32`/`f64`.

## 3. Điều kiện Không trung Mục tiêu & Ranh giới Bản đồ

- **`ConditionExpr::TargetIsInAir`**: Ánh xạ `target.isInAir` (`kakashi/卡卡西全动作_2.as:2926`), giúp chọn nhánh `moveToTarget(50, 0, true)` khi đối thủ ở mặt đất và `moveToTarget(50, 50, true)` khi đối thủ ở trên không.
- **`SetCrossMap`**: Cho phép thực thể `Attacker` giữ hay vượt biên bản đồ theo `allow_cross_x` / `allow_cross_bottom`.

Kiểm thử xác minh tại [phase6a5_2_special_movement.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_2_special_movement.rs).
