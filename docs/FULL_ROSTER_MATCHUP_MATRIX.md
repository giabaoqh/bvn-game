# Ma trận smoke test đối kháng (`65 × 65 = 4.225` cặp)

Runner [examples/roster_matchups.rs](file:///home/giabaoqh/Projects/bvn-native/examples/roster_matchups.rs) đọc ID từ catalog và nạp toàn bộ `65 / 65` bundle native qua registry. Mỗi cặp có thứ tự P1/P2 nhận chuỗi input lặp lại được từ seed, chọn sân (`desert`, `shuangji`) và trợ thủ (`kon`, `uryuu`) xoay vòng theo chỉ số cặp.

```bash
cargo run --release --locked --example roster_matchups -- --frames 300 --jobs 4
```

Mỗi dòng `PASS` kiểm tra checksum khớp từng frame khi chạy lại từ đầu và từ snapshot JSON giữa trận, đồng thời kiểm tra không trùng `entity_id`. Báo cáo mặc định tại [generated/reports/full_roster_matchups.json](file:///home/giabaoqh/Projects/bvn-native/generated/reports/full_roster_matchups.json) (`MATCH_STATE_VERSION = 12`).

## Kết quả Release trên toàn bộ `65` fighter (Phase 6A-5.4)

| Frame mỗi cặp | PASS | FAIL | SKIPPED | NOT_RUN |
| ---: | ---: | ---: | ---: | ---: |
| 300 | 4.225 | 0 | 0 | 0 |
| 1.800 | 4.225 | 0 | 0 | 0 |
| 3.600 | 4.225 | 0 | 0 | 0 |

- Cả `65` fighter (gồm `gaara`) xuất hiện ở cả hai vị trí (`65` cặp đấu gương, `4.225` cặp có thứ tự).
- Ở lượt `300` frame: sân `desert` xuất hiện trong `2.093` cặp, `shuangji` trong `2.132` cặp; có `2.407` cặp quan sát được ít nhất một projectile hoặc attacker.
- Hai lần chạy `300` frame với `--jobs 1` và `--jobs 4` cho cùng SHA-256 **`02c7e43f4f6e6d9d1b23e7d7d139ae861e54f6ba369147753bdca7c5c9317ea1`**.
- Báo cáo tổng hợp theo fighter nằm tại [generated/reports/full_roster_verification.json](file:///home/giabaoqh/Projects/bvn-native/generated/reports/full_roster_verification.json); các file `1.800` và `3.600` frame nằm trong `generated/reports/phase6a5_4_checks/matchups_{1800f,3600f}.json`.
