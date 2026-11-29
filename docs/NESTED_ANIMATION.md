# Nested MovieClip Runtime Architecture (`Phase 4C-3`)

Tài liệu mô tả pipeline trích xuất và runtime 30 FPS cho các child `MovieClip` nhiều frame lồng bên trong `DefineSprite_1541` (`ichigo`) và `DefineSprite_499` (`ichigo_bankai`).

## 1. Quy tắc Playback theo `FighterMC.renderChildren`

Qua mã nguồn `FighterMC.as` (`renderChildren()`):
1. Bỏ qua các child đặt tên `"AImain"`, `"bdmn"`, hoặc chứa `"atm"` (chỉ là sensor/hurtbox/hitbox) và các child có `totalFrames < 2`.
2. Mỗi tick animation 30 FPS:
   - Nếu `child.currentFrameLabel == "stop"` thì giữ nguyên frame hiện tại (`stopped = true`).
   - Ngược lại, nếu đang ở `totalFrames` thì quay về frame `1`; nếu chưa thì sang frame tiếp theo (`frame + 1`).

## 2. Dữ liệu trích xuất từ `ichigo.swf`

Hàm `extract_nested_animations_metadata` trong [extract_animations.py](file:///home/giabaoqh/Projects/bvn-native/tools/extract_animations.py) và `_pack_sprite_collection` trong [build_atlas.py](file:///home/giabaoqh/Projects/bvn-native/tools/build_atlas.py) sinh:
- **`ichigo`** (`nested_animations.json` + `nested_atlas.json`): **6** multi-frame visual child sprites (`77` 12f cho `站立`/`瞬步`, `113` 4f cho `落`, `185` 10f cho `击飞`, `371` 24f cho `胜利`, `1045` 4f có xoay cho `万解`, `2320` 4f cho `跳`), đóng gói thành **21** unique sprites trên 1 page atlas.
- **`ichigo_bankai`** (`nested_animations.json` + `nested_atlas.json`): **9** multi-frame visual child sprites (`166`, `263`, `344`, `430`, `988`, `1309`, `1366`, `1782`, `2040`), đóng gói thành **27** unique sprites trên 1 page atlas.

## 3. Tách biệt giữa Simulation và Rendering

- **Simulation** ([simulation/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/simulation/mod.rs)): lưu `FighterSimState::nested_children: Vec<NestedChildRuntimeState>` được sắp theo `sprite_id`, cập nhật tất định ở 30 FPS qua `sync_and_advance_nested_children` và đưa vào `MatchSimState::state_hash()`.
- **Rendering** ([rendering/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/rendering/mod.rs)): `sync_projectiles_and_nested_sprites` áp dụng đầy đủ affine `NestedMatrix2D(a, b, c, d, tx, ty)` (tịnh tiến, scale, xoay `atan2(b, a)` khi `b/c != 0` và lật theo `facing_right`) cùng `NestedColorTransform`. Khi `frame == 1`, ảnh composite của parent frame đã chứa sẵn trạng thái frame 1 của child nên chỉ vẽ lớp overlay động từ `frame > 1` trở đi.
