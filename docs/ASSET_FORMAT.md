# Native Asset Format Specification (Phase 2 Verified)

Tài liệu đặc tả định dạng JSON/PNG đầu ra tại `generated/characters/<id>/`, đã được kiểm chứng bởi `tools/validate_native_assets.py` và `src/assets.rs`.

## 1. Quy ước tần số Simulation & Animation
- **Simulation Core**: `60 Hz` (`GameConfig.FPS_GAME = 60`, `src/assets.rs::SIMULATION_FPS`).
- **Animation Timeline**: `30 Hz` (`GameConfig.FPS_ANIMATE = 30`, `src/assets.rs::ANIMATION_FPS`).
- Mỗi frame timeline mặc định tương ứng `2` simulation ticks (`duration_ticks_60hz = frame_count * 2`).

## 2. Cấu trúc file trong `generated/characters/<id>/`, `generated/stages/<id>/`, `generated/assists/<id>/`
- `character.json`: Định nghĩa nhân vật, `start_frame`, `root_frame`, `sprite_id`, `timeline_frames`, `labels_count`, `defense_type`, `portrait_path`, `faces`, `bgm`, `skills` (`defineAction`), `transformations` (`doWanKai`), `gameplay_fingerprint_sha256`.
- `animations.json`: `union_visual_bounds`, `frame_visual_bounds`, và danh sách `clips` (`label`, `start_frame`, `end_frame`, `frame_count`, `fps`, `duration_ticks_60hz`, `loop_behavior`, `loop_target`, `frames`, `events`).
- `atlas.json` & `atlas_0.png..N`: `max_page_size`, `padding`, `canvas_origin`, các trang sprite RGBA đã trim và deduplicate.
- `collision.json`: `coordinate_space = "character_origin_pixels"` và bảng `frames` (`bdmn`, `*atm`, `AImain`).
- `projectiles.json`, `projectile_atlas.json`, `projectile_atlas_*.png`: Projectile (`tzatm`, `zh1atm`, `bs1atm`, `bsatm`, `zh2atm` có `timeout_label_frame`) và thực thể `attackers` (`fenshen`, `fenshen2`, `fensheng`, `lxw`).
- `nested_animations.json`, `nested_atlas.json`, `nested_atlas_*.png`: Multi-frame visual child sprites (`replaces_parent`, `NestedMatrix2D`, `NestedColorTransform`).
- `generated/stages/<id>/`: `stage.json`, `floors.json` (`FloorVO`), `layers.json` (`bg`, `map`, `floor`), `atlas.json`, `atlas_0.png` kèm `generated/stages/manifest.json`.
- `generated/assists/<id>/`: `assist.json` (`skills`, `timeline_events`, `hitboxes_by_frame`, `sound_cues`, `gameplay_fingerprint_sha256`), `atlas.json`, `atlas_0.png` kèm `generated/assists/manifest.json`.
- `sound_cues.json` & `generated/audio/manifest.json`: Version 2 gồm `bgm`, `sfx`, `characters` và `assists`.

## 1. Character Definition (`CharacterDef`)

Ánh xạ từ `fighter.xml` (`FighterVO`) và `main_mc.as`:

```rust
pub struct CharacterDef {
    pub id: String,              // vd: "ichigo"
    pub name: String,            // vd: "黑崎·一护"
    pub comic_type: u8,          // 0 = Bleach, 1 = Naruto (từ @comic_type)
    pub source_swf: String,      // vd: "fighter/ichigo.swf"
    pub start_frame: u16,        // Từ <file startFrame="..."/>; engine nhảy tới start_frame + 1
    pub faces: FaceAssets,       // url, big_url, bar_url, win_url
    pub bgm: Option<BgmRef>,     // url + rate (0..=100)
    pub variants: Vec<CharacterVariantRef>, // Các biến thể cùng chung SWF (start_frame khác nhau)
    pub skills: Vec<SkillDef>,   // Danh sách action từ defineAction(...)
    pub animations: Vec<AnimationClipDef>,
}
```

## 2. Character Variants (`CharacterVariantRef`)

Một file `.swf` (như `fighter/ichigo.swf`) có thể chứa nhiều nhân vật/biến thể qua `startFrame`:

```rust
pub struct CharacterVariantRef {
    pub id: String,          // vd: "ichigo", "ichigo_bankai", "ichigo_vizored_half", "ichigo_vizored"
    pub start_frame: u16,    // 1..=4
    pub sprite_id: u16,      // ID của DefineSprite tương ứng trong SWF (vd: 1541, 499, 1682, 993)
}
```

## 3. Animation Metadata & Frame (`AnimationClipDef`, `SpriteFrameDef`)

Trong Flash, timeline nhân vật chạy ở `FPS_ANIMATE = 30`, trong khi simulation chạy ở `FPS_GAME = 60` (`1` frame timeline = `2` tick simulation ở tốc độ chuẩn).

```rust
pub struct AnimationClipDef {
    pub label: String,               // FrameLabel gốc (vd: "站立", "走", "砍1", "必杀")
    pub start_swf_frame: u32,        // Frame bắt đầu (1-based) trong DefineSprite
    pub end_swf_frame: u32,          // Frame kết thúc trước label tiếp theo
    pub fps: u16,                    // Mặc định 30 (GameConfig.FPS_ANIMATE)
    pub frames: Vec<SpriteFrameDef>,
}

pub struct SpriteFrameDef {
    pub swf_frame: u32,
    pub duration_ticks: u16,         // Số simulation tick (60 Hz) cho frame này (mặc định 2 nếu 30fps -> 60Hz)
    pub sprite_ref: String,          // Tham chiếu tới ảnh/atlas sẽ đóng gói ở Phase 2
    pub pivot: PivotOffset,          // Tọa độ gốc (registration point) của nhân vật trên frame
    pub events: Vec<AnimationEvent>, // Các lệnh frame script gắn tại frame này
    // Hitbox/Hurtbox theo từng frame (bdmn, *atm, AImain) sẽ được bổ sung ở Phase 2
}

pub struct PivotOffset {
    pub x: i32, // Fixed-point / pixel offset (tránh float trong simulation)
    pub y: i32,
}
```

## 4. Animation Event (`AnimationEvent`)

Được ánh xạ trực tiếp từ các lời gọi `$mc_ctrler`, `$fighter_ctrler`, `$effect_ctrler` trong timeline script:

```rust
pub enum AnimationEvent {
    Move { vx: i32, vy: i32 },
    MovePercent { px: i32, py: i32 },
    Damping { dx: i32, dy: i32 },
    StopMove,
    SetApplyGravity(bool),
    Loop { target_label_or_frame: String },
    GotoAndPlay { target: String },
    Stop,
    Idle,
    EndAct,
    EnableCancelWindow { kind: String }, // setAttack, setSkill1, setZhao1, setBisha, ...
    SetTouchFloor { target: String },
    SetHitTarget { action_id: String, target: String },
    FireProjectile { instance_name: String },
    AddQi(i32),
    SetSteelBody { enabled: bool, super_steel: bool },
    DoWanKai,
    TriggerEffect { name: String },      // walk, dash, shadow, shake, shine, bisha, ...
}
```

## 5. Skill Definition (`SkillDef`)

Ánh xạ trực tiếp từ `this.defineAction(id, {...})` trong `main_mc.as` và `HitVO.as`:

```rust
pub struct SkillDef {
    pub id: String,          // vd: "tk", "tz", "k1", "zh1", "sh1", "bs", "sbs", "cbs"
    pub power: i32,          // Sát thương cơ bản
    pub hit_type: i32,       // Loại hit (HitVO.hitType)
    pub hit_x: i32,          // Lực đẩy X (fixed-point / pixel)
    pub hit_y: i32,          // Lực đẩy Y
    pub hurt_time_ms: i32,   // Thời gian hitstun (ms, vd: 300, 400)
    pub hurt_type: i32,      // 0 = đứng, 1 = hất tung/ngã (HitVO.hurtType)
    pub is_break_def: bool,  // Phá phòng thủ hay không
}
```
