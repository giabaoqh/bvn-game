# Target Control Mechanics (`SetTargetVelocity`, `SetTargetDamping`, `HurtFly`, Qi & `DefineHitVo`)

Tài liệu mô tả các cơ chế điều khiển trực tiếp trạng thái và tài nguyên mục tiêu hoàn thiện trong Phase 6A-5.2.

## 1. Vật lý Mục tiêu (`FighterCtrler.as` / `BaseGameSprite.as:305-380`)

- **`TypedAnimationEvent::SetTargetVelocity { vx_fp, vy_fp }`**:
  - Thiết lập `target.vx_fp = vx_fp`, `target.vy_fp = vy_fp`, đồng thời reset `target.damping_x_fp = 0`, `target.damping_y_fp = 0`.
  - **Không nhân dấu hướng caster** (`FighterCtrler::setTargetVelocity` truyền thẳng vector thế giới tới `BaseGameSprite.setVelocity`, khác với `move()` / `hurtFly()`).
  - Nếu `vy_fp < 0` khi mục tiêu đang chạm sàn, ngắt cờ chạm sàn để vận tốc hướng lên có hiệu lực.
- **`TypedAnimationEvent::SetTargetDamping { dx_fp, dy_fp }`**:
  - Gán `target.damping_x_fp = dx_fp` và `target.damping_y_fp = dy_fp` trong hệ `Q24.8` (`FP_SCALE = 256`).
- Hỗ trợ cả trên timeline fighter và từ bên trong `Attacker` (`owner_fighter_ctrler.setTargetVelocity/setTargetDamping` như `gaara_old/元件28_12.as:154,252`).

## 2. Đánh bay Cưỡng bức (`HurtFly`)

- **`TypedAnimationEvent::HurtFly { vx_fp, vy_fp }`** (`FighterMcCtrler.as` `_mc.playHurtFly(vx * direct, vy, false)`):
  - Xóa `move_target` đang khóa, chuyển fighter sang `CharacterMoveState::HurtFlying` (`as3_action_state = 22`).
  - Áp dụng `vx_fp * facing_sign` và `vy_fp`, `damping_x_fp = 0`, `damping_y_fp = 128` (`0.5`), `is_apply_g = true`; nếu `vy_fp < 0` thì tách khỏi sàn (`is_touch_floor = false`, `is_touch_bottom = false`, `is_in_air = true`).
  - Khắc phục hoàn toàn gap `naruto::hurtFly(-15, -5)` tại `鸣人全动作_2.as:4239`.

## 3. Hút / Trừ Qi Mục tiêu & Ghi đè HitVO Động (`Uryuu Ginreigojiaku`)

- **`ConditionExpr::TargetQiCmp { op, value }`**: Đọc `getTargetSP().qi`.
- **`TypedAnimationEvent::AddTargetQi { delta }`**: Cộng/trừ Qi của đối thủ, kẹp `[0, qi_max]`.
- **`TypedAnimationEvent::TransferTargetQiToSelf`**: Hút toàn bộ `target.qi` còn lại cộng cho bản thân và đặt `target.qi = 0` (`雨龙2_19.as:3560-3561`).
- **`TypedAnimationEvent::DefineHitVo { ... }`**: Lưu `HitVoOverride` động vào `FighterSimState::hit_vo_overrides` (ví dụ `defineAction("zh2", {...})` khi `getTargetState() == 22`).

Kiểm thử xác minh tại [phase6a5_2_target_control.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_2_target_control.rs).
