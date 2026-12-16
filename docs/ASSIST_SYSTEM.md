# Native Assist System (`Phase 4D-3`, updated `Phase 6B-2.2a`)

> Phase 6B-2.2a: `24` native assists, `MATCH_STATE_VERSION = 14`. Architecture: [ASSIST_SYSTEM_ARCHITECTURE.md](ASSIST_SYSTEM_ARCHITECTURE.md); Batch 2a mechanics: [ASSIST_TRANSITIONS_AND_GOTOANDPLAY.md](ASSIST_TRANSITIONS_AND_GOTOANDPLAY.md), [ASSIST_HIT_TARGET_AND_DIRECT.md](ASSIST_HIT_TARGET_AND_DIRECT.md), [ASSIST_JUSTHIT_AND_HIT_MEMORY.md](ASSIST_JUSTHIT_AND_HIT_MEMORY.md), [ASSIST_HEAL_AND_DEFENSE_BUFF.md](ASSIST_HEAL_AND_DEFENSE_BUFF.md), [ASSIST_BATCH_2A.md](ASSIST_BATCH_2A.md); resource rules: [ASSIST_RESOURCE_SEMANTICS.md](ASSIST_RESOURCE_SEMANTICS.md); catalog: [FULL_ASSIST_CATALOG.md](FULL_ASSIST_CATALOG.md).

Hệ thống viện trợ (`Assister`) được port trực tiếp từ `assist.xml`, [Assister.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/fighter/Assister.as), [AssisiterCtrler.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/fighter/ctrler/AssisiterCtrler.as) và `FighterMain.as` (`fzqi`).

## 1. Chỉ số Assist Qi (`fzqi`) & Điều kiện gọi

- Khởi tạo `fzqi_fp = 100 * 256` (`fzqiMax = 100`).
- Hồi `FZQI_REGEN_PER_ANIMATE_FP = 51` (`0.2 * 256`) mỗi 30 FPS animate tick (`tick_animate_timers`).
- Phím gọi: `O` (P1) / `Numpad6` hoặc `Backslash` (P2), hợp lệ khi giữ phím (`GameInputer.special(type,0)`), đấu sĩ đang ở `Idle`, `Walking` hoặc `Defending` (actionState `0`/`20`) và `fzqi_fp >= 100 * 256` (v13).
- Khi triệu hồi: đặt `fzqi_fp = 0`, sinh `AssistEntityState` tại `x = owner.x - 30 * dir`, chạy `anim_frame = 2` (`goFight()`); tự kết thúc khi `anim_frame` đạt `totalFrames - 1` (`Assister.renderAnimate`, v13). `fzqi` không reset giữa các round (`GameState.resetFight`).

## 2. Hai nhân vật Assist mẫu

| ID | Sprite ID | Frames | Kỹ năng & Timeline Verified | Âm thanh |
| :--- | :--- | :--- | :--- | :--- |
| `kon` | `45` | `102` | `atm1` (`power=10`, `hitType=2`, `hurtTime=500`, 28 active frames `37..64`), `bisha` (`f15`), `endBisha` (`f30`), `endAct` (`f65`), `attackUp(0.3, 5)` (`f69`, +30% công trong 5s), `finish` (`f102`) | `46.mp3`, `89.mp3` |
| `uryuu` | `8` | `63` | `atm1` (`power=80`, `hitType=5`, `hurtTime=800`, 3 frames `42..44`), `moveToTarget(0.01, -150)` + `setApplyG(false)` (`f17`), `bisha` (`f20`), `endBisha` (`f39`), `setApplyG(true)` + `move(0, -20)` + `damping(0, 1)` (`f41`), `endAct` (`f45`), `finish` (`f63`) | `64.mp3`, `54.mp3`, `106.mp3` |

- Trạng thái `assists: Vec<AssistEntityState>` được serialize, hash trong `state_hash()` và khôi phục tất định cho rollback v3.
- Âm thanh SWF của Assist được nạp qua `generated/audio/manifest.json` (`assists`) và deduplicate chung trong `AudioEventDeduplicator`.
