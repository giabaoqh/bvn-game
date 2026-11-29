# Physics Porting & Character State Machine (Phase 4A)

Tài liệu đối chiếu trực tiếp từ mã nguồn ActionScript 3 đã trích xuất tại `exported/main/scripts/` và `exported/ichigo/scripts/`.

## 1. Các class ActionScript 3 đã phân tích

- `GameConfig.as`: Các hằng số toàn cục (`FPS_GAME = 60`, `FPS_ANIMATE = 30`, `SPEED_PLUS = 30 / 60 = 0.5`, `G = 12`, `G_ADD = 1.2`, `G_ON_FLOOR = 4`, `JUMP_DELAY_FRAME = 2`, `JUMP_DELAY_FRAME_AIR = 1`, `JUMP_DAMPING = 0.5`, `X_SIDE_OFFSET = 10`, `GAME_SIZE = (800, 600)`).
- `BaseGameSprite.as`: Vị trí `_x`, `_y` (hệ Flash Y-down), `_velocity`, `_damping`, `_g`, `move(dx, dy)` nhân `SPEED_PLUS`, `renderVelocity()` + `KyoUtils.num_wake`, `applayG(12)`, `setInAir(bool)`.
- `FighterMain.as`: Biến thể gốc (`speed = 6`, `jumpPower = 15`, `heavy = 2`, `jumpTimes = 2`, `airHitTimes = 1`), `jump()`, `render()`, `renderAnimate()`.
- `FighterActionState.as` & `FighterAction.as`: Hằng số trạng thái (`NORNAL = 0`, `JUMP_ING = 14`, `DASH_ING = 15`, ...) và cờ hành động.
- `FighterMcCtrler.as` & `FighterMC.as`: Vòng lặp `render()` (60 Hz) và `renderAnimate()` (30 FPS), `doMove`/`renderMoving`, `doAirMove`, `doJump`/`doAirJump`/`renderJumpAnimate`, `fall()`, `touchFloor()`, `doDash()`, `idle()`, `_renderMainAnimate` (`goFrame(label, play)`).
- `GameMainLogicCtrler.as`, `GameLogic.as`, `GameCtrl.as`: Thứ tự cập nhật trong mỗi tick 60 Hz (`fixGameSpritePosition` → `isInAir` → `applayG` → `setInAir` → `render()` → `renderAnimate()` mỗi 2 tick).
- `exported/ichigo/scripts/main_mc.as`: Thông số riêng của nhân vật:
  - `ichigo` (`frame2`): `speed = 8`, `jumpPower = 15`, `heavy = 3`.
  - `ichigo_bankai` (`frame3`): `speed = 12`, `jumpPower = 17`, `heavy = 3`.

## 2. Quy tắc chuyển động, trọng lực & fixed-point

- **Fixed-point**: Q24.8 (`FP_SCALE = 256`, `1.0 px = 256`).
  - Quy tắc làm tròn: `round(value * 256.0) as i32`.
  - `SPEED_PLUS = 0.5` → `128` (chính xác).
  - `G = 12` → `3072` (chính xác).
  - `G_ADD * SPEED_PLUS = 1.2 * 0.5 = 0.6` → `154` (`154/256 = 0.6015625`, sai số `+0.0015625 px/tick`).
  - `G_ON_FLOOR = 4` → `1024` (chính xác).
  - `JUMP_DAMPING = 0.5` → `128` (chính xác).
  - `dash(2.3)` → `589` (`589/256 = 2.30078125`, sai số `+0.00078125`).
- **Tích phân vận tốc & trọng lực (`60 Hz`)**:
  - Khi nhảy (`jump()`): `_g = 0`, `vy = -jumpPower`, `damping.y = 0.5`.
  - Trong khi `vy < 0`: `applayG` **không** tích lũy trọng lực; `renderVelocity` di chuyển `y += vy * 0.5` và giảm `|vy|` bằng `num_wake(vy, 0.5)` mỗi tick cho tới khi `vy == 0` (sau ~30 tick = 0.5s cho `jumpPower=15`).
  - Khi `vy > -jumpPower * 0.35`: chuyển clip từ `"跳"` sang `"跳中"`.
  - Khi `vy >= 0`: chuyển sang `Falling` (`"落"`), `applayG(12)` tăng `_g` thêm `0.6`/tick tới tối đa `12`, di chuyển `y += _g * 0.5`/tick.
  - Khi `vy >= 0` và `y > floor_y - 12`: `GameLogic.isInAir` bám về `floor_y`, kích hoạt `Landing` (`"落地"`), hồi `jumpTimes = 2` và quay về `Idle` (`"站立"`) khi timeline gặp `mc_ctrler.idle()`.
- **Di chuyển ngang & rẽ hướng**:
  - Trên mặt đất (`Walking`): đổi `facing_right` theo hướng nhấn, `vx = direct * speed` (`dx = vx * 0.5` mỗi tick 60 Hz).
  - Trên không (`doAirMove`): dịch chuyển `x += move_dir * speed * 0.5` **nhưng không đổi `facing_right`**.
  - Biên sân khấu: `[-390, +390]` (`800px` với `X_SIDE_OFFSET = 10`).

## 3. Hành vi chưa xác minh hoặc để lại cho Phase 4B

- Hệ thống sàn nhiều tầng (`FloorVO` của map cụ thể) chưa tích hợp vì mới chạy trên sàn phẳng chuẩn.
- Năng lượng (`energy = 100`, chi phí `dash = 20` / `airDash = 30`) và chiến đấu (`HitVO`, hurtbox/hitbox collision, hitstun, cancel windows, `fire`, `moveToTarget`, `setCross`) được giữ ở Phase 4B.
- Các nested MovieClip tự chạy (`currentFrameLabel != "stop"`) chưa chạy độc lập trong renderer.
