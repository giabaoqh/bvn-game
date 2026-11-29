# Reverse Engineering — Bleach vs Naruto 3.5

Tài liệu ghi nhận các kết quả đã xác minh trực tiếp từ `main.swf`, 12 module SWF nhúng (`imported/modules/*.swf`), cấu hình XML (`imported/assets/config/*.xml`) và nhân vật mẫu `ichigo.swf`.

## 1. Cấu trúc tổng thể của `main.swf`

- Định dạng: `FWS` v19, kích thước giải nén `99,374,375` bytes, `30.0 FPS`, `3` frames.
- Chứa `4` khối `DoABC` (413 class ActionScript 3 đã xuất ra `exported/main/scripts/`), `3` bảng `SymbolClass` và `13` tag `DefineBinaryData` (tag `87`):
  - `1` ZIP nhúng (`assets_zip`, chứa `486` file trong `imported/assets/`).
  - `12` SWF module nhúng (`imported/modules/*.swf`) đóng vai trò UI/Screen assets:
    - `8.swf` (`bigmap_swf`): Bản đồ thế giới Mosou (`big_map_mc`, `cloud_mc`, `point_mc`).
    - `9.swf` (`common_ui_swf`): Logo, màn hình thắng, UI dùng chung (`logo_movie`, `mc_win_all`, `mc_congratulations`).
    - `10.swf` (`dialog_ui_swf`): Các hộp thoại (`dialog_bg`, `dialog_confrim`, `dialog_select_fighter`).
    - `11.swf` (`extend_swf`): Thành phần mở rộng / tiện ích (tên symbol đã bị obfuscate).
    - `12.swf` (`fight_swf`): HUD trận đấu (`bsface_mc`, `hits_num_mc`, `energy_bar`, `player_pos_p1/p2`).
    - `13.swf` (`gameover_swf`): Màn hình Game Over (`stg_gameover_mc`).
    - `14.swf` (`howtoplay_swf`): Hướng dẫn chơi (`movie_howtoplay`).
    - `15.swf` (`loading_swf`): Màn hình tải (`loading_cover_mc`, `loading_fight_mc`, `loading_select_ui_mc`).
    - `16.swf` (`mosou_swf`): HUD chế độ Mosou (`mosou_enemyhpbarmc`, `mosou_hpbar_barmc`, `mosou_energy_bar`).
    - `17.swf` (`select_swf`): Màn hình chọn nhân vật & bản đồ (`select_item_mc`, `select_map_mc`, `selected_item_p1_mc`).
    - `18.swf` (`setting_swf`): Cài đặt & gán phím (`key_set_dialog_mc`, `keyset_mc`, `stg_set_ui`).
    - `22.swf` (`title_swf`): Màn hình tiêu đề & test (`stg_title`, `stg_test`).

## 2. Các class lõi trong Engine (`net.play5d.game.bvn`)

- **Game Loop & Config**:
  - `GameConfig`: `FPS_GAME = 60` (tần số logic/simulation), `FPS_ANIMATE = 30` (tần số animation timeline), `FPS_UI = 30`, trọng lực `G = 12`, `G_ADD = 1.2`, `G_ON_FLOOR = 4`.
  - `ctrl/GameRender.as`, `ctrl/GameLogic.as`, `ctrl/StateCtrl.as`, `ctrl/game_ctrls/GameCtrl.as`, `ctrl/game_ctrls/GameMainLogicCtrler.as`: Vòng lặp trận đấu, chuyển trạng thái màn hình và xử lý va chạm/camera.
- **Fighter & State Machine**:
  - `fighter/FighterMain.as`: Thực thể nhân vật chính (`qi`/`qiMax = 300`, `energy`/`energyMax = 100`, `fzqi`/`fzqiMax = 100`, `speed = 6`, `jumpPower = 15`, `jumpTimes = 2`, `airHitTimes = 1`, `actionState`).
  - `fighter/FighterActionState.as`: Trạng thái hành động (`NORNAL = 0`, `ATTACK_ING = 10`, `SKILL_ING = 11`, `BISHA_ING = 12`, `BISHA_SUPER_ING = 13`, `JUMP_ING = 14`, `DASH_ING = 15`, `HURT_ACT_ING = 16`, `DEFENCE_ING = 20`, `HURT_ING = 21`, `HURT_FLYING = 22`, `HURT_DOWN = 23`, `HURT_DOWN_TAN = 24`, `DEAD = 30`, `FREEZE = 40`, `WAN_KAI_ING = 50`, `KAI_CHANG = 60`, `WIN = 61`, `LOSE = 62`).
  - `fighter/FighterAction.as`: Bảng tên frame/hành động hiện tại (`moveLeft`, `moveRight`, `defense`, `jump`, `dash`, `attack`, `skill1`, `skill2`, `zhao1..3`, `catch1..2`, `bisha`, `bishaUP`, `bishaSUPER`, `waiKai`, `attackAIR`, `skillAIR`, `bishaAIR`).
- **Animation, Hitbox & Timeline**:
  - `fighter/FighterMC.as` & `fighter/ctrler/FighterMcCtrler.as`: Điều khiển MovieClip nhân vật, cache vùng va chạm (`McAreaCacher` cho `"body"` = hurtbox `bdmn`, `"hit"` = hitbox `*atm`, `"hit_check"`).
  - `fighter/models/HitVO.as` & `fighter/models/FighterHitModel.as`: Dữ liệu đòn đánh (`id`, `power`, `powerAdd`, `powerRate`, `hitType`, `isBreakDef`, `hitx`, `hity`, `hurtTime`, `hurtType`, `slowDown`, `checkDirect`, `currentArea`).
- **Input, AI & Projectiles**:
  - `fighter/ctrler/FighterKeyCtrl.as` & `utils/KeyBoarder.as`: Đọc input người chơi.
  - `fighter/ctrler/FighterAICtrl.as`, `fighter/ctrler/ai/FighterAILogic.as`, `FighterAILogicBase.as`: Logic AI dùng các vùng cảm biến `AImain` / `AI面_*`.
  - `fighter/Bullet.as`, `fighter/FighterAttacker.as`, `fighter/Assister.as`: Đạn/chiêu thức tách rời và nhân vật hỗ trợ.

## 3. Cấu trúc MovieClip, Nested Timeline, `SymbolClass` & `startFrame`

Kiểm tra trực tiếp `imported/assets/fighter/ichigo.swf` và `FighterMain.as`:
1. Mỗi file `.swf` nhân vật chứa một `MovieClip` gốc (`main_mc`, `SymbolClass` hoặc class gốc của SWF).
2. `FighterMain.as` (dòng 393) nhảy tới biến thể tương ứng bằng công thức:
   ```actionscript
   _mainMc.gotoAndStop(data ? data.startFrame + 1 : 2);
   ```
   - `main_mc` có `5` frame (`frame1` chỉ gọi `stop()`):
     - `startFrame = 1` → `frame2` (`一护全动作_2`, Sprite `1541`, 1172 frames, 38 frame labels).
     - `startFrame = 2` → `frame3` (`一护万解全动作_16`, Sprite `499`, 1112 frames, 44 frame labels).
     - `startFrame = 3` → `frame4` (`一护全动作_32`, Sprite `1682`, 1260 frames, 48 frame labels).
     - `startFrame = 4` → `frame5` (`一护虚化全动作_63`, Sprite `993`, 1129 frames, 40 frame labels).
3. Bên trong mỗi frame của `main_mc` là một **nested MovieClip** (`mc`) chứa toàn bộ timeline animation (tại `30 FPS`), các frame label tiếng Trung (`站立`, `走`, `瞬步`, `砍1`, `招1`, `必杀`, `超必杀`, `万解`, v.v.), hộp hurtbox (`bdmn`), hộp hitbox (`k1atm`, `zh1atm`, `bsatm`, ...), và vùng AI (`AImain`).

## 4. Phân tách hành vi: ActionScript vs Timeline

- **Do ActionScript trong `main_mc.as` định nghĩa (theo từng biến thể)**:
  - Đăng ký thông số đòn đánh qua `this.defineAction(id, { power, hitType, hitx, hity, hurtTime, hurtType, isBreakDef })`.
- **Do Engine ActionScript (`main.swf`) điều khiển**:
  - Vòng lặp 60 FPS, đọc phím (`FighterKeyCtrl`), chuyển `FighterActionState`, trọng lực `G`/`G_ADD`, tính sát thương (`HitVO.getDamage()`), kiểm tra chạm sàn/tường, quản lý `qi`/`energy`/`fzqi`, và AI.
- **Do Frame Script trên Nested Timeline (`一护全动作_2.as`, `一护万解全动作_16.as`) điều khiển**:
  - Gọi ngược vào `$mc_ctrler`, `$fighter_ctrler`, `$effect_ctrler` tại các frame cụ thể:
    - Chuyển động tức thời / vận tốc theo frame: `move`, `movePercent`, `damping`, `dampingPercent`, `dash`, `dashStop`, `stopMove`, `isApplyG`, `moveToTarget`.
    - Kích hoạt đòn/cửa sổ combo/cancel: `setAttack`, `setSkill1`, `setSkill2`, `setZhao1..3`, `setBisha`, `setBishaUP`, `setBishaSUPER`, `setDash`, `setJump`, `setTouchFloor`, `setHitTarget`.
    - Vòng lặp & kết thúc: `loop`, `stop`, `idle`, `endAct`, `addQi`, `fire`, `doWanKai`, `setSteelBody`.
    - Hiệu ứng & rung màn hình: `walk`, `dash`, `shadow`, `endShadow`, `bisha`, `endBisha`, `shake`, `startShake`, `shine`, `startWanKai`.

## 5. Khác biệt chính giữa Ichigo thường và Ichigo Bankai (đã xác minh)

- `ichigo` (`startFrame="1"`, Sprite `1541`, 1172 frames, 38 labels):
  - Trong `frame2` của `main_mc.as` định nghĩa `20` action: `tk`, `tz`, `k1`, `k2`, `k3`, `kj1`, `kj21`, `kj2`, `zh1`, `zh2`, `zh3`, `sh1`, `sh12`, `sh2`, `sh22`, `bs1`, `bs`, `sbs`, `cbs`.
  - Có frame label biến hình `万解` (frame 1000) và `万解S` (frame 1100).
- `ichigo_bankai` (`startFrame="2"`, Sprite `499`, 1112 frames, 44 labels):
  - Trong `frame3` của `main_mc.as` định nghĩa `20` action với danh sách chiêu khác: có `zh21`, `sbs2`, không có `bs1`.
  - Timeline có thêm các biến thể chiêu trên không/mặt đất (`跳招loop`, `跳招2`, `跳招3`, `砍技2x`, `招12`, `招12x`, `招13`) và gọi thêm các API như `$fighter_ctrler.moveToTarget`, `$fighter_ctrler.setCross`, `$mc_ctrler.setAttackAIR`, `$mc_ctrler.setSkill2`, `$mc_ctrler.isApplyG`.
