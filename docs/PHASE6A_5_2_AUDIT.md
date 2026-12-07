# Phase 6A-5.2 Audit — Phase 6A-5.1 Mechanics, Tier 4 Dependencies & Batch 2 Selection

## 1. Kiểm toán Phase 6A-5.1 Baseline

Trước khi triển khai `6A-5.2B`, toàn bộ các hệ thống Phase 6A-5.1 đã được kiểm toán trực tiếp đối chiếu mã nguồn AS3:
- **`setHurtAction` (`FighterMcCtrler.as:1632`)**: Kiểm tra `hurtAction` ưu tiên trước nhánh `_isDefense`, cho phép counter kích hoạt chính xác ngay cả khi đang chuyển tiếp trạng thái; tiêu thụ đúng 1 lần và dọn sạch qua `EndAct`, `idle`, `Hurt` hoặc `DoWanKai`.
- **Trạng thái tạm (`reset_transient_action_slots`) & Reset vòng (`new_match_configured`)**: Các trường `hurt_action`, `move_target`, `speed_buff_*`, `timeline_vars`, `hit_vo_overrides`, và `attacker_aliases` được reset sạch khi chuyển round, KO hoặc biến hình `DoWanKai`.
- **Snapshot & Versioning**: Do bổ sung `HitVoOverride` mở rộng, `SkillEntityState::{playing, allow_cross_x, allow_cross_bottom}`, `FighterSimState::{speed_buff_*, timeline_vars, attacker_aliases}` ảnh hưởng trực tiếp tới `state_hash()` và rollback snapshot, phiên bản giao thức được nâng từ `MATCH_STATE_VERSION = 9` lên `MATCH_STATE_VERSION = 10` (`tests/fixtures/bvn_3600f_replay_fixture_v10.json`), giữ nguyên hoàn toàn các fixture lịch sử `v3..v9`.

## 2. Kiểm toán 17 Tier-4 Forms Còn lại & Lựa chọn Batch 2 (`50 -> 55`)

Trong `25` audited Tier-4 action forms (`67` tổng forms từ `65` playable entries):
- **Đã native từ trước / Phase 6A-5.1 (`8`)**: `naruto` (bổ sung parity fix `hurtFly(-15, -5)` từ `鸣人全动作_2.as:4239`) + Batch 1 (`aizen`, `byakuya_bankai`, `ichigo_vizored_half`, `itachi_old`, `kenpachi`, `lee`, `orihime`).
- **Batch 2 được chọn (`5` unported playable variants, `50 -> 55`)**:
  1. **`kakashi`** (`RootGrid`, `fighter/kakashi.swf` sprite `1131`): Sử dụng `getAttacker("dog1")`, `this.target.isInAir`, và `shenwei` `target.isApplyG = false/true` + `!this.isHit -> removeSelf`. Bổ sung cạnh `doWanKai` **`kakashi -> kakashi_kamui`**.
  2. **`kakashi_kamui`** (`SubmenuOnly`, `fighter/kakashi.swf` sprite `659`): Sử dụng biến timeline `parent.yh` (`switch`), `parent.dist`, và `moveOnce((parent.dist * 20) / 3, 0)` (cùng biến thể `* -1`). Lưu ý attacker `wei`, `xg1` thiếu shape hitbox trong SWF gốc nên giữ `addAttacker` là `Partial`.
  3. **`karin`** (`RootGrid`, `fighter/karin.swf` sprite `201`): Sử dụng `setAllAct()`, vòng lặp biến `loops < 10`, và attacker `招1刀光副本2_15` gọi `setCrossMap(true)` / `stop()` / `moveToTarget(0)`.
  4. **`uryuu_ginreigojiaku`** (`SubmenuOnly`, `fighter/uryuu.swf` sprite `81`): Sử dụng `stopFollowTarget()`, `Loop_num`, `getTargetSP().qi` drain & steal (`transferTargetQiToSelf`), và `defineAction("zh2", {...})` khi `getTargetState() == 22`. Bổ sung cạnh `doWanKai` **`uryuu -> uryuu_ginreigojiaku`**, hoàn tất **`19/19` (`100%`)** cạnh `doWanKai` trong toàn bộ `transformation_graph.json`. Attacker `sumc`, `wimc2` thiếu hitbox shape hợp lệ trong SWF gốc nên giữ `addAttacker` là `Partial`.
  5. **`yoruichi`** (`RootGrid`, `fighter/yoruichi.swf` sprite `533`): Sử dụng `speedUp(1.5, 12)` (`60 Hz` = `720` ticks), `speedbuff`, `energy >= 70` / `energy += 10`, và `movePercent(1.6 + 13.5 / speed, 0)`.

- **Giữ nguyên ngoài phạm vi 6A-5.2**:
  - Phase `6A-5.3`: `gaara_old`, `itachi`, `jiraiya`, `juggo`, `mayuri`, `soifon`, `starrk`, `temari`.
  - Phase `6A-5.4`: `gaara` (`sand` entities), `sasuke_susanoo` (`main_mc.gotoAndStop`).
  - Loại trừ (`ExcludedInternal`): `minato` (SWF không nằm trong `select.xml`), `sasuke_susanoo::form_susanoo` (stance nội bộ).

## 3. Cập nhật Combat API Coverage (`tools/audit_character_mechanics.py`)

8 Combat API từ `Unsupported` chuyển sang **`Supported`**:
- `getAttacker`, `setTargetVelocity`, `setTargetDamping`, `stopFollowTarget`, `setAllAct`, `setCrossMap`, `hurtFly`, `speedUp`.
- Tổng coverage: **`41 Supported / 2 Partial (addAttacker, moveToTarget) / 3 Unsupported (getEnergy, getEnergyOverload, main_mc_gotoAndStop)`** trên tổng số `46` API.
