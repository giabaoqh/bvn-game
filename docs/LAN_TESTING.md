# LAN Testing — BVN Native Online (Phase 5B-1)

## 1. Kiểm thử 2 process độc lập trên localhost
Mở 2 terminal riêng biệt:

Terminal 1 (Host):
```bash
cargo run -- --lan-host --bind 127.0.0.1:7000 --frames 3600
```

Terminal 2 (Guest):
```bash
cargo run -- --lan-join --bind 127.0.0.1:7001 --peer 127.0.0.1:7000 --frames 3600
```

Các tùy chọn hỗ trợ: `--frames <n>`, `--input-delay <n>`, `--max-prediction <n>`, `--timeout-ms <ms>`, `--p1 <id>`, `--p2 <id>`, `--stage <id>`, `--p1-assist <id>`, `--p2-assist <id>`.

## 2. Integration Tests (`tests/phase5b_transport.rs`)
```bash
cargo test -j 2 --test phase5b_transport -- --nocapture
```
## 3. Automated Dual-Process Matrix (`tools/test_lan_dual_process.py`)
```bash
cargo build
.venv/bin/python tools/test_lan_dual_process.py
```
Chạy 10 lượt `input_delay=2` (`300` frames, nhiều startup offset), `input_delay=0/4`, `1800` frames và `3600` frames giữa 2 OS process độc lập qua UDP thật, đối chiếu với `--lan-ref`.
Tùy chọn chẩn đoán từng frame: `--diag-log <path.jsonl>`.

## 4. Graphical LAN GUI (`--gui`)
Xem chi tiết tại [LAN_GUI_TESTING.md](file:///home/giabaoqh/Projects/bvn-native/docs/LAN_GUI_TESTING.md).

## 5. Network Impairment, Soak & Cross-Platform Replay Tests (Phase 5B-4)
```bash
cargo test -j 2 --test phase5b_network_conditions -- --nocapture
cargo test -j 2 --test phase5b_lobby -- --nocapture
./target/release/bvn-native --export-replay-fixture tests/fixtures/bvn_3600f_replay_fixture.json
./target/release/bvn-native --verify-replay-fixture tests/fixtures/bvn_3600f_replay_fixture.json
```
Xem quy trình kiểm thử vật lý 2 máy thật tại [PHYSICAL_LAN_TESTING.md](file:///home/giabaoqh/Projects/bvn-native/docs/PHYSICAL_LAN_TESTING.md) và chi tiết các bài kiểm thử suy giảm mạng tại [NETWORK_RELIABILITY.md](file:///home/giabaoqh/Projects/bvn-native/docs/NETWORK_RELIABILITY.md).
