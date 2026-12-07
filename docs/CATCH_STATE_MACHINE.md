# Catch State Machine (`setCatch1` / `setCatch2` & `MoveTarget`) — Phase 6A-5.1

Đặc tả máy trạng thái vật/ném (`setCatch1`, `setCatch2`, `allowCatch`) và quyền sở hữu trọng lực `MoveTarget` / `setTargetApplyG`, đối chiếu trực tiếp từ ActionScript 3 gốc của BVN 3.5.

## 1. Tham chiếu ActionScript 3 gốc

- `FighterMcCtrler.as:393-409`, `801-808`, `1261-1262`, `1535-1543`, `2129-2168`:
  - `setAllAct()` và `setMoveAction()` tự động mở mặc định `catch1 = "摔1"` và `catch2 = "摔2"` (`CancelWindows::arm_default_catches()`).
  - Trong chuỗi đòn đánh, `setCatch1(clip)` / `setCatch2(clip)` mở cửa sổ cancel có điều kiện sang đòn vật nếu thỏa mãn `allowCatch`.
- `FighterKeyCtrl.as:129-137` & `renderFloorAction()`:
  - Tổ hợp hướng (`left`/`right`) + `attack` (nếu `catch1` mở) và `left`/`right` + `skill` (nếu `catch2` mở) khi `allowCatch == true` được ưu tiên kiểm tra **trước** đòn thường (`砍1`) và chiêu thức.
- `HitVO.as:86-89`:
  - Đòn vật sử dụng `hitType = 11` và `isBreakDef = true`, bỏ qua phòng thủ (`Defending`) và `is_steel_body` / `is_super_steel_body`.

## 2. Điều kiện `check_allow_catch` (`src/simulation/mod.rs`)

1. Đối thủ không ở trạng thái `Dead` hoặc `is_hurting()`.
2. Độ lệch tung độ `|self.y_fp - opp.y_fp| < FP_SCALE` (cùng độ cao mặt đất).
3. Hurtbox đầu tiên của cả hai đấu sĩ tồn tại ở frame nguồn hiện tại, đang hướng mặt về phía đối thủ, và khoảng cách ngang giữa hai hurtbox `< 2 * FP_SCALE`.

## 3. Sửa lỗi sở hữu `is_apply_g` & `MoveTarget` (Phase 6A-4.3 Baseline Audit)

Trong Phase 6A-4.3 trước đây, `enter_idle`, `DoWanKai`, và `apply_be_hit` có thể xóa `move_target = None` mà quên khôi phục trọng lực đối thủ hoặc ép cứng `is_apply_g = true` kể cả khi đối thủ vốn đã có `is_apply_g = false` (ví dụ đang dash hoặc đang bị `setTargetApplyG(false)`).

Phase 6A-5.1 khắc phục triệt để qua:
- `MoveTargetState::prev_target_apply_g: bool`: lưu lại `is_apply_g` gốc của mục tiêu tại thời điểm kích hoạt `moveTarget` (và cập nhật khi `SetTargetApplyG` tác động).
- Mọi đường dọn dẹp (`EndAct`, `tick_animate_timers`, `DoWanKai`, `enter_idle`, `apply_be_hit`, `renderCheckTargetHit`, `KO`) đều dùng helper thống nhất khôi phục `fighters[target_idx].is_apply_g = mt.prev_target_apply_g`.
- `TypedAnimationEvent::SetTargetApplyG(bool)`: xử lý chính xác `getTargetSP().getCtrler().getMcCtrl().isApplyG(false/true)` trên `aizen` và các nhân vật khác.
