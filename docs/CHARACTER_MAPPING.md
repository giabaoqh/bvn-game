# Character Mapping — Ichigo (Nhân vật thử nghiệm đầu tiên)

Dữ liệu đối chiếu trực tiếp từ `imported/assets/config/fighter.xml`, `imported/assets/fighter/ichigo.swf` và `exported/ichigo/scripts/main_mc.as`.

## 1. Các biến thể dùng chung `fighter/ichigo.swf`

| ID (`fighter.xml`) | Tên hiển thị | `startFrame` | Frame trong `main_mc` | Class Timeline (`ichigo_fla`) | `DefineSprite` ID | Số Frame | Số Frame Label |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `ichigo` | 黑崎·一护 | `1` | `frame2` | `一护全动作_2` | `1541` | `1172` | `38` |
| `ichigo_bankai` | 黑崎·一护 卍解 | `2` | `frame3` | `一护万解全动作_16` | `499` | `1112` | `44` |
| `ichigo_vizored_half` | 黑崎·一护 半虚 | `3` | `frame4` | `一护全动作_32` | `1682` | `1260` | `48` |
| `ichigo_vizored` | 黑崎·一护 虚化 | `4` | `frame5` | `一护虚化全动作_63` | `993` | `1129` | `40` |

*(Ghi chú: `ichigo_zero`, `ogihci`, `ogihci_bankai` nằm trong file riêng `fighter/ichigo_zero.swf` với `startFrame` `1`, `2`, `3`.)*

## 2. Đối chiếu Skill (`defineAction`) giữa `ichigo` và `ichigo_bankai`

- **`ichigo` (`main_mc.frame2`, 19 action)**:
  `tk`, `tz`, `k1`, `k2`, `k3`, `kj1`, `kj21`, `kj2`, `zh1`, `zh2`, `zh3`, `sh1`, `sh12`, `sh2`, `sh22`, `bs1`, `bs`, `sbs`, `cbs`.
- **`ichigo_bankai` (`main_mc.frame3`, 19 action)**:
  `tk`, `tz`, `k1`, `k2`, `k3`, `kj1`, `kj21`, `kj2`, `zh1`, `zh2`, `zh21`, `zh3`, `sh1`, `sh12`, `sh2`, `sh22`, `bs`, `sbs`, `sbs2`, `cbs` *(tổng 20 action; có `zh21`, `sbs2`, không có `bs1`)*.

## 3. Ánh xạ Frame Labels chính (`ichigo` vs `ichigo_bankai`)

| Nhóm hành động | Frame Label gốc | Frame bắt đầu (`ichigo` / Sprite 1541) | Frame bắt đầu (`ichigo_bankai` / Sprite 499) |
| --- | --- | --- | --- |
| Đứng / Di chuyển | `站立`, `走`, `瞬步` | `1`, `10`, `34` | `1`, `10`, `35` |
| Nhảy | `起跳`, `跳`, `跳中`, `落`, `落地` | `54`, `59`, `64`, `69`, `74` | `55`, `62`, `70`, `76`, `82` |
| Không chiến | `跳砍`, `跳招` (+ biến thể Bankai) | `87`, `102` | `94`, `110` (+ `跳招loop`:115, `跳招2`:123, `跳招3`:141) |
| Đánh thường | `砍1`, `砍2`, `砍3` | `126`, `143`, `163` | `159`, `176`, `196` |
| Combo / Biến thể | `砍技1`, `砍技2` (+ `砍技2x`) | `185`, `237` | `218`, `1074` (`砍技2x`: 252) |
| Kỹ năng (Skill) | `招1`, `招2`, `招21`, `招3` (+ Bankai `招12`, `招12x`, `招13`) | `273`, `305`, `319`, `367` | `287`, `360`, `388`, `417` (+ `302`, `303`, `331`) |
| Vật (Throw) | `摔1`, `摔2` | `404`, `446` | `450`, `479` |
| Tất sát (Bisha) | `必杀`, `上必杀`, `超必杀` | `485`, `616`, `670` | `522`, `591`, `686` |
| Phòng thủ / Trúng đòn | `防御`, `防御恢复`, `被打`, `击飞`..`起身` | `752`..`840` | `792`..`878` |
| Trận đấu / Biến hình | `开场`, `胜利`, `失败`, `万解` | `860`, `940`, `970`, `1000` (`万解S`: 1100) | `902`, `979`, `1019`, `1050` |

## 4. Instance con dùng cho va chạm & AI trong `ichigo_fla`

Xác minh từ khai báo biến của `一护全动作_2` và `一护万解全动作_16`:
- `bdmn`: Hurtbox thân nhân vật.
- `AImain`: Vùng kiểm tra khoảng cách của AI.
- `*atm` (`k1atm`, `k2atm`, `k3atm`, `kj1atm`, `kj2atm`, `kj21atm`, `tkatm`, `tzatm`, `zh1atm`, `zh2atm`, `zh3atm`, `sh1atm`, `sh12atm`, `sh2atm`, `sh22atm`, `bsatm`, `sbsatm`, `cbsatm`, v.v.): Hitbox tương ứng từng action ID trong `defineAction`.

## 5. Kết quả chuyển đổi Phase 2 (đã xác minh)

| Biến thể | `timeline_frames` | `empty_frames` | `unique_sprites` | `deduplicated_frames` | `atlas_pages` | Tổng dung lượng atlas | Frame có collision/AI |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `ichigo` | `1172` | `0` | `344` | `828` | `2` | `2,451,368` bytes | `757` |
| `ichigo_bankai` | `1112` | `4` (`608, 609, 610, 1112`) | `305` | `803` | `3` | `3,624,184` bytes | `716` |
| `ichigo_vizored` | `1129` | `4` (`386, 387, 542, 543`) | `297` | `828` | `4` | `3,731,223` bytes | `832` |
| `naruto` | `1444` | `1` (`906`) | `423` | `1020` | `2` | `2,114,335` bytes | `806` |
| `naruto_oneTail` | `1165` | `4` (`1162..1165`) | `334` | `827` | `3` | `2,777,572` bytes | `733` |

## 6. Naruto Variants (`fighter/naruto.swf`, Phase 4D)

| ID (`fighter.xml`) | `startFrame` | `DefineSprite` ID | Frames | Labels | `speed` / `jumpPower` / `heavy` | `defenseType` | Biến hình |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `naruto` | `1` | `1732` (`鸣人全动作_2`) | `1444` | `46` | `8` / `15` / `3` | `1` (`HAND`) | `万解` -> `naruto_oneTail` |
| `naruto_oneTail` | `2` | `1065` (`鸣人九尾全动作_20`) | `1165` | `43` | `10` / `15` / `4` | `1` (`HAND`) | `万解` -> `naruto_fourTail` (`MissingAssets`) |
| `naruto_fourTail` | `3` | `1877` (`四尾全动作_31`) | `1175` | - | `10` / `15` / `5` | `1` (`HAND`) | Ngoài phạm vi Phase 4D |
