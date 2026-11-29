# Character, Assist & Stage Selection — BVN Native Online

## 1. Nguyên tắc tải theo nhu cầu & Registry động
- Màn hình chọn tướng **không hardcode danh sách nhân vật**. Toàn bộ danh sách được dựng động từ `AssetCatalogResource.char_summaries` qua `CharacterRegistry::discover_metadata_only` ([src/character/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/character/mod.rs)).
- Khi mở `CharacterSelection`, hệ thống **chỉ nạp thumbnail portrait** (`imported/assets/face/*.png`), giữ `variants.len() == 0` nhằm tránh đưa atlas nhân vật vào VRAM trước khi bắt đầu trận.

## 2. Character Selection ([src/ui/menus.rs](file:///home/giabaoqh/Projects/bvn-native/src/ui/menus.rs))
- Phân biệt rõ biến thể gốc (`[BASE ROSTER]`: `ichigo`, `naruto`) và biến thể biến hình (`[TRANSFORM VARIANT]`: `ichigo_bankai`, `ichigo_vizored`, `naruto_oneTail`) cùng trạng thái tương thích (`Supported` hoặc `Partial (missing: ...)`).
- Hỗ trợ Random chọn tất định (`random`, `random_bleach`, `random_naruto` theo `comic_type` của `select.xml`), khóa ID thực ngay khi Confirm trước khi bước vào `MatchLoading`.
- Hai con trỏ độc lập cho P1 (`A/D/W/S` + `J` Confirm / `K` Cancel) và P2 (`Arrow` + `Num1/Slash` Confirm / `Num2/RShift` Cancel). Trong `Training`, P1 lần lượt chọn nhân vật cho mình và cho Dummy P2 (`SelectFighterStage.as:1052`).

## 3. Assist Selection
- Dựng động từ `AssistRegistry` (`kon`, `uryuu`), kèm mục `Random Assist` và `No Assist (Disable)`.
- Thống kê minh bạch số nhân vật trợ thủ trong `assist.xml` chưa được port SWF và không cho phép chọn mục thiếu bundle.

## 4. Stage Selection
- Dựng động từ `StageRegistry` (`desert`, `shuangji`), hiển thị thumbnail gốc `imported/assets/map/<id>.png`, tên, giới hạn `left..right`, cao độ `player_bottom`, số tầng `FloorVO`, và BGM map.
- Khi xác nhận Stage, dữ liệu tạo thành `MatchConfig` hoàn chỉnh, tính `asset_fingerprint`, lập kế hoạch nạp chuyển sang `MatchLoading`.
