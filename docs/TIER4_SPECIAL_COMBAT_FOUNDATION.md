# Tier-4 Special Combat Foundation — Phase 6A-5.1

Tổng quan kiến trúc nền tảng chiến đấu đặc biệt cho roster Tier-4 tại `/home/giabaoqh/Projects/bvn-native`, nâng cấp `MATCH_STATE_VERSION = 9` và `PIPELINE_VERSION = "6A-5.1"`.

## 1. Kiến trúc Simulation Tất định

- **Fixed-Point & Integer Accounting**: Mô phỏng 60 Hz (`Q24.8`, `FP_SCALE = 256`), giữ nguyên tách biệt `simulation` (`Clone`, `Serialize`, `Deserialize`, không RNG/float) khỏi lớp presentation Bevy ECS.
- **Các cơ chế mới cốt lõi**:
  - `setHurtAction` counter-intercept (`FighterActionState::HURT_ACT_ING = 16`, ưu tiên đầu nhánh `beHit()`, 0 damage + Qi gain).
  - `setCatch1` / `setCatch2` & `allowCatch` (`CancelWindows::{catch1, catch2}`, ưu tiên vật cận chiến trong `renderFloorAction`, xuyên thủ/steel body với `hitType=11, isBreakDef=true`).
  - `addHpPercent` (số nguyên `percent_ppm`), `loseHp`, `loseEnergy` (`energy_overload`), `FighterHpCmp` (`parent.$fighter_ctrler.hp`).
  - `SetTargetApplyG(bool)` & sửa triệt để lỗi quyền sở hữu trọng lực `MoveTargetState::prev_target_apply_g`.
- **Snapshot Telemetry**: Bổ sung tách bạch `snapshot_struct_bytes`, `snapshot_heap_est_bytes`, và `snapshot_serialized_json_bytes` trong `SyncTestReport` (`src/netcode/session.rs`) để phân biệt bộ nhớ stack, heap ước lượng và JSON tuần tự hóa.

## 2. Khả năng Tương thích Replay Fixture

- Lưu giữ nguyên vẹn các canonical replay fixture lịch sử `v3..=v8` trong [tests/fixtures/](file:///home/giabaoqh/Projects/bvn-native/tests/fixtures).
- Xuất mới `v9` tại [bvn_3600f_replay_fixture_v9.json](file:///home/giabaoqh/Projects/bvn-native/tests/fixtures/bvn_3600f_replay_fixture_v9.json) (`MATCH_STATE_VERSION = 9`).
- Mọi kết nối P2P (`LAN` & `Noise_XX` Internet), `MatchConfig`, và replay verifier từ chối thẳng các phiên bản cũ `v3..=v8`.
