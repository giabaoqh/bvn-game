# LAN Presentation & Audio Reconciliation — BVN Native Online (Phase 5B-2)

## 1. Visual Reconciliation
- Trong `step_lan_fixed_simulation`, sau khi `LanP2pDriver::try_advance_frame` xử lý trọn vẹn batch `SaveGameState` / `LoadGameState` / `AdvanceFrame`, trạng thái cuối cùng `driver.host.snapshot.sim` được sao chép sang `MatchRuntimeState.sim`.
- Bevy chỉ render **một** trạng thái cuối cùng mỗi tick; không render các frame trung gian trong lúc resimulation.
- Sprite đấu sĩ, projectile, Naruto clone, assist và nested MovieClip được đồng bộ theo `entity_id` ổn định; entity không còn tồn tại sau rollback được despawn sạch.

## 2. Audio Rollback Policy
- `RollbackAudioReconciler` (`PredictWithResimSuppression`) lọc `tagged_audio_events`: SFX ngắn trên timeline dự đoán được phát ở lần thăm đầu tiên và bị chặn phát lặp khi rollback resimulation.
- Âm thanh đã phát trên loa theo prediction không thể thu hồi vật lý sau khi đã kích hoạt, nhưng không bị phát lại lần 2 khi rollback.
- Âm thanh `ko` và `gameover` chỉ được phát từ `ConfirmedMatchOutcome` sau khi `confirmed_frame` xác nhận kết quả hiệp/trận.
