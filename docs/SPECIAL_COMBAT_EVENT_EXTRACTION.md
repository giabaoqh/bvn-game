# Special Combat Event Extraction — Phase 6A-5.1

Tài liệu tóm tắt phần mở rộng của bộ trích xuất ActionScript 3 P-code / AST (`tools/extract_animations.py`, `tools/audit_character_mechanics.py`) trong Phase 6A-5.1 (`PIPELINE_VERSION = "6A-5.1"`).

## 1. Mở rộng `NATIVE_SUPPORTED_MECHANICS` & `KNOWN_POP_METHOD_CTRL`

- Đã nâng cấp 4 cơ chế từ `Unsupported` lên **`Supported`**:
  1. `setHurtAction` (`mc_ctrler`)
  2. `addHpPercent` (`fighter_ctrler`)
  3. `loseHp` (`fighter_ctrler`)
  4. `loseEnergy` (`fighter_ctrler`)
- Hỗ trợ thêm `getTargetSP().getCtrler().getMcCtrl().isApplyG(...)` -> phát sự kiện `fighter_ctrler::setTargetApplyG(bool)`.
- Hỗ trợ nhận diện mẫu stack P-code `§§pop().addHpPercent(§§pop())` (gặp trong `orihime`, trích xuất đủ `16` sự kiện `0.005`) và bỏ qua stub trung gian `getTargetSP()` không sinh side-effect.
- Thêm `setCatch1` / `setCatch2` vào nhóm `SetCancelWindow` trong `src/animation/mod.rs`.

## 2. Predicate Điều kiện HP (`ConditionExpr::FighterHpCmp`)

- Hỗ trợ mẫu điều kiện AS3 `parent.$fighter_ctrler.hp > <val>` (và các phép so sánh `<`, `<=`, `>=`, `==`, `!=`) trong `_parse_as3_condition_expr`, `_collect_pushes_in_gap`, và `push_predicate_ranges` (`tools/extract_animations.py`).
- Ánh xạ trực tiếp sang `ConditionExpr::FighterHpCmp { op: CmpOp, value: i32 }` (`src/assets.rs`) và đánh giá bởi `eval_fighter_condition()` (`src/simulation/mod.rs`), phục vụ `lee` (`hp > 300 -> loseHp(100/200)`).

## 3. Thống kê Bao phủ Combat API (Phase 6A-5.1)

- Tổng số Combat API trong [audit_character_mechanics.py](file:///home/giabaoqh/Projects/bvn-native/tools/audit_character_mechanics.py): **46**
  - **Supported**: **33** (tăng từ 29)
  - **Partial**: **2** (`addAttacker`, `moveToTarget`)
  - **Unsupported**: **11**
- Tất cả 7 biến thể Tier-4 Batch 1 (`aizen`, `byakuya_bankai`, `ichigo_vizored_half`, `itachi_old`, `kenpachi`, `orihime`, `lee`) đạt **`0` unsupported events** across all clips.
