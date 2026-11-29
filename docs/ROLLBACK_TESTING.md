# Rollback Testing — BVN Native Online (Phase 5A)

## 1. CLI Headless SyncTest
Chạy trực tiếp trên asset thật (`generated/characters`, `generated/assists`, `generated/stages`):
```bash
cargo run -- --synctest
# hoặc chỉ định khoảng cách rollback:
cargo run -- --rollback-test --check-distance 8
```
Kịch bản chạy 1800 frames (30 giây) với tấn công, skill, projectile, assist, dash, jump và biến hình, kiểm tra hội tụ hash qua các `check_distance` `2, 4, 6, 8` và kiểm tra không trùng `entity_id`.

## 2. Simulated Network Transport (`src/netcode/test_transport.rs`)
`SimulatedNetworkHub` mô phỏng `NonBlockingSocket<NetPeerId>` hoàn toàn trong bộ nhớ (không mở UDP/Internet) với 4 cấu hình:
- `ZeroLatency`
- `LowLatency` (25ms ± 5ms)
- `MediumJitter` (45ms ± 25ms, 3% loss, 8% reorder)
- `HighLossReorder` (75ms ± 40ms, 10% loss, 18% reorder)

## 3. Automated Tests
- `tests/phase5a_integration.rs`: `NetInput`, `SyncTest` (2/4/6/8), `P2P` giả lập trên 4 profile mạng, phát hiện cố ý desync, audio/outcome reconciliation, benchmark clone/checksum/8-frame rollback.
- `tests/rollback_determinism.rs`: `SyncTest` 2400 frames đa nhân vật/đa stage giữa `check_distance = 2` và `6`.
