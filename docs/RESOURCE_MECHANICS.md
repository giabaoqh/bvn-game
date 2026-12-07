# Resource & Self-Damage Mechanics (`addHpPercent`, `loseHp`, `loseEnergy`, `$fighter_ctrler.hp`) — Phase 6A-5.1

Đặc tả các API hồi máu, tự gây sát thương, tiêu hao nội lực và điều kiện HP đối chiếu từ AS3 sang mô phỏng tất định Q24.8 (`FP_SCALE = 256`, `MATCH_STATE_VERSION = 9`).

## 1. API Điều khiển Tài nguyên (`FighterCtrler.as` & `BaseGameSprite.as`)

| API AS3 | Nguồn AS3 | Typed Event Rust | Ngữ nghĩa tất định |
| :--- | :--- | :--- | :--- |
| `addHpPercent(frac)` | `FighterCtrler.as:141-144`, `BaseGameSprite.as:510-517` | `AddHpPercent { percent_ppm }` | Quy đổi phần triệu nguyên (`0.005 -> 5_000 ppm`) để tránh sai số Q24.8 khi nhân `hp_max`; clamp `[0, hp_max]`, bỏ qua nếu `Dead` hoặc hết hiệp. |
| `loseHp(amount)` | `FighterCtrler.as:146-149`, `BaseGameSprite.as:519-544` | `LoseHp { amount }` | Trừ trực tiếp `amount`, clamp `>= 0` (chỉ kiểm tra điều kiện KO nếu chạm `0` thông qua `check_ko()`). |
| `loseEnergy(amount)` | `FighterCtrler.as:166-169`, `FighterMain.as:650-659` | `LoseEnergy { amount_fp }` | Trừ qua `use_energy(amount_fp)` (`energy_add_gap = 24`), kích hoạt `energy_overload = true` nếu năng lượng xuống âm. |
| `parent.$fighter_ctrler.hp` | `lee` `上招` / `招3` | `ConditionExpr::FighterHpCmp { op, value }` | Đánh giá trực tiếp `fighter.hp` nguyên trước khi phát sự kiện (ví dụ `lee`: `hp > 300` mới trừ `100` / `200` HP). |

## 2. Xác minh Rollback & Batch 1

- `orihime`: trích xuất đầy đủ `16` sự kiện `AddHpPercent { percent_ppm: 5000 }`, chạy qua GGRS SyncTest (`dist = 2, 4, 6, 8`) đảm bảo chỉ hồi máu **đúng 1 lần/frame** ngay cả khi có rollback.
- `lee`: trích xuất đúng predicate `FighterHpCmp { op: Gt, value: 300 }` bao quanh `LoseHp`, ngăn tự trừ máu khi `hp <= 300`.
- Kiểm chứng đầy đủ trong [phase6a5_1_resources.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_1_resources.rs).
