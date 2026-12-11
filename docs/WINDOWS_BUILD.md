# Windows x86_64 Build & Verification Guide (Phase 5B-4)

## 1. Phương án hỗ trợ

Theo ràng buộc môi trường (không chạy `sudo` để cài thêm cross-compiler toolchain trên Arch Linux), dự án ưu tiên:
1. **Native build trực tiếp trên Windows 10/11 (x86_64)** bằng [tools/build_windows.ps1](../tools/build_windows.ps1).
2. **CI Workflow template trên `windows-latest`** tại [.github/workflows/build_cross_platform.yml](../.github/workflows/build_cross_platform.yml).

*(Cả `x86_64-w64-mingw32-gcc` lẫn `cargo-xwin` đều không có sẵn trên máy Linux hiện tại; do đó bản binary Windows `.exe` và xác minh checksum Windows đang ở trạng thái **Pending Windows Build & Execution**.)*

---

## 2. Yêu cầu cài đặt trên Windows

- **Rust MSVC toolchain** (`x86_64-pc-windows-msvc`, Rust `>= 1.97`, khuyến nghị `1.100+`).
- **Visual Studio Build Tools 2022** với workload *Desktop development with C++* (MSVC + Windows SDK).
- Tài nguyên `generated/` và `imported/` do người dùng tự chuẩn bị hợp lệ theo `README.md`.

---

## 3. Lệnh build & xác minh determinism trên Windows

Mở PowerShell tại thư mục gốc dự án:

```powershell
cargo build --release --locked
.\target\release\bvn-native.exe --verify-replay-fixture tests\fixtures\bvn_3600f_replay_fixture_v11.json
```

Hoặc chạy script đóng gói sẵn:

```powershell
powershell -ExecutionPolicy Bypass -File tools\build_windows.ps1
```

Script build `target\release\bvn-native.exe` và tạo gói engine tại `dist\bvn-native-windows-x86_64\`. Chọn một thư mục mới bằng `-BundleDir` nếu đích mặc định đã tồn tại.

Trên máy Windows đã chuẩn bị tài nguyên cục bộ, dùng `-AssetRoot` để xác minh replay v11 đủ 3.600 frame trước khi đóng gói.

```powershell
.\tools\build_windows.ps1 -AssetRoot 'C:\path\to\workspace'
```
