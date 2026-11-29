# Asset Root Resolution — BVN Native Online (Phase 5B-2.1)

## 1. Nguyên nhân gốc (đã xác minh từ source Bevy 0.20.1)
Trong `bevy_asset-0.20.1/src/io/file/mod.rs`:
- `FileAssetReader::new(path)` tính `get_base_path().join(path)`.
- `get_base_path()` ưu tiên `BEVY_ASSET_ROOT`, tiếp theo `CARGO_MANIFEST_DIR`, cuối cùng là `std::env::current_exe().parent()`.
- Khi dùng `AssetPlugin { file_path: ".".into(), .. }`, `cargo run` có `CARGO_MANIFEST_DIR` nên resolve đúng gốc dự án; nhưng khi chạy trực tiếp `./target/debug/bvn-native`, không có `CARGO_MANIFEST_DIR` nên Bevy rơi về `target/debug/`, gây lỗi `Path not found` cho `generated/` và `imported/`.

## 2. Kiến trúc `AssetRootResolver` (`src/asset_root.rs`)
`AssetRoot::resolve(cli_asset_root)` kiểm tra theo thứ tự ưu tiên:
1. CLI `--asset-root <dir>` (báo lỗi ngay nếu không hợp lệ).
2. Biến môi trường `BEVY_ASSET_ROOT` (báo lỗi ngay nếu không hợp lệ).
3. Biến môi trường `CARGO_MANIFEST_DIR` (khi chạy qua Cargo).
4. Thư mục chứa executable và các thư mục cha (bản đóng gói hoặc developer `target/debug/`).
5. Working directory hiện tại và các thư mục cha.

Mỗi ứng viên phải vượt qua `AssetRoot::validate_candidate` (kiểm tra `generated/characters`, `generated/stages/manifest.json`, `generated/assists/manifest.json`, `generated/ui/manifest.json`, `generated/audio/manifest.json`, `imported/assets/` và ít nhất 1 bundle nhân vật).

## 3. Đồng bộ `std::fs` & `AssetServer` + Kiểm chứng Texture thực tế
- `AssetPlugin.file_path` được cấu hình bằng đường dẫn tuyệt đối `asset_root.bevy_file_path()`.
- Toàn bộ loader Rust (`CharacterRegistry`, `StageRegistry`, `AssistRegistry`, `AudioManifest`, `UiAssetManifest`) đọc từ `AssetRoot`, còn `AssetServer::load` luôn nhận đường dẫn tương đối chuẩn hóa (`to_bevy_rel_path`).
- `MatchLoadingState` bổ sung bước `LoadTaskStep::VerifyTextures`: kiểm tra `asset_server.get_load_state(&handle)` tới khi toàn bộ texture bắt buộc đạt `LoadState::Loaded`; nếu `LoadState::Failed`, hiển thị lỗi và nút quay lại menu, tuyệt đối không vào `InMatch` với màn hình trống.
- `AssetRoot` không bao giờ đi vào `MatchSimState::state_hash()` hay `MatchConfig::asset_fingerprint`.
