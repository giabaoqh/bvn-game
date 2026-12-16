# BVN Native Online

Port native bằng Rust + Bevy Engine của **Bleach vs Naruto 3.5** (không chứa tài nguyên hay mã dịch ngược của game gốc; người dùng tự nhập tài nguyên từ bản game hợp lệ).

## Yêu cầu trên Arch Linux (Wayland / Niri)

- Python 3 + `.venv` (Pillow)
- Rust & Cargo (`rustc >= 1.97.1`, đã kiểm thử với `rustc 1.100.0`)
- Thư viện hệ thống cho Bevy 0.20 (`base-devel`, `pkgconf`, `alsa-lib`, `systemd-libs`, `wayland`, `libxkbcommon`, `vulkan-icd-loader` và Vulkan driver tương ứng GPU)
- Tùy chọn: Java & JPEXS FFDec v26.6.0

## Pipeline chuẩn bị tài nguyên & chạy Native Sandbox

```sh
# 1. Import từ bản ZIP hợp lệ
python3 tools/import_assets.py original/bvn-3.5.zip --out imported
python3 tools/verify_assets.py

# 2. Chạy pipeline hướng dữ liệu từ catalog (`generated/catalog/character_catalog.json`) — Phase 6B-2.2a (`PIPELINE_VERSION = 6B-2.2a`, `65/65` fighters, `19/19` stages, `24/37` assists, `19/19` `doWanKai`)
.venv/bin/python tools/build_pipeline.py --workers 2
# Chuyển đổi / kiểm tra dry-run một nhân vật hoặc nhóm Tier 2:
# .venv/bin/python tools/build_pipeline.py --character chad --stages none --assists none --report
# .venv/bin/python tools/build_pipeline.py --characters chad,deidara_old,killerbee,naruto_fourTail,orochimaru --dry-run
.venv/bin/python tools/validate_native_assets.py
# Kiểm kê đầy đủ theo lộ trình, trả mã lỗi khi còn thiếu bundle hoặc báo cáo kỹ năng:
# .venv/bin/python tools/validate_native_assets.py --check-completeness
.venv/bin/python tools/generate_character_test_cases.py generated/characters/chad --out generated/reports/chad_test_cases.json
.venv/bin/python tools/verify_character_parity.py chad --native-suite tests/phase6a3_tier2_mechanics.rs --out generated/reports/chad_parity_report.json

# 2b. Kiểm toán toàn bộ roster BVN 3.5 gốc (65 playable entries / 67 forms, đồ thị biến hình, cơ chế, animation — Phase 6A-1)
python3 tools/audit_character_roster.py --strict
python3 tools/audit_character_mechanics.py
python3 tools/audit_animation_coverage.py

# 3. Kiểm tra và chạy game hoàn chỉnh (Phase 4E — mở Main Menu) hoặc chạy nhanh qua CLI
cargo test -j 2
cargo run
# Chế độ CLI trực tiếp cho developer / test:
# cargo run -- --p1 ichigo --p2 naruto --stage shuangji --p1-assist kon --p2-assist uryuu
# Chế độ GGRS rollback synctest headless (Phase 5A):
# cargo run -- --synctest
# Chế độ LAN UDP 2 process độc lập headless (Phase 5B-1):
# cargo run -- --lan-host --bind 127.0.0.1:7000 --frames 3600
# cargo run -- --lan-join --bind 127.0.0.1:7001 --peer 127.0.0.1:7000 --frames 3600
# Chế độ LAN UDP 2 cửa sổ Bevy GUI (Phase 5B-2 / 5B-2.1, chạy được trực tiếp bằng executable):
# ./target/debug/bvn-native --lan-host --gui --bind 127.0.0.1:7000
# ./target/debug/bvn-native --lan-join --gui --bind 127.0.0.1:7001 --peer 127.0.0.1:7000
# Chỉ định asset root tùy chọn: --asset-root <dir> hoặc BEVY_ASSET_ROOT=<dir>
# Xuất & kiểm chứng deterministic replay fixture 3600 frames (`MATCH_STATE_VERSION = 14` — Phase 6B-2.2a, giữ nguyên v3..v13):
# ./target/release/bvn-native --export-replay-fixture tests/fixtures/bvn_3600f_replay_fixture_v14.json
# ./target/release/bvn-native --verify-replay-fixture tests/fixtures/bvn_3600f_replay_fixture_v14.json
# Đóng gói engine Preview Portable cho Linux x86_64 (`0.1.0-phase6b2.1`):
# .venv/bin/python tools/package_linux_bundle.py --out dist/bvn-native-linux-x86_64
# Thêm --include-local-assets khi cần gói kiểm thử trên máy có quyền sử dụng tài nguyên.
# Đo hiệu năng Release (Phase 6B-2.2a):
# ./target/release/bvn-native --perf-profile --export-info /tmp/bvn_perf_profile.json
# Chế độ Internet P2P encrypted UDP developer CLI (Phase 5C-1 & 5C-2 STUN/ICE):
# ./target/debug/bvn-native --internet-connection-info --bind 127.0.0.1:7200
# ./target/debug/bvn-native --internet-transport-test --frames 300
# ./target/debug/bvn-native --internet-host --bind 127.0.0.1:7200 --export-info /tmp/host.json --frames 3600
# ./target/debug/bvn-native --internet-join --bind 127.0.0.1:7201 --peer-info /tmp/host.json --frames 3600
# ./target/debug/bvn-native --internet-gather-candidates --bind 127.0.0.1:0
# ./target/debug/bvn-native --internet-ice-test --frames 300
# .venv/bin/python tools/test_internet_ice_dual_process.py
# Chế độ Internet P2P Manual Invite/Reply & Fallback CLI (Phase 5C-3 & 5C-4):
# ./target/debug/bvn-native --internet-invite-test --frames 300
# ./target/debug/bvn-native --internet-invite-host --bind 127.0.0.1:7200 --export-info /tmp/invite.txt --peer-info /tmp/reply.txt --frames 3600
# ./target/debug/bvn-native --internet-invite-join --bind 127.0.0.1:7201 --peer-info /tmp/invite.txt --export-info /tmp/reply.txt --frames 3600
# .venv/bin/python tools/test_internet_invite_dual_process.py
# ./target/debug/bvn-native --internet-fallback-test --frames 300
# .venv/bin/python tools/test_internet_fallback.py
```

## Hướng dẫn nhanh (Không cần Terminal — `0.1.0-phase6b2.2a`)

- Xem hướng dẫn chơi Online & LAN chi tiết cho người dùng tại [docs/MULTIPLAYER_USER_GUIDE.md](docs/MULTIPLAYER_USER_GUIDE.md), ghi chú bản Preview tại [docs/MULTIPLAYER_PREVIEW_RELEASE.md](docs/MULTIPLAYER_PREVIEW_RELEASE.md), và giới hạn/trạng thái nghiệm thu tại [docs/KNOWN_ISSUES.md](docs/KNOWN_ISSUES.md).

## Mời bạn chơi Internet P2P, Dự phòng 0 Đồng & Giới hạn Chi phí

1. **Direct P2P (STUN/ICE — 0 đồng, ưu tiên số 1)**: Cả hai máy mở **Online Multiplayer -> Network Settings**, bật **STUN / NAT Discovery** và xác nhận **STUN Consent** (cảnh báo: máy chủ STUN thấy IP công khai của bạn; mặc định tắt khi chỉ test localhost/LAN). Host vào **Internet P2P — Experimental -> Create Invite Room** (`BVN-INVITE1:`), Guest vào **Join With Invite Code** (`BVN-REPLY1:`).
2. **Khi Direct P2P thất bại (Symmetric NAT / CGNAT chặn hole punching)**: Màn hình **Internet Fallback** hiển thị `"Direct P2P connection unavailable."` với các lựa chọn do bạn chủ động xác nhận: thử lại Direct ICE, đổi card mạng nội bộ khác (`Direct Local Network`), hoặc dùng mạng **Virtual LAN bạn đã tự thiết lập** bên ngoài (WireGuard / Tailscale / ZeroTier — game không tự cài VPN, không chạy `sudo`, không sửa firewall/router và vẫn bắt buộc **Noise_XX** + ChaChaPoly E2EE).
3. **Optional TURN Relay & Chi phí**: **Relay fallback: not configured** (`0 đồng` chi phí máy chủ — dự án không thuê VPS, không chạy TURN server miễn phí công cộng vì giới hạn băng thông/egress trả phí và quyền riêng tư).

## Điều khiển & Giao diện (Phase 4E -> 6B-2.2a Preview `0.1.0-phase6b2.2a`)

- **Main Menu & Selection**:
  - `W/S` hoặc `ArrowUp/ArrowDown` di chuyển | `Enter` / `J` / `Space` / Click chuột chọn | `Esc` quay lại / Pause trận đấu.
  - Có `Local Multiplayer (2P VS Best-of-3)`, `Online Multiplayer` (LAN Host/Join/Discover Room, `Internet P2P — Experimental` Invite/Reply & Fallback, Network Settings, Connection Diagnostics), `Training Mode`, `Settings` (Display `800x600`..`2560x1440` + `Fullscreen`, Audio, Controls, Network/Diagnostics shortcuts, lưu XDG `~/.config/bvn-native/settings.json`), `Exit Game`.
- **Player 1** (`ConfigVO` mặc định, đổi phím trong Settings):
  - `A` / `D`: Di chuyển | `S`: Phòng thủ | `S + K`: Tụt khỏi platform `FloorVO` | `J` (`W+J` / `S+J`): Đánh thường (`砍技2`/`砍技1`) | `K` / `Space`: Nhảy
  - `U` (`W+U` / `S+U`): Kỹ năng (`招1`/`招3`/`招2`/trên không `跳招`) | `I` (`W+I` / `S+I`): Bisha | `L` / `LShift`: Lướt | `O`: Gọi Assist (`fzqi = 100`) | `J + K` (`W+J+K` / `S+J+K`): Biến hình (`万解`/`万解W`/`万解S`, `Qi >= 300`)
- **Player 2**:
  - `Left` / `Right` / `Up` / `Down`: Di chuyển & Phòng thủ (`Down + Num2`: Tụt tầng)
  - `Numpad1` (`/`): Đánh | `Numpad2` (`RShift`): Nhảy | `Numpad3` (`;`): Lướt | `Numpad4` (`,`): Kỹ năng | `Numpad5` (`.`): Bisha | `Numpad6` (`\`): Assist
- **Audio & Developer/Training Controls** (không xung đột phím chơi game):
  - `M`: Mute/Unmute | `-` / `=`: Giảm/Tăng âm lượng | `F11`: Fullscreen
  - `F1`: Debug HUD Overlay | `F2` / `F7`: Đổi biến thể P1 / P2 | `F3`: Hitbox/Collision Gizmos
  - `F4`: Chế độ Dummy (Training) | `F5`: Reset hiệp/trận | `F6`: Cấp P1 `300` Qi + `100` FzQi (Training)
  - `F8`: Đổi Stage | `F9`: Đổi Assist P1 | `F10`: Step 1 frame (Pause) | `[` / `]`: Dev Clip Preview | `Esc`: Pause / Quay lại Menu
