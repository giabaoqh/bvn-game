# Verified Gameplay Rules — BVN 3.5

Bảng tổng hợp các thông số và luật game đã xác minh từ mã nguồn ActionScript 3 gốc.

| Nhóm | Thông số / Quy tắc | Giá trị gốc (AS3) | Nguồn |
| --- | --- | --- | --- |
| Tần số | Simulation / Animation | `60 Hz` / `30 FPS` (`SPEED_PLUS = 0.5`) | `GameConfig.as`, `GameCtrl.as` |
| Sinh lực & Khí | `hpMax` / `energyMax` / `qiMax` | `1000` / `100` / `300` | `GameConfig.as`, `FighterMain.as` |
| Hồi Energy (30 FPS) | Normal / Guard / Attack / Overload | `+2.0` / `+0.8` / `+1.1` / `+0.6` (gap `24` frames sau `useEnergy`) | `FighterMain.as:594-659` |
| Chi phí Dash | Mặt đất / Trên không | `20` / `30` energy | `FighterMcCtrler.as:1395-1424` |
| Tích Qi | Đánh trúng / Bị đánh | `+min(15, power*0.17)` / `+min(20, power*0.08)` | `FighterMain.as:550-584` |
| Phòng thủ | Chip damage / Tiêu hao Energy | `5%` sát thương / `min(50, dmg/5)` (hoặc `90` nếu `isBreakDef`) | `FighterMcCtrler.as:1975-2037` |
| Phá phòng thủ | `doBreakDefense` | `10%` sát thương, `hurtHoldFrame = 42`, đẩy `clamp(hitx, 5, 10)` | `FighterMcCtrler.as:2039-2082` |
| Hitstun (`hurtType=0`) | `hurtHoldFrame` | `max(4, round(hurtTime / 1000 * 30) + 3)`, `beHitGap = 4` | `FighterMcCtrler.as:1834-1857` |
| Hất văng (`hurtType=1`) | `hurtFly` | `vy = hity - (inAir ? 3 : 6)`, `damping = (0, 0.5)` | `FighterMcCtrler.as:1818-1872` |
| Đồng hồ trận đấu | `fightTime` | `60s`, giảm 1s mỗi `31` frame 30 FPS | `ConfigVO.as:25`, `GameCtrl.as:668-681` |
| Biến hình Bankai | `wankai` (`J+K`) | Tiêu hao `300` Qi, miễn nhiễm hit trong lúc gồng `万解` → `开场` | `FighterMcCtrler.as:1555-1568`, `FighterCtrler.as:499-510` |
