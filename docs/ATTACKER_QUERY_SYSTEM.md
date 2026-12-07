# Generic Attacker Query System (`getAttacker`, Alias Binding & Control)

Tài liệu đặc tả hệ thống truy vấn và điều khiển thực thể `Attacker` trong Phase 6A-5.2, đối chiếu trực tiếp từ mã nguồn ActionScript 3 gốc của BVN 3.5.

## 1. Tham chiếu ActionScript 3 Gốc

- `FighterMcCtrler.as:669-676`:
  `getAttacker(name: String)` gọi `GameCtrl.I.getAttacker(name, _fighter.team.id)` và trả về `FighterAttackerCtrler` (hoặc `null` nếu không tồn tại).
- `BaseFighterEventCtrl.as:68-78`:
  Duyệt `_attackers` **theo thứ tự chèn (insertion order)**, trả về thực thể `FighterAttacker` đầu tiên khớp `name` và `fighter.team.id` (nếu không tìm thấy trả về `null`).
- Mẫu sử dụng thực tế trong SWF gốc:
  - Kiểm tra điều kiện tồn tại: `kakashi` (`卡卡西全动作_2.as:1589` `if (getAttacker("dog1")) { idle(); }`), `juggo` (`迪达拉全动作_XIN_2.as`).
  - Gán alias & điều khiển sau đó: `gaara_old` (`一护全动作_2.as` `this.zz = getAttacker("zzzz"); if (this.zz) { ... }`), `juggo` (`招1刀光副本3_12.as:204` `this.tu = owner_mc_ctrler.getAttacker("tu")`).

## 2. Kiến trúc Rust (`src/assets.rs`, `src/animation/mod.rs`, `src/simulation/mod.rs`)

- **`ConditionExpr::HasAttacker { name }`**:
  Trong `eval_fighter_condition_with_entities`, kiểm tra danh sách `self.projectiles` đang hoạt động (chưa `remove_requested`) có tồn tại `kind == SkillEntityKind::Attacker`, `owner_fighter_id == fighters[fighter_idx].id` (cô lập tuyệt đối theo team/player), và `projectile_id == name`.
- **`TypedAnimationEvent::BindAttackerAlias { alias, attacker_name }`**:
  Lưu ánh xạ `alias -> entity_id` (tất định theo thực thể đầu tiên tìm thấy của `owner_fighter_id`) vào `FighterSimState::attacker_aliases: BTreeMap<String, u32>`. Khi thực thể bị xóa (`removeSelf`), kết thúc round hoặc biến hình `DoWanKai`, alias tự động bị dọn sạch / vô hiệu.
- **`TypedAnimationEvent::AttackerControl { attacker_name, alias, action }`**:
  Hỗ trợ điều khiển cả qua `alias` (nếu đã bind tới `entity_id`) lẫn qua tra cứu trực tiếp theo `attacker_name` & `owner_fighter_id`:
  - `AttackerCommandAction::GotoAndPlay { label }`
  - `AttackerCommandAction::GotoAndStop { label }`
  - `AttackerCommandAction::Stop`
  - `AttackerCommandAction::RemoveSelf`
  - `AttackerCommandAction::StopFollowTarget`
  - `AttackerCommandAction::SetCrossMap(bool)`
  - `AttackerCommandAction::MoveToTarget { dx_fp, dy_fp }`

## 3. Kiểm thử Độc lập

Xem [phase6a5_2_attacker_queries.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6a5_2_attacker_queries.rs): xác minh cô lập theo đội (`owner_fighter_id`), `BindAttackerAlias`, điều khiển từ timeline fighter, đồng bộ rollback `dist=4`, và thực thi thực tế `kakashi::dog1`.
