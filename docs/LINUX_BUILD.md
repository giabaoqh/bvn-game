# Linux Release Build & Runtime Verification (Phase 5B-4)

## 1. Build Release

```bash
cargo build --release --locked
```

Executable được xuất tại `target/release/bvn-native`.

---

## 2. Đánh giá Runtime Dependencies

Kiểm tra thư viện động trực tiếp bằng `ldd target/release/bvn-native`:
- Liên kết trực tiếp (`ldd`): `libwayland-client.so.0`, `libasound.so.2` (`alsa-lib`), `libudev.so.1` (`systemd-libs`), `libffi.so.8`, `libgcc_s.so.1`, `libm.so.6`, `libc.so.6`, `/lib64/ld-linux-x86-64.so.2`.
- Nạp động qua `dlopen` khi chạy GUI (`wgpu` / `winit`): `vulkan-icd-loader` (driver Vulkan GPU) và `libxkbcommon`.
- **Không** phụ thuộc Rust, Python, Java hay JPEXS FFDec khi chạy.

---

## 3. Portable Bundle & Kiểm thử độc lập Working Directory

```bash
python3 tools/package_linux_bundle.py --include-local-assets --out /tmp/bvn-portable-test
cd /tmp/bvn-portable-test
./bvn-native --verify-replay-fixture bvn_3600f_replay_fixture_v11.json
./bvn-native --synctest
./bvn-native
```

Lệnh đóng gói mặc định chỉ chứa engine. Dùng `--asset-root /đường/dẫn/workspace` khi chạy gói engine với tài nguyên ở thư mục khác. Mỗi lần đóng gói cần một thư mục đích mới.

Thêm `--strip` để giảm dung lượng executable trong gói. Trên bản release Phase 6A-5.3, kích thước giảm từ 167.154.656 xuống 98.404.008 byte (41,1%). Bản sao này chạy từ `/tmp` với tài nguyên cục bộ qua `--asset-root` và đạt replay v11 (3.600 frame, 12 checkpoint) cùng SyncTest ở khoảng lùi 2, 4, 6 và 8 frame. Executable gốc trong `target/release` vẫn giữ bảng ký hiệu cho chẩn đoán.

Xem chi tiết cấu trúc bundle tại [PORTABLE_DISTRIBUTION.md](PORTABLE_DISTRIBUTION.md).
