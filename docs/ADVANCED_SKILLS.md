# Advanced Skills & Bisha Mechanics (`Phase 4C-2`)

Tài liệu đối chiếu các kỹ năng nâng cao và cơ chế đặc biệt đã được port từ `FighterKeyCtrl.as`, `FighterMcCtrler.as`, `FighterCtrler.as`, `EffectCtrl.as` và timeline scripts của `ichigo.swf`.

## 1. Hệ thống điều khiển & Chi phí Qi

Khớp `FighterKeyCtrl.as` và `FighterMcCtrler.as`:
- **`必杀`** (`I` / `Numpad5` / `Period`): tiêu tốn `100` Qi (`can_use_qi(100)`).
- **`上必杀`** (`W+I` / `Up+Num5`): tiêu tốn `100` Qi.
- **`超必杀`** (`S+I` / `Down+Num5`): tiêu tốn `300` Qi.
- **`砍技1`** (`S+J` / `Down+Num1`), **`砍技2`** (`W+J` / `Up+Num1`).
- **`招2`** (`S+U` / `Down+Num4`), **`跳招`** (`U` / `Num4` khi đang ở trên không, tiêu tốn `air_hit_times_left`).
- **`摔1` / `摔2`** (`A/D+J` hoặc `A/D+U`): chỉ kích hoạt khi `check_allow_catch` đạt điều kiện của `FighterMcCtrler.allowCatch()` (`|self.y - opp.y| < 1px`, khoảng cách hurtbox `< 2px`, hướng mặt về phía đối thủ, đối thủ không ở trạng thái hurt/dead), bỏ qua phòng thủ thông thường (`hitType = 11, isBreakDef = true`).

## 2. Bisha Freeze-Frame (`EffectCtrl.bisha` / `endBisha`)

- Khi sự kiện `effect_ctrler.bisha(isSuper, face_id)` chạy trong timeline (ví dụ `ichigo` frame `487`, `618`, `673`; `ichigo_bankai` frame `525`, `689`):
  - `MatchSimState::freeze_owner = Some(caster_id)` và `freeze_face_id = Some(face_id)`.
  - Trong suốt thời gian `freeze_owner == Some(caster_id)`, chỉ caster tiến bước physics/animation/timeline (`justRenderAnimate`), còn đối thủ, mọi projectile, hit detection (`setRenderHit(false)`) và đồng hồ hiệp (`round_timer_secs`) đều tạm dừng.
  - Khi `effect_ctrler.endBisha()` chạy, `freeze_owner` trở về `None` và toàn bộ mô phỏng tiếp tục bình thường.

## 3. Hyper-Armor, Target Sensor & Cross-Up

- **Hyper-armor (`setSteelBody(enabled, is_super)` / `doSteelHurt`)**:
  - `ichigo` `砍技1` bật `is_steel_body = true` ở frame `186..198`.
  - Khi bị đánh trúng trong trạng thái `is_steel_body`, fighter nhận `65%` sát thương (hoặc `30%` với `is_super_steel_body`) mà không vào hitstun; giáp bị phá nếu `energy_overload` hoặc đòn đánh là `bisha` / `catch`.
- **Target Sensor (`setHitTarget(checker, target_clip)` / `renderCheckTargetHit`)**:
  - `ichigo` `招2` (`zh20atm` -> `招21`).
  - `ichigo_bankai` `招1` (`zh10atm` -> `招13`) kết hợp `setCross(true/false)`.
  - `ichigo_bankai` `跳招` (`tz0atm` -> `跳招3`) kết hợp `setTouchFloor("跳招2", true)` và `moveToTarget`.
- **Giới hạn phạm vi**: `ichigo_bankai` `万解` (`doWanKai(5)`) trỏ sang `ichigo_vizored`, chưa trích xuất asset trong Phase 4C nên giữ nguyên trạng thái `SkillSupportStatus::MissingAssets`.
