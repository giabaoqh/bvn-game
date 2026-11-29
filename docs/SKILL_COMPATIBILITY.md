# Skill Compatibility Matrix (`Phase 4D`)

Phân loại trung thực theo hàm [`classify_skill_support`](file:///home/giabaoqh/Projects/bvn-native/src/combat/mod.rs) cho 5 biến thể trong Phase 4D.

| Nhãn clip / Kỹ năng | `ichigo` | `ichigo_bankai` | `ichigo_vizored` | `naruto` | `naruto_oneTail` | Ghi chú kỹ thuật |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `砍1..3`, `砍4..5`, `跳砍`, `防御` | `Supported` | `Supported` | `Supported` (`k1..k5`) | `Supported` (`k1..k4`) | `Supported` (`k1..k4`) | Chuỗi đánh thường & phòng thủ (`defenseType=0` / `1`) |
| `砍技1`, `砍技2` (+ `12`, `2x`, `HIT`) | `Supported` | `Supported` | `Supported` | `Supported` (`fenshen`/`fenshen2`) | `Supported` | `naruto` `砍技1` sinh `Attacker` phân thân |
| `招1`, `招12`, `招13` | `Supported` (`zh1atm`) | `Supported` | `Supported` | `Supported` (`zh1atm`) | `Supported` | `ichigo` & `naruto` đều bắn projectile `zh1atm` |
| `招2`, `招21`, `招2x`, `招3`, `招3x` | `Supported` | `Supported` | `Supported` | `Supported` (`zh2atm` timeout) | `Supported` | `naruto` `zh2atm` xử lý nhãn `"timeout": 9` |
| `跳招`, `跳招2`, `跳招3`, `跳招x` | `Supported` | `Supported` | `Supported` | `Supported` | `Supported` | `ichigo` bắn `tzatm`; Bankai `setHitTarget` + `setTouchFloor` |
| `摔1`, `摔2` | `Supported` | `Supported` | `Supported` | `Supported` | `Supported` | Vật gần (`allowCatch`) |
| `必杀`, `上必杀`, `超必杀`, `空中必杀` | `Supported` | `Supported` | `Supported` | `Supported` (`fensheng`, `lxw`) | `Supported` | `bisha` freeze-frame; `naruto` dùng `addAttacker` |
| `万解` | `Supported` | `Supported` | `Unsupported` (không có) | `Supported` | `MissingAssets` | `ichigo -> bankai -> vizored`; `naruto -> oneTail` (`fourTail` chưa có) |
| `万解S` | `MissingAssets` | - | - | - | - | Đích `ichigo_vizored_half` nằm ngoài phạm vi Phase 4D |
