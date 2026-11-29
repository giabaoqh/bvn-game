# Character Expansion & Transformation Chains (`Phase 4D-1`)

Tài liệu đặc tả quá trình mở rộng nhân vật sang `ichigo_vizored`, `naruto`, `naruto_oneTail`, cơ chế biến hình dữ liệu hóa (`doWanKai`) và thực thể `addAttacker`.

## 1. Chuỗi biến hình Ichigo

- `ichigo` (`DefineSprite_1541`, `startFrame="1"`, `root_frame=2`, `speed=8`, `jumpPower=15`, `heavy=3`)
  - Khi `Qi >= 300` và bấm `J+K`: chạy clip `"万解"`, sự kiện `$fighter_ctrler.doWanKai()` (`param=0 -> target_root_frame=3 -> ichigo_bankai`) chuyển sang `ichigo_bankai`, bảo toàn `hp`, `energy_fp`, `fzqi_fp`, `x_fp`, `y_fp`, `facing_right`.
- `ichigo_bankai` (`DefineSprite_499`, `startFrame="2"`, `root_frame=3`, `speed=12`, `jumpPower=17`, `heavy=3`)
  - Khi `Qi >= 300` và bấm `J+K`: chạy clip `"万解"`, sự kiện `$fighter_ctrler.doWanKai(5)` (`target_root_frame=5 -> startFrame="4" -> ichigo_vizored`) chuyển sang `ichigo_vizored`.
- `ichigo_vizored` (`DefineSprite_993`, `startFrame="4"`, `root_frame=5`, `speed=14`, `jumpPower=19`, `heavy=4`)
  - `1129` timeline frames, `40` clips, `24` actions (`k1..k5`, `tz`, `tz1`, `tk`, `kj1..kj2`, `zh1..zh3`, `sh1..sh23`, `bs`, `sbs`, `cbs`, `cbs1`), `832` collision frames, `6` nested child sprites (`1266, 1402, 1635, 1912, 2010, 344`).
- Lưu ý: `ichigo` `"万解S"` (`doWanKai(4)`) trỏ `ichigo_vizored_half` nằm ngoài phạm vi Phase 4D nên được đánh dấu trung thực là `MissingAssets`.

## 2. Naruto & Biến thể Nhất Vĩ (`naruto_oneTail`)

- `naruto` (`DefineSprite_1732`, `startFrame="1"`, `root_frame=2`, `speed=8`, `jumpPower=15`, `heavy=3`, `defenseType=1`):
  - `1444` timeline frames, `46` clips, `31` actions, `806` collision frames, `2` projectile `fire()` (`zh1atm`, `zh2atm` kèm nhãn `"timeout": 9` theo `Bullet.as:388-390`), `4` thực thể `$mc_ctrler.addAttacker(...)` (`fenshen` `1658`, `fenshen2` `559`, `fensheng` `767` `moveToTarget`, `lxw` `1238` `applyG=false`), và `万解 -> naruto_oneTail`.
- `naruto_oneTail` (`DefineSprite_1065`, `startFrame="2"`, `root_frame=3`, `speed=10`, `jumpPower=15`, `heavy=4`, `defenseType=1`):
  - `1165` timeline frames, `43` clips, `21` actions, `733` collision frames, `9` nested child sprites.
  - `万解` của `naruto_oneTail` trỏ tới `naruto_fourTail` (ngoài phạm vi Phase 4D) nên trả `MissingAssets` và từ chối kích hoạt an toàn.

## 3. Khắc phục Obfuscation FFDec & Audit Regression

- [tools/extract_animations.py](file:///home/giabaoqh/Projects/bvn-native/tools/extract_animations.py) phân giải lệnh dạng `§§pop().method(...)` và phục hồi `§§push(...)` theo thứ tự VM AVM2, giúp trích xuất chính xác cả `bs1atm`, `zh1atm` của `ichigo` lẫn `fensheng` của `naruto`.
- Sửa double-render nested child qua cờ `replaces_parent` (`NestedPlacement`) và sửa key trùng `AudioEventDeduplicator` bằng bộ đếm đơn điệu `seq: u16` trong [src/simulation/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/simulation/mod.rs).
