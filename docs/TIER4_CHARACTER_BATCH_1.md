# BVN Native Online — Tier 4 Character Batch 1 (`43 -> 50` Variants)

Hồ sơ chuyển đổi cho đợt 1 gồm `7` biến thể Tier-4 có cơ chế tương thích trực tiếp với Phase 6A-5.1 (`PIPELINE_VERSION = "6A-5.1"`, `MATCH_STATE_VERSION = 9`).

---

## 1. Danh sách `7` Biến thể Được Chọn & Chuyển đổi (`43 -> 50`)

| ID | `select.xml` Role | Symbol ID | Frames | Clips | Skills | Bundle Size (B) | Attackers / Projectiles | Cơ chế Tier-4 Chính | Parity Cases (`unsup`) |
|---|---|---:|---:|---:|---:|---:|---|---|---|
| `aizen` | `RootGrid` | `634` | `1730` | `44` | `31` | `48,271,059` | `atks: dk, bsmc` | `setHurtAction("砍技12")`, `setTargetApplyG(false)`, `moveTarget` | `52` (`0`) |
| `byakuya_bankai` | `DualListed` (`byakuya`) | `78` | `1186` | `38` | `20` | `3,909,286` | `projs: zh1atm` | `setHurtAction("招31")`, hoàn thành cạnh `byakuya -> byakuya_bankai` | `38` (`0`) |
| `ichigo_vizored_half` | `SubmenuOnly` (`ichigo`) | `1682` | `1260` | `48` | `25` | `9,567,592` | `projs: tzatm, tz2atm, zh1atm, bsatm, kbsatm` | `setHurtAction("招22")`, hoàn thành chuỗi `ichigo -[万解S]-> ichigo_vizored_half -[万解]-> ichigo_vizored` | `65` (`0`) |
| `itachi_old` | `LegacyOldVariant` (`itachi`) | `234` | `1145` | `36` | `26` | `14,122,636` | `projs: 6`, `atks: zzzz, tianzhao` | `setHurtAction("招21")` | `31` (`0`) |
| `kenpachi` | `RootGrid` | `128` | `1261` | `41` | `28` | `4,010,917` | `—` | `setHurtAction("招21")` | `44` (`0`) |
| `lee` | `RootGrid` | `501` | `1224` | `47` | `27` | `2,163,178` | `atks: ixg` | `loseHp` + `FighterHpCmp(hp > 300)`, hoàn thành `lee -> lee_domen` | `56` (`0`) |
| `orihime` | `RootGrid` | `563` | `1200` | `41` | `25` | `5,612,801` | `projs: 9` | `16x addHpPercent(0.005)`, `setHurtAction("招22")` | `77` (`0`) |

---

## 2. Danh sách Biến thể Tier-4 Tạm hoãn (Deferred) & Lý do Kỹ thuật

- **Hoãn sang Phase 6A-5.2 (`4` form chưa native + `1` gap đã native)**:
  - `karin`: phụ thuộc `setAllAct`, `loops`, `setCrossMap`.
  - `yoruichi`: phụ thuộc `ENTER_FRAME` listener (`EndBuff_yoruichi`) & `speedUp`.
  - `kakashi_kamui`: phụ thuộc biến timeline cục bộ `parent.yh`, `parent.dist`.
  - `uryuu_ginreigojiaku`: phụ thuộc `defineAction` & `getTargetSP().qi`.
  - `naruto` (đã native từ 4D): giữ nguyên trạng thái gap `hurtFly` tại `鸣人全动作_2.as:4239`.
- **Hoãn sang Phase 6A-5.3 (`9` form)**: `gaara_old`, `itachi`, `jiraiya`, `juggo`, `kakashi`, `mayuri`, `soifon`, `starrk`, `temari` (phụ thuộc bảng tra cứu handle động `getAttacker`).
- **Hoãn sang Phase 6A-5.4 / Excluded (`4` form)**: `gaara` (`sandMc` entity), `sasuke_susanoo` (`main_mc_gotoAndStop` + `getAttacker` + `loseEnergy`), `sasuke_susanoo::form_susanoo` (internal stance, loại khỏi selectable roster), `minato` (unlinked SWF, loại khỏi selectable roster).

---

## 3. Biến đổi Danh sách Chọn & Cạnh Biến hình

- Tổng biến thể native: **`43 -> 50`** (`53` ô trong `MenuSelectionSession` gồm `50` nhân vật + `3` Random).
- `doWanKai` hoạt động native: **`13/19 -> 17/19`** (bổ sung `byakuya -> byakuya_bankai`, `ichigo -[万解S]-> ichigo_vizored_half`, `ichigo_vizored_half -[万解]-> ichigo_vizored`, `lee -> lee_domen`). Còn lại `2/19`: `kakashi -> kakashi_kamui`, `uryuu -> uryuu_ginreigojiaku`.
- Toàn bộ `7` bundle đạt `0` unsupported events trên báo cáo parity (`generated/reports/<cid>_parity_report.json`), `Original Runtime Comparison Pending` theo `AGENTS.md`.
