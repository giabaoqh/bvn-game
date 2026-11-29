# Native Audio System (`Phase 4C-4`)

Tài liệu mô tả hệ thống âm thanh MP3 native dùng `bevy::audio` (`features = ["audio", "mp3"]` qua `rodio`/`symphonia`), dữ liệu manifest và cơ chế chống phát trùng cho rollback.

## 1. Pipeline Manifest (`tools/extract_audio_manifest.py`)

Tệp `generated/audio/manifest.json` tổng hợp tự động:
- **BGM (`22` mục trong manifest)**: quét từ `imported/assets/config/fighter.xml`, `imported/assets/config/map.xml` và thư mục `imported/assets/bgm/`.
  - `bgm/character/ichigo.mp3` tồn tại trên đĩa và dùng làm BGM mặc định của sandbox.
  - **`bgm/naruto.mp3`** (được tham chiếu ở nhiều fighter trong `fighter.xml`) **không tồn tại** trong archive; manifest ghi rõ `exists: false` và đưa vào `missing_assets.bgm`, tạo `[audio-warning]` lúc khởi động và fallback im lặng an toàn thay vì panic.
- **Global SFX (`3` mục)**: `step1.mp3`, `step2.mp3`, `step3.mp3` từ `imported/assets/sounds/sound.xml`.
- **Character Timeline & Voice Sounds**:
  - Đối chiếu trực tiếp SWF `StartSound` (tag 15) của Sprite `1541` (`39` cues cho `ichigo`) và Sprite `499` (`52` cues cho `ichigo_bankai`) với các file `.mp3` trong `exported/ichigo/sounds/` theo tiền tố `swf_sound_id`.
  - Đối chiếu các voice `defineHurtSound`, `defineHurtFlySound`, `defineDieSound` từ `main_mc.as`.

## 2. Ràng buộc Rollback & Tất định

- `MatchSimState` sinh `AudioCueEvent { tick, fighter_id, kind, swf_sound_id, sound_key }` vào `tick_audio_events` (được đánh dấu `#[serde(skip, default)]` và **loại trừ hoàn toàn** khỏi `MatchSimState::state_hash()`).
- [`AudioEventDeduplicator`](file:///home/giabaoqh/Projects/bvn-native/src/audio/mod.rs) giữ bộ nhớ trượt theo khóa `(tick, fighter_id, sound_key)` để khi mô phỏng re-simulate cùng tick trong tương lai (rollback), cùng một sự kiện âm thanh không bị phát lặp lại.

## 3. Điều khiển & Kênh âm lượng

- Hỗ trợ bật/tắt tiếng (`M`), chỉnh âm lượng tổng (`-` / `=`), cấu hình riêng `master_volume`, `bgm_volume`, `sfx_volume`, `voice_volume` trong `AudioConfigResource`.
