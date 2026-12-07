# Counter Mechanics (`setHurtAction`) — Phase 6A-5.1

Tài liệu đặc tả cơ chế phản đòn (`setHurtAction` / `HURT_ACT_ING`) được đối chiếu trực tiếp từ ActionScript 3 gốc của **Bleach vs Naruto 3.5** sang simulation tất định Q24.8 của **BVN Native Online**.

## 1. Tham chiếu ActionScript 3 gốc

- `FighterMcCtrler.as:501-505`, `1632-1636`: `setHurtAction(clip)` gắn nhãn động tác phản công lên `FighterAction.hurtAction` và đặt `fighter.actionState = FighterActionState.HURT_ACT_ING` (`16`).
- `GameMainLogicCtrler.as:336` & `FighterMain.as:570-583`: Trong nhánh `beHit()`, engine gốc kiểm tra `hurtAction` **đầu tiên** trước cả kiểm tra phòng thủ (`defense`) và steel-body (`superArmor` / `isSteelBody`).
  - Khi đang trong cửa sổ `hurtAction` hợp lệ (`FighterSimState::hurt_action = Some(clip)`), đòn đánh trúng:
    1. Gây **0 sát thương HP** lên người phản đòn (`hp` không đổi).
    2. Cộng `qi` cho người phản đòn theo công thức `min(20, (damage * 8) / 100)`.
    3. Xóa `hurtAction` đã tiêu thụ và thực thi ngay `doAction(hurtAction)`.

## 2. Thiết kế trong Rust Simulation (`MATCH_STATE_VERSION = 9`)

- `src/animation/mod.rs`: `TypedAnimationEvent::SetHurtAction { target_clip: String }` (`EventCategory::Simulation`).
- `src/simulation/mod.rs`:
  - `FighterSimState::hurt_action: Option<String>` được include vào `state_hash()` và rollback snapshot (`Clone` + `Serialize`/`Deserialize`).
  - `FighterSimState::as3_action_state(&self) -> i32` trả `16` khi `hurt_action.is_some()`.
  - `apply_be_hit(...)` kiểm tra `def.hurt_action.take()` đầu tiên và trả `BeHitOutcome::HurtActionTriggered`, đồng thời hủy `move_target` an toàn (khôi phục quyền sở hữu `is_apply_g` của mục tiêu).
  - `reset_transient_action_slots()` xóa `hurt_action` khi kết thúc action (`EndAct`), nhập trạng thái đứng (`enter_idle`), biến hình (`DoWanKai`), bị đánh/gián đoạn sau khi đã tiêu thụ counter, hoặc reset round/KO.

## 3. Áp dụng trên Roster Tier-4 Batch 1

| Variant | Clip đặt `setHurtAction` | Nhãn phản công | Ghi chú kiểm chứng |
| :--- | :--- | :--- | :--- |
| `byakuya_bankai` | `招3` | `招31` | Xác minh giải mã & runtime `tests/phase6a5_1_counter.rs` |
| `ichigo_vizored_half` | `招2` | `招22` | Xác minh chuỗi `ichigo -> ichigo_vizored_half -> ichigo_vizored` |
| `itachi_old` | `招2` | `招21` | Xác minh `EventCategory::Unsupported == 0` |
| `aizen` | `砍技1` | `砍技12` | Kết hợp `setTargetApplyG(false)` trong `justHit("sbs1")` |
| `kenpachi` | `招2` | `招21` | Xác minh `setHurtAction` + `0` unsupported event |
| `orihime` | `招2` | `招22` | Kết hợp 16 xung `addHpPercent(0.005)` |
