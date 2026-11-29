# MatchConfig Schema & Compatibility — BVN Native Online

`MatchConfig` ([src/config/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/config/mod.rs)) là cấu trúc cầu nối duy nhất giữa UI lựa chọn (hoặc CLI flags) với `MatchLoading` / `MatchSimState`, chuẩn bị sẵn cho Phase 5 P2P Rollback Netcode.

## 1. Cấu trúc `MatchConfig`
```json
{
  "schema_version": 3,
  "mode": "LocalMultiplayer",
  "p1_character_id": "ichigo",
  "p2_character_id": "naruto",
  "p1_assist_id": "kon",
  "p2_assist_id": "uryuu",
  "stage_id": "shuangji",
  "round_rules": {
    "wins_to_win": 2,
    "round_time_secs": 60,
    "hp_scale_pct": 100
  },
  "seed": 4780094801151655937,
  "asset_fingerprint": 0
}
```

## 2. Kiểm định & Fingerprint
- `validate_against_catalog(...)`: kiểm tra quy tắc HP/Time, không có chu trình biến hình, tồn tại character summaries P1/P2, tồn tại stage hợp lệ (`right > left + 60`), tồn tại assist được chọn, và kiểm khớp `asset_fingerprint` nếu `!= 0`.
- `collect_required_character_ids(...)`: tự động thu thập nhân vật gốc và toàn bộ target biến hình hợp lệ (`ichigo -> ichigo_bankai -> ichigo_vizored`) để nạp đúng phần cần thiết trong `AppState::MatchLoading`.
- Hai client (trong Phase 5) sở hữu cùng `MatchConfig` hợp lệ + `asset_fingerprint` khớp nhau và cùng chuỗi `FighterInput` sẽ luôn tạo cùng `MatchSimState::state_hash()`.

## 3. Tương thích CLI developer
- Không truyền flag: mở thẳng `AppState::MainMenu` (không cần nhập lệnh Terminal để chơi).
- Truyền `--p1`, `--p2`, `--stage`, `--p1-assist`, `--p2-assist`, hoặc `--training`: tự động tạo `MatchConfig`, đi qua `MatchLoading -> InMatch` phục vụ smoke test và script tự động hóa.
- Truyền `--synctest` / `--rollback-test` (kèm `--check-distance <n>` tùy chọn): chạy GGRS `SyncTestSession` headless trên asset thật qua các khoảng cách `2, 4, 6, 8`.
