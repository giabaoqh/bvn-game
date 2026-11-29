# Input Protocol — BVN Native Online (Phase 5A)

## 1. Cấu trúc `NetInput`
`NetInput` ([src/netcode/input.rs](file:///home/giabaoqh/Projects/bvn-native/src/netcode/input.rs)) là bitmask `u16` kích thước cố định 2 bytes (`#[repr(C)]`, `Copy + Clone + PartialEq + Eq + Default + Serialize + Deserialize + Pod + Zeroable`):

| Bit | Hằng số | Ý nghĩa |
|---|---|---|
| `0` | `BTN_LEFT` | Giữ trái |
| `1` | `BTN_RIGHT` | Giữ phải |
| `2` | `BTN_UP` | Giữ lên |
| `3` | `BTN_DOWN` | Giữ xuống |
| `4` | `BTN_JUMP` | Nhảy |
| `5` | `BTN_DASH` | Lướt |
| `6` | `BTN_ATTACK` | Đánh thường |
| `7` | `BTN_SKILL` | Kỹ năng |
| `8` | `BTN_BISHA` | Tuyệt kỹ |
| `9` | `BTN_WANKAI` | Biến hình |
| `10` | `BTN_ASSIST` | Gọi Assist |

## 2. Suy luận Edge-Trigger An Toàn Rollback
- Mạng **không** truyền các cờ `*_just_pressed` thô vì khi GGRS dự đoán (`PredictRepeatLast`), cờ `just_pressed` sẽ bị lặp lại sai lệch trên các frame dự đoán.
- Thay vào đó, `RollbackSnapshot` lưu `prev_buttons: [u16; 2]` và `NetInput::to_fighter_input(prev)` tính `rising = (!prev.buttons) & cur.buttons` ngay trong simulation deterministic.
- Nếu `InputStatus::Disconnected`, `NetInput::from_ggrs_input` trả về `NetInput::default()` (0).
