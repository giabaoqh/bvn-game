# Phase 6A-5.2 Plan — Remaining Non-`getAttacker` Tier-4 Forms & Physics Mechanics

## 1. Phạm vi Đề xuất

Phase 6A-5.2 tiếp nối Phase 6A-5.1 (`50 -> 54+` biến thể native) để giải quyết nhóm nhân vật Tier-4 **không phụ thuộc `getAttacker`**, **không phải thực thể cát (`sand`)** và **không phải stance swap `main_mc_gotoAndStop`**:

1. **Tạm hoãn từ 6A-5.1 sang 6A-5.2**:
   - `karin`: yêu cầu hỗ trợ đầy đủ vòng lặp `loops` + `setCrossMap(true/false)` trong `setAllAct` / attacker flow.
   - `yoruichi`: yêu cầu cơ chế `ENTER_FRAME` listener (`EndBuff_yoruichi`) + `speedUp` modifier sạch sẽ, rollback-safe trên `FighterSimState`.
   - `kakashi_kamui`: yêu cầu biến trạng thái timeline cục bộ (`parent.yh`, `parent.dist`) đánh giá được bằng AST predicate tất định.
   - `uryuu_ginreigojiaku`: yêu cầu `defineAction` + tương tác `getTargetSP().qi` trong giới hạn mô phỏng tất định.
2. **Gap còn lại của nhân vật đã port**:
   - `naruto` (`RootGrid`, native): xử lý hoàn chỉnh `hurtFly` (`鸣人全动作_2.as:4239`) và xác minh regression với biến thể `naruto_oneTail` / `naruto_fourTail` / `naruto_hermit` / `naruto_kurama`.

## 2. Thứ tự Sau 6A-5.2

- **Phase 6A-5.3**: Nhóm nhân vật `getAttacker` & target physics (`attacker_handle_lookup` — bao gồm `sasuke_susanoo` phần `getAttacker`, `kakashi`, `toushirou`, v.v.).
- **Phase 6A-5.4**: Thực thể cát (`gaara` / `sand_entity`) & `main_mc_gotoAndStop` (`sasuke_susanoo` stance), giữ nguyên loại trừ `minato` và `sasuke_susanoo::form_susanoo` khỏi grid chọn tướng nếu không hợp lệ trên `select.xml`.
- **Phase 6B**: Full Maps (Stages) & Full Assists (`37` assists) — tách biệt hoàn toàn khỏi nhóm Tier-4 `6A-5.x`.
