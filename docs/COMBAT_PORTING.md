# Combat System Porting (Phase 4B)

Tài liệu đối chiếu các quy tắc chiến đấu được port từ ActionScript 3 sang Rust trong Phase 4B.

## 1. Các class ActionScript 3 đã phân tích

- `HitVO.as` & `FighterHitModel.as`: Cấu trúc sát thương/đẩy lùi (`power`, `powerAdd`, `powerRate`, `hitType`, `isBreakDef`, `hitx`, `hity`, `hurtTime`, `hurtType`), ánh xạ tên display object `*atm` sang ID kỹ năng bằng cách bỏ hậu tố `"atm"` (`getHitVOByDisplayName`).
- `FighterActionState.as` & `FighterAction.as`: Trạng thái hành động (`NORNAL = 0`, `ATTACK_ING = 10`, `SKILL_ING = 11`, `JUMP_ING = 14`, `DASH_ING = 15`, `DEFENCE_ING = 20`, `HURT_ING = 21`, `HURT_FLYING = 22`, `HURT_DOWN = 23`, `DEAD = 30`, `WAN_KAI_ING = 50`).
- `FighterCtrler.as`: `defineAction`, `getCurrentRect` (công thức lật box va chạm khi `direct == -1`: `x = fighter.x - rect.x - rect.width`), `doWanKai`.
- `FighterMcCtrler.as`: `beHit`, `checkDefDirect`, `doDefenseHit`, `doBreakDefense`, `doHurt`, `doHurtAnimate`, `renderBeHitGap`, `renderDefensHiting`, `renderHurtAnimate`, `doAttack`, `doAirAttack`, `doSkill`, `doWaiKaiAction`, `setAttack`/`setZhao1..3`/`setDash`/`setJump`.
- `FighterMain.as`: `hpMax = 1000`, `energyMax = 100`, `qiMax = 300`, `renderEnergy`, `useEnergy`, `hit`, `beHit`, `useQi`, `addQi`.
- `GameMainLogicCtrler.as`: `checkHit` (kiểm tra va chạm đồng thời trên tick `renderAnimate` 30 FPS trước khi áp dụng `beHit`).
- `ConfigVO.as`, `KeyConfigVO.as`, `FighterKeyCtrl.as`, `GameKeyInput.as`: Bố trí phím P1/P2 mặc định (`W/S/A/D + J/K/L/U/I/O` và `Arrows + Numpad1..6`), `wankai = attack + jump`.
- `GameCtrl.as` & `GameRunDataVO.as`: Đồng hồ hiệp đấu (`fightTime = 60` giây, giảm mỗi `31` frame 30 FPS).

## 2. Những gì đã hoạt động thực sự trong Phase 4B

- **Đánh thường & Combo**: `砍1` → `砍2` → `砍3` (qua `mc_ctrler.setAttack(...)`) và đòn trên không `跳砍` (`attackAIR`) cho cả `ichigo` và `ichigo_bankai`.
- **Kỹ năng melee**: `招1` (`ichigo`), `招3` (`ichigo` và `ichigo_bankai`) kèm hiệu ứng tăng Qi `addQi(5)`.
- **Phòng thủ & Phá giáp**: `防御` (`Down`/`S`), kiểm tra đánh từ phía sau (`checkDefDirect`), chip damage `5%`, tiêu hao energy (`isBreakDef ? 90 : min(50, dmg/5)`), `doBreakDefense` (`hurtHoldFrame = 42`).
- **Biến hình Bankai**: `ichigo` có `qi >= 300` bấm `J + K` (`wankai`) → `万解` (`1000..1090`) → `doWanKai()` chuyển sang `ichigo_bankai` (`开场` `902..960` → `站立`), giữ nguyên `hp`, `energy`, `qi` còn lại, vị trí và hướng mặt.
- **Vòng đấu 2 người**: `MatchSimState` (`MATCH_STATE_VERSION = 1`), HP `1000`, Energy `100` hồi phục theo trạng thái, Qi `0..300`, Round Timer `60s`, KO (`RoundOver`).

## 3. Mở rộng hoàn thành trong Phase 4C

- **Đạn đạo (`fire`)**: `跳招` (`tzatm`, Sprite `1232`) và `必杀` (`bsatm`, Sprite `1858`) của `ichigo` sinh thực thể `SkillEntityState` độc lập, va chạm với đối thủ và đối kháng giữa hai projectile (`Bullet.beHit`).
- **Hyper-armor & Target Sensor**: `砍技1` (`setSteelBody`/`doSteelHurt`), `招2` (`zh20atm` -> `招21`), Bankai `招1` (`setCross` + `zh10atm` -> `招13`), Bankai `跳招` (`setTouchFloor` + `tz0atm` -> `跳招3` + `moveToTarget`).
- **Bisha & Vật**: `必杀`/`上必杀` (`100` Qi), `超必杀` (`300` Qi) với `bisha`/`endBisha` freeze-frame; `摔1`/`摔2` qua `allowCatch`.
- **Còn để lại Phase 5+**: Biến hình cấp 2 `ichigo_bankai` `万解` (`doWanKai(5)` -> `ichigo_vizored`), sàn nhiều tầng `FloorVO`.

Xem chi tiết tại [docs/PROJECTILE_SYSTEM.md](file:///home/giabaoqh/Projects/bvn-native/docs/PROJECTILE_SYSTEM.md), [docs/ADVANCED_SKILLS.md](file:///home/giabaoqh/Projects/bvn-native/docs/ADVANCED_SKILLS.md) và [docs/SKILL_COMPATIBILITY.md](file:///home/giabaoqh/Projects/bvn-native/docs/SKILL_COMPATIBILITY.md).
