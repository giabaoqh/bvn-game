# Portable Distribution Structure (Phase 5B-4)

## 1. Cấu trúc gói kiểm thử cục bộ

Script đóng gói Linux mặc định chỉ chứa engine. Thêm `--include-local-assets` để tạo cấu trúc có tài nguyên dưới đây khi kiểm thử riêng trên máy. Gói Windows chứa engine và có thể dùng `--asset-root` để chọn tài nguyên đã chuẩn bị cục bộ.

```text
bvn-native/
├── bvn-native (hoặc bvn-native.exe trên Windows)
├── generated/         (tài nguyên đã biên dịch cục bộ bởi người dùng)
├── imported/          (tài nguyên đã trích xuất hợp lệ từ bản gốc của người dùng)
├── exported/*/sounds/ (chỉ giữ file SFX MP3 được generated/audio/manifest.json tham chiếu, không kèm raw script AS3/sprite thô)
├── bvn_3600f_replay_fixture_v11.json (fixture đối chiếu determinism)
├── README.txt
├── VERSION
└── manifest.json      (gói Linux)
```

---

## 2. Phân tách nguồn & Bản quyền

| Thành phần | Nguồn gốc | Có thể công khai / phân phối? |
|---|---|---|
| Mã nguồn engine Rust/Bevy (`src/`, `tools/`) | Open-source tự viết trong workspace | Có |
| Executable (`bvn-native` / `bvn-native.exe`) | Biên dịch từ mã nguồn Rust | Có (không nhúng asset BVN) |
| `generated/` & `imported/` | Chuyển đổi từ `bvn-3.5.zip` hợp lệ của người dùng | **Không** công khai nếu chưa được cấp phép |
| `settings.json` & `diagnostics/` | Lưu cục bộ tại XDG / `%APPDATA%` trên máy người chơi | Cục bộ người dùng |

`AssetRootResolver` ([src/asset_root.rs](../src/asset_root.rs)) tự động tìm `generated/` và `imported/` ngay cạnh executable bất kể thư mục làm việc (`cwd`) đang ở đâu (tuyệt đối không đưa đường dẫn tuyệt đối vào `asset_fingerprint` hay `BUILD_COMPAT_ID`).

## 5. Phase 6B-2.1 Preview (`0.1.0-phase6b2.1`)

- `tools/package_linux_bundle.py` → `VERSION = 0.1.0-phase6b2.1`, fixture `bvn_3600f_replay_fixture_v13.json`.
- Engine-only (default): 160M (binary 167,207,784 bytes, unstripped). Without assets the binary reports `[asset-root-error]`; with `--asset-root <workspace>` it verifies the V13 fixture (PASS).
- `--include-local-assets`: 874M, includes the 14 promoted assist bundles. Inside the bundle `--verify-replay-fixture bvn_3600f_replay_fixture_v13.json` PASS (`0xc6e768f5207a647d`) and `--synctest 2,4,6,8` PASS (`0x8b593ca8eaf15e70`).
- Local-assets packages are for private testing on the owner's machine only; do not distribute them.
