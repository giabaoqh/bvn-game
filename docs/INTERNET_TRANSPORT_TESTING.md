# Internet Transport Testing & Verification (Phase 5C-1)

---

## 1. Developer CLI Commands

```bash
# 1. Tạo descriptor kết nối ngoài băng (không chứa khóa bí mật hay asset)
./target/debug/bvn-native --internet-connection-info --bind 127.0.0.1:7200 --out /tmp/host_desc.json

# 2. Chạy self-test kết nối mã hóa 2 luồng qua loopback UDP thật
./target/debug/bvn-native --internet-transport-test --frames 300

# 3. Kiểm thử 2 OS process độc lập qua Noise_XX + ChaCha20-Poly1305
./target/debug/bvn-native --internet-host --bind 127.0.0.1:7200 --export-info /tmp/host_desc.json --frames 3600 --input-delay 2
./target/debug/bvn-native --internet-join --bind 127.0.0.1:7201 --peer-info /tmp/host_desc.json --frames 3600 --input-delay 2

# 4. Chạy bộ kiểm thử tự động 5 kịch bản (d0/300f, d2/300f, d4/300f, d2/1800f, d2/3600f)
.venv/bin/python tools/test_internet_dual_process.py
```

---

## 2. Kết quả Dual-Process Over Real Encrypted UDP (`127.0.0.1`)

Tất cả các lượt đều chạy qua `SecurePeerTransport` (`Noise_XX_25519_ChaChaPoly_BLAKE2s` + `LanLobbyRuntime` + `BoxedGameplaySocket` + `ggrs::P2PSession`) và đối chiếu với `--lan-ref`:

| Kịch bản | Input Delay | Host / Guest Confirmed | Hash (Host == Guest == `--lan-ref`) | Rollbacks | Desyncs | Connect Latency | Overhead |
|---|---|---|---|---|---|---|---|
| `internet_d0_300f` | `0` | `299 / 299` | `0x7a695c1316674339` | `(17, 0)` | `0` | `25ms / 2ms` | `46B` (`+33B`) |
| `internet_d2_300f` | `2` | `301 / 301` | `0x485d19ec4d6df267` | `(0, 0)` | `0` | `22ms / 2ms` | `46B` (`+33B`) |
| `internet_d4_300f` | `4` | `303 / 303` | `0xe1c1663ca2241d13` | `(0, 0)` | `0` | `26ms / 2ms` | `46B` (`+33B`) |
| `internet_d2_1800f` | `2` | `1801 / 1801` | `0x680ec06f177c463f` | `(0, 0)` | `0` | `25ms / 2ms` | `46B` (`+33B`) |
| `internet_d2_3600f` | `2` | `3601 / 3601` | `0x8e842e1ec91d4f58` | `(0, 0)` | `0` | `25ms / 2ms` | `46B` (`+33B`) |

---

## 3. Kiểm thử suy giảm mạng & bảo mật giao thức ([tests/phase5c_internet_transport.rs](../tests/phase5c_internet_transport.rs))

```bash
cargo test -j 2 --test phase5c_internet_transport -- --nocapture
```

- **Protocol security (`protocol_security_tamper_replay_auth_mismatch_and_malformed_packets`, `endpoint_descriptor_and_secret_redaction_rules`)**:
  - Pin sai khóa công khai -> `InternetConnectionState::Failed`.
  - Unauthenticated transport bị chặn vào `LanLobbyRuntime`.
  - Payload bị sửa hoặc giả mạo header/nonce bị AEAD từ chối trước `ReplayNonceWindow`.
  - Gói lặp bị từ chối bởi `ReplayNonceWindow`, gói oversized/truncated/sai magic/sai `connection_id` bị drop an toàn, buffer bị giới hạn (`MAX_BUFFERED_INTERNET_LOBBY = 64`), timeout/cancel hợp lệ, descriptor hết hạn/`0.0.0.0`/quá kích thước/sai version bị từ chối.
- **Impaired network resilience (`network_resilience_matrix_over_noise_encrypted_udp_converges_with_zero_desyncs`)**:
  - `Internet_RTT20_Clean` (0% loss, delay 0): `0x68caf4203dfc97f0`, 0 desyncs.
  - `Internet_RTT60_Loss2_Dup5` (2% loss, 5% reorder, 5% dup, delay 2): `0x273b2be2ee390dfd`, 0 desyncs.
  - `Internet_RTT120_Loss5_Reord10` (5% loss, 10% reorder, 10% dup, delay 2): `0x273b2be2ee390dfd`, 0 desyncs.
  - `Internet_RTT200_Loss8_Delay4` (8% loss, 12% reorder, 8% dup, delay 4): `0x0c2e94e5906ce6a5`, 0 desyncs.
  - `Internet_TempBlackout_1350ms` (mất gói tạm thời 900–2250ms): phục hồi và hội tụ `0x273b2be2ee390dfd`, 0 desyncs.
  - Permanent disconnect: chuyển `Interrupted -> Disconnected` an toàn.

> **Lưu ý**: Tất cả kết quả trên đo trên localhost / mô phỏng datagram; chưa xác minh xuyên NAT/CGNAT giữa 2 mạng Internet vật lý thật (dành cho Phase 5C-2).
