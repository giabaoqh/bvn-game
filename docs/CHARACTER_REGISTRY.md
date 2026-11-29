# Character Registry Architecture (`Phase 4D-1B`)

Thiết kế [`CharacterRegistry`](file:///home/giabaoqh/Projects/bvn-native/src/character/mod.rs) thay thế danh sách tĩnh `[ichigo, ichigo_bankai]` bằng cơ chế tự động khám phá và kiểm định đồ thị biến hình.

## 1. Khám phá Bundle & Thứ tự tất định

- Quét tất cả thư mục con có `character.json` dưới `generated/characters/` theo thứ tự từ điển tăng dần:
  1. `ichigo` (`index = 0`)
  2. `ichigo_bankai` (`index = 1`)
  3. `ichigo_vizored` (`index = 2`)
  4. `naruto` (`index = 3`)
  5. `naruto_oneTail` (`index = 4`)
- Lưu `CharacterMetadataSummary` gọn nhẹ (`id`, `name`, `comic_type`, `portrait_path`, `transformations`, `gameplay_fingerprint_sha256`) phục vụ menu chọn tướng.
- Hỗ trợ nạp theo yêu cầu (`discover_metadata_only` + `ensure_loaded(&id)`) bên cạnh `load_default` nạp đầy đủ khi khởi động.

## 2. Kiểm định đồ thị biến hình

- `validate_transformation_graph(summaries, strict_missing_targets)`:
  - Kiểm tra chu trình bằng DFS 2 tập `visiting` / `visited`: phát hiện vòng lặp biến hình (ví dụ `A -> B -> A`) trả ngay `AssetLoadError::ValidationError`.
  - Khi `strict_missing_targets = false`: các đích chưa có trong roster (`ichigo_vizored_half`, `naruto_fourTail`) được ghi cảnh báo rõ ràng trong `discovery_warnings`.
  - Khi `strict_missing_targets = true`: trả lỗi `ValidationError` cho kiểm thử/pipeline nghiêm ngặt.

## 3. Fingerprint tương thích

- `catalog_fingerprint()` băm FNV-1a trên danh sách `(id, gameplay_fingerprint_sha256)` theo đúng thứ tự từ điển để phát hiện sai khác dữ liệu giữa các bản build hoặc peer.
