# Animation Conversion Pipeline (Phase 2)

Tài liệu mô tả quy trình chuyển đổi animation từ Flash SWF sang định dạng native cho Rust/Bevy (đã kiểm chứng trên `ichigo` và `ichigo_bankai`).

## 1. Luồng xử lý dữ liệu

1. **Giải mã timeline SWF (`tools/swf_timeline.py`)**:
   - Đọc `DefineShape1..4`, `DefineSprite`, `PlaceObject` / `PlaceObject2` / `PlaceObject3`, `RemoveObject` / `RemoveObject2`, `ShowFrame`, `FrameLabel`, `SymbolClass`.
   - Duy trì **display list inheritance** qua các frame (cập nhật `matrix`, `color_transform`, `visible`, `name` khi `HasMove` không kèm `HasCharacter`).
   - Chuyển đổi tọa độ twips → pixel (`1 px = 20 twips`) và nhân ma trận 2D lồng nhau (`M_world = M_parent * M_child`).
2. **Xuất frame PNG nền trong suốt (JPEXS FFDec v26.6.0)**:
   - Xuất từng `DefineSprite` (`1541` cho `ichigo`, `499` cho `ichigo_bankai`) thành chuỗi PNG RGBA nền trong suốt giữ nguyên origin chung của sprite.
3. **Trích xuất metadata, sự kiện & va chạm (`tools/extract_animations.py`)**:
   - Đọc `defineAction` trong `main_mc.as` (`frame2` cho `ichigo`, `frame3` cho `ichigo_bankai`).
   - Đọc timeline frame script trong `一护全动作_2.as` và `一护万解全动作_16.as` để tách `AnimationEvent` và phân loại `loop_behavior` (`loop`, `end_to_idle`, `stop_at_end`, `none`).
   - Tách riêng lớp va chạm (`bdmn` hurtbox, `*atm` hitbox, `AImain` AI sensor) sang `collision.json` theo tọa độ gốc nhân vật `(0, 0)`.
4. **Đóng gói Sprite Atlas (`tools/build_atlas.py`)**:
   - Chạy bằng Pillow trong `.venv`.
   - Ước lượng `canvas_origin` bằng median đối chiếu giữa bounding box PNG và `frame_visual_bounds` từ SWF.
   - Trim pixel trong suốt, giữ nguyên `pivot_x`/`pivot_y` và `offset_x`/`offset_y`.
   - Loại bỏ frame trùng lặp bằng SHA-256 (`deduplicated_frames`).
   - Đóng gói deterministic theo shelf packing vào nhiều page (`atlas_0.png`, `atlas_1.png`, ...; mặc định `2048x2048`, `padding=2`).
5. **Kiểm tra & Preview**:
   - `tools/validate_native_assets.py`: Kiểm tra schema JSON, kích thước page, giới hạn rect và tính đầy đủ của frame.
   - `tools/animation_preview.py`: Giao diện web cục bộ (`http://127.0.0.1:8765/`) hiển thị 30 FPS, Play/Pause, Next/Prev, Speed, Pivot/Bounds và lớp debug collision.

## 2. Giới hạn đã ghi nhận ở Phase 2

- Nested MovieClip bên trong một frame được tính bounding box ở frame 0 khi đứng yên; các hiệu ứng có timeline con tự chạy độc lập (`currentFrameLabel != "stop"` trong `FighterMC.as`) hoặc phụ thuộc runtime ActionScript (`moveToTarget`, `setCross`) sẽ cần runtime animation state ở Phase 3.
- Trong `ichigo_bankai`, 4 frame (`608`, `609`, `610`, `1112`) là frame rỗng hoàn toàn (`empty: true`) và được giữ nguyên trong `atlas.json` thay vì tự tạo hình giả.
