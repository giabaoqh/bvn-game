# Attacker Lifecycle, Animation Playhead & Ownership Semantics

Tài liệu mô tả vòng đời thực thể `Attacker` (`SkillEntityKind::Attacker`) và các cải tiến sở hữu trong Phase 6A-5.2.

## 1. Trạng thái Vòng đời (`SkillEntityState`)

Bổ sung vào `SkillEntityState` (`src/simulation/mod.rs`) và đưa vào `state_hash()`:
- **`playing: bool`** (mặc định `true`): Điều khiển phát animation `30 FPS` trên `Attacker` tương ứng `_isRenderMainAnimate` trong `FighterAttacker.as:1-551`.
  - `stop()` hoặc `gotoAndStop(label)` đặt `playing = false` (giữ nguyên `anim_frame` tới khi có lệnh `gotoAndPlay(label)` bật lại `playing = true` hoặc `removeSelf()`).
- **`allow_cross_x: bool` & `allow_cross_bottom: bool`** (mặc định `false`): Ánh xạ trực tiếp cờ `isAllowCrossX` / `isAllowCrossBottom` của `FighterAttackerCtrler.setCrossMap(b)`.
  - Khi `false`, `step_projectiles` giữ tọa độ `Attacker` trong phạm vi tường sân (`GameLogic.fixGameSpritePosition`), tương đồng `karin` `招1刀光副本2_15.as:260` và thực thể mặc định.
  - Khi `true`, `Attacker` được phép vượt qua biên tường ngang / đáy sân mà không bị kẹp vị trí.

## 2. Xử lý Sự kiện & Đồng bộ Trong `step_projectiles`

- Vòng lặp theo index cố định trên `self.projectiles` giúp `Attacker` có thể gọi các lệnh tương tác sang `fighters[owner_idx]` hoặc `fighters[tgt_idx]` (`setTargetApplyG`, `setTargetVelocity`, `setTargetDamping`, `justHit` + `isHit` -> `removeSelf` như `kakashi/元件19_11.as`, `stopFollowTarget` như `uryuu/wixg复制_30.as`) mà không gây xung đột borrow hoặc thay đổi thứ tự entity.
- Sau khi `MatchSimState` reset vòng hoặc thực thi `DoWanKai`, các `Attacker` / `attacker_aliases` cũ được dọn dẹp đồng bộ giữa `Simulation` và `Presentation` (`inspect_entity_reconciliation` không phát hiện trùng ID).

## 3. Minh bạch về API `Partial`

- `addAttacker` và `moveToTarget` **tiếp tục được giữ nhãn `Partial`** trong `tools/audit_character_mechanics.py`:
  - Một số attacker trong SWF gốc như `kakashi_kamui` (`wei`, `xg1`) hoặc `uryuu_ginreigojiaku` (`sumc`, `wimc2`) không có hitbox `*atm` hợp lệ trong dictionary nên không tự tạo va chạm giả.
  - Xem [phase6a5_2_attacker_lifecycle.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_2_attacker_lifecycle.rs).
