# Roster Compatibility & Rollback Readiness (`MATCH_STATE_VERSION = 3`)

## 1. Snapshot Version 3 & Kiểm tra tương thích

- `MATCH_STATE_VERSION` được nâng từ `2` lên `3` trong [src/simulation/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/simulation/mod.rs) để phản ánh thêm:
  - `stage: StageSimConfig` (`stage_id`, biên `left_fp..right_fp`, `player_bottom_fp`, danh sách `FloorVO` `floors`)
  - `asset_fingerprint: u64` (`compute_match_asset_fingerprint`)
  - Trạng thái fighter mở rộng: `assist_index`, `assist_id`, `fzqi_fp`, `current_floor_idx`, `buff_attack_bonus_pct`, `buff_attack_ticks_left`
  - Danh sách `assists: Vec<AssistEntityState>` và phân loại `SkillEntityKind::{Projectile, Attacker}`
- Snapshot v1 và v2 bị từ chối rõ ràng với `MatchStateError::VersionMismatch { found, expected: 3 }`.
- Hàm `MatchSimState::restore_checked(&mut self, snap, Some(local_fp))` từ chối mọi bản ghi sai khác fingerprint bằng `MatchStateError::FingerprintMismatch`.

## 2. Canonical Asset Fingerprints

- Python pipeline (`extract_animations.py`, `extract_stages.py`, `extract_assists.py`) tạo `gameplay_fingerprint_sha256` (SHA-256 trên JSON canonical sorted của chỉ số di chuyển, kỹ năng, biến hình, clip, collision, projectile/attacker, biên sàn và tầng).
- Thay đổi mỹ thuật thuần túy (như vị trí padding/atlas PNG) không làm sai lệch `gameplay_fingerprint_sha256`, trong khi thay đổi hitbox/frame data sẽ thay đổi hash để phòng desync netcode P2P/LAN trong GGRS.

## 3. Incremental Batch Pipeline (`tools/build_pipeline.py`)

- Cache SHA-256 đầu vào tại `generated/.cache/hashes.json` giúp lần chạy kế tiếp bỏ qua các target chưa đổi (`~0.12s`), hỗ trợ lọc `--characters`, `--stages`, `--assists` và `--workers N`.
