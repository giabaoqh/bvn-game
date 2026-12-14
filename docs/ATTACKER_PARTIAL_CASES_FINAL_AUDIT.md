# Kiểm toán 17 trường hợp addAttacker

Đối chiếu `projectiles.json`, dữ liệu stance và display list của SWF cục bộ. Tất cả cấu hình bên dưới hiện có 0 frame sát thương và 0 frame probe trong dữ liệu native. Mã **E** chỉ marker được tham chiếu nhưng ID chưa phân giải được thành sprite hoặc shape bằng bộ đọc hiện tại. Mã **G** chỉ trường hợp chưa đủ bằng chứng để xác định loại va chạm. Các kết quả này giữ trạng thái `Partial` của `addAttacker`.

| Fighter | Tên attacker | Symbol native | Marker hoặc hành vi quan sát được | Phân loại |
| --- | --- | --- | --- | --- |
| Orochimaru | `zzz1` | 245 | `kj2atm` tham chiếu ID 590 | E |
| Orochimaru | `snake` | 576 | `sbsatm` tham chiếu ID 246 | E |
| Deidara | `su` | 380 | Không tìm thấy marker có tên trên timeline trực tiếp | G |
| Konan | `zh2mc` | 553 | `zh2atm` tham chiếu ID 33 | E |
| Konan | `aabb` | 342 | `zh31atm` và `zh3atm` cùng tham chiếu ID 33 | E |
| Konan | `sbsmc` | 157 | `sbs1atm` và `sbsatm` cùng tham chiếu ID 33 | E |
| Pain | `zh20` | 350 | Không tìm thấy marker có tên trên timeline trực tiếp | G |
| Kakashi Kamui | `wei` | 4 | Không tìm thấy marker có tên trên timeline trực tiếp | G |
| Kakashi Kamui | `xg1` | 424 | Không tìm thấy marker có tên trên timeline trực tiếp | G |
| Uryuu Ginreigojiaku | `sumc` | 349 | Không tìm thấy marker có tên trên timeline trực tiếp | G |
| Uryuu Ginreigojiaku | `wimc2` | 230 | Timeline native có `stopFollowTarget` và `removeSelf` | G |
| Starrk | `wj` | 313 | Cùng symbol với `wi` | G |
| Starrk | `wi` | 313 | Cùng symbol với `wj` | G |
| Itachi | `fenshen0` | 214 | Timeline native có `removeSelf` | G |
| Sasuke Susanoo | `susanoo1` | 393 | Không tìm thấy marker có tên trên timeline trực tiếp | G |
| Sasuke Susanoo | `xiaoshi` | 1064, 480 | Hai symbol giữa base và stance | G |
| Sasuke Susanoo | `susanoo` | 294, 480 | Hai symbol giữa base và stance | G |

Bộ phân tích hiện thống kê 45 API `Supported` và 1 API `Partial` trong phạm vi 46 API đã kiểm toán.

Bổ sung từ kiểm toán `gaara` (Phase 6A-5.4): các attacker thuần hiệu ứng/cảm biến cooldown hoặc lớp phụ không có hitbox riêng trong `fighter/gaara.swf` (`sand` `890`/`102`, `sandMc` `155`/`856`, `cd` `123`, `sand0` `155`/`814`, `sbs2` `913`, `sandBall` `591`) cũng giữ nguyên `hitboxes_by_frame = {}` một cách trung thực (kích hoạt nhãn `attacker_hitbox_integrity: PARTIAL` trên `gaara_parity_report.json`); ngoài ra hai listener `ENTER_FRAME` nội bộ (`SBS_39::sbsHandle` ẩn `target.visible` và `sand4_gif_22::wallHandle` kẹp biên phụ trên `kj12atm`/`kj1atm`) được ghi nhận thuộc phạm vi `Partial` của `addAttacker` và không chặn `sbs`/`sandWall` hoạt động qua hitbox và `setTouchFloor("floor")`. Các trường hợp trong bảng vẫn giữ minh bạch mà không bịa đặt hitbox thiếu bằng chứng SWF.
