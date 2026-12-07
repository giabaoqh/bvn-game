# Phase 6A-5.1 Audit — 25 Tier-4 Forms, Baseline Regressions & Roadmap Normalization

## 1. Chuẩn hóa Phiên bản Roadmap (6A-5.x vs 6B)

- **Phase 6A-5.1 .. 6A-5.4**: Giải quyết toàn bộ phần còn lại của **25 Tier-4 audited action forms** và các cơ chế chiến đấu đặc biệt (không gộp sang `6B`).
- **Phase 6B**: Dành riêng cho **Full Maps (Stages) & Full Assists (`37` assists)**.

## 2. Kiểm toán 25 Tier-4 Action Forms

- **65 playable fighter entries** / **67 audited action forms** / **43 existing native (Phase 6A-4.3)**:
  - **25 Tier-4 forms** gồm:
    - **7 biến thể chọn cho Phase 6A-5.1 Batch 1 (`43 -> 50`)**: `aizen`, `byakuya_bankai`, `ichigo_vizored_half`, `itachi_old`, `kenpachi`, `orihime`, `lee`.
    - **1 form đã có từ trước có gap Partial**: `naruto` (`RootGrid`, native, còn gap `hurtFly` tại `鸣人全动作_2.as:4239`).
    - **4 form không phụ thuộc `getAttacker` nhưng trì hoãn trung thực sang 6A-5.2**:
      - `karin` (`setAllAct`, `loops`, `setCrossMap`)
      - `yoruichi` (`ENTER_FRAME` `EndBuff_yoruichi`, `speedUp`)
      - `kakashi_kamui` (`parent.yh` / `parent.dist`)
      - `uryuu_ginreigojiaku` (`defineAction`, `getTargetSP().qi`)
    - **Biến thể phụ thuộc `getAttacker` (`6A-5.3`)**: `sasuke_susanoo` (+ `main_mc_gotoAndStop` & `loseEnergy`) cùng nhóm `getAttacker`.
    - **Sand / Stance Swap & Excluded (`6A-5.4` / Excluded)**: `gaara` (`sand` entity), `sasuke_susanoo::form_susanoo` (stance nội bộ, loại khỏi roster), `minato` (SWF không liên kết trong `select.xml`, giữ nguyên loại trừ).

## 3. Lỗi Hồi quy Baseline 6A-4.3 Đã Phát hiện & Khắc phục

1. **Quyền sở hữu `is_apply_g` khi dọn `move_target`**: `apply_be_hit`, `DoWanKai`, `enter_idle`, và `clear_move_target_for_fighter` trước đây có thể làm rò rỉ hoặc ép sai `is_apply_g = true` cho mục tiêu vốn đang tắt trọng lực (`is_apply_g = false`). Đã sửa bằng `MoveTargetState::prev_target_apply_g`.
2. **Đo bộ nhớ Snapshot trong `SyncTestReport`**: `snap_bytes` cũ chỉ cộng struct cơ bản mà thiếu ước lượng heap của `Vec`/`String`/`BTreeMap` và JSON size; đã tách rõ `snap_struct`, `snap_bytes` (`struct + heap`), `snap_heap`, và `snap_json`.
3. **Thiếu `CancelWindows::{catch1, catch2}` trong `renderFloorAction`**: đã bổ sung hoàn chỉnh đúng thứ tự ưu tiên AS3.
