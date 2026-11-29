# Stage & Multi-Floor Fixed-Point Physics (`Phase 4D-2B`)

Mô phỏng va chạm biên sàn đấu, platform `FloorVO` nhiều tầng và tụt tầng (`doJumpDown`) hoàn toàn bằng số nguyên fixed-point Q24.8 (`FP_SCALE = 256`) trong [src/simulation/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/simulation/mod.rs).

## 1. Quy tắc va chạm sàn `GameLogic.isInAir` & `FloorVO.hitTest`

Theo [GameLogic.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/ctrl/GameLogic.as) và [FloorVO.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/map/FloorVO.as):

1. Nếu `vy_fp < 0`: đấu sĩ đang bay lên → `is_touch_bottom = false`, `current_floor_idx = None`, ở trên không (`in_air = true`).
2. Nếu `y_fp > stage.player_bottom_fp - FLOOR_SNAP_MARGIN_FP (12 * 256)`: khóa `y_fp = stage.player_bottom_fp`, `is_touch_bottom = true`, `current_floor_idx = None`, đứng đất chính.
3. Chỉ xét đáp lên platform `FloorVO` khi tốc độ rơi thỏa `vy_fp < 5 * SPEED_PLUS (640 fp = 2.5 px/tick)`.
4. Điều kiện tiếp xúc `FloorVO.hit_test` với dung sai `FLOOR_VO_MARGIN_FP = 5 * 256`:
   `y_fp > y - margin && y_fp < y + margin && x_fp > x_from && x_fp < x_to`.
5. Nếu vượt khỏi mép `[x_from, x_to]` khi đi bộ: `current_floor_idx = None`, chuyển trạng thái rơi tự nhiên.

## 2. Cơ chế Drop-Through (`doJumpDown` — `S + K`)

Theo [FighterMcCtrler.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/fighter/ctrler/FighterMcCtrler.as#L1448-L1462):
- Chỉ áp dụng khi đang đứng trên `FloorVO` (`!is_touch_bottom`).
- Bấm `S + K` (`down && jump_just_pressed`): đặt `vy_fp = 5 * 256` (`>= 640`), `damping_y_fp = 256`, `y_fp += 256` (`+1 px`), `jump_times_left = 0`, thoát `current_floor_idx`, chuyển clip `"落"`.

## 3. Tách biệt Camera khỏi Simulation

- Biên ngang vật lý của đấu sĩ khóa cố định theo `[stage.left_fp + 10 * 256 .. stage.right_fp - 10 * 256]` (`desert`: `10..1990`, `shuangji`: `10..990`).
- Camera theo dõi trung điểm 2 đấu sĩ và lớp `bg` ghim viewport nằm hoàn toàn trong [`sync_stage_layers_and_camera`](file:///home/giabaoqh/Projects/bvn-native/src/rendering/mod.rs), tuyệt đối không đọc/ghi ngược trạng thái mô phỏng.
