# Determinism Audit — BVN Native Online (Phase 5A)

## 1. Kết quả kiểm toán Simulation Core (`src/simulation/mod.rs`)
- **Fixed-point**: Toàn bộ tọa độ, vận tốc, trọng lực, damping, energy, fzqi sử dụng số nguyên `i32` Q24.8 (`FP_SCALE = 256`). Các chuyển đổi `f32`/`f64` chỉ xuất hiện khi nạp asset ban đầu hoặc khi xuất tọa độ pixel sang renderer (`bevy_pos_pixels()`).
- **Collections & Ordering**: Không sử dụng `HashMap` hay `HashSet` trong `MatchSimState`, `combat`, `animation`. Thực thể (`projectiles`, `assists`) lưu trong `Vec` theo thứ tự sinh cố định (`next_entity_id` tăng đơn điệu).
- **RNG & Time**: Không dùng `rand`, `SystemTime`, `Instant` trong simulation step.
- **Hashing**: Không dùng `DefaultHasher`. `MatchSimState::state_hash()` và `compute_rollback_checksum` dùng FNV-1a 64-bit cố định kết hợp SplitMix64.
- **Cập nhật Phase 5A**: Bổ sung hash các trường `hurt_fly_frame`, `hurt_down_frame`, `active_skill_id`, `last_hurt_hit_id`, `last_defense_hit_id`, `hit_target_checker`, `hit_target_action`, `touch_floor_action`, `touch_floor_break_act`, và `cancel_windows` vào `MatchSimState::state_hash()`.
- **Cập nhật Phase 6A-4.2 (`MATCH_STATE_VERSION = 7`)**: Bổ sung hash `variant_id_hash` (từ Phase 6A-3), `bisha_air`, `hit_vo_overrides` (`BTreeMap`), `move_target` (`MoveTargetState`), `follow_target_x/y` trên `SkillEntityState`, cùng transitive closure fingerprinting (`compute_config_fingerprint_with_closures`, `compute_match_asset_fingerprint_with_closures`).
- **Cập nhật Phase 6A-4.3 (`MATCH_STATE_VERSION = 8`)**: Bổ sung hash `SkillEntityState::hit_target_checker` & `hit_target_action` trong `state_hash()` phục vụ hệ thống probe attacker-level `setHitTarget` (`pain::zh2`, `pain::zh3`) và `*ckm` `FrameCollision::check_rects` (`obito`, `obito_trueColors`), đồng thời kiểm định replay fixture `v8` (`tests/fixtures/bvn_3600f_replay_fixture_v8.json`).
- **Vòng đấu**: `RollbackRoundState` quản lý chuyển vòng và thắng/thua ngay trong bước simulation deterministic thay vì phụ thuộc `Update` frame-rate ngoài ECS.
