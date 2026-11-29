# AGENTS.md — BVN Native Online

Tài liệu này lưu trữ các yêu cầu cốt lõi, ràng buộc kỹ thuật và quy tắc làm việc cho dự án **BVN Native Online**.

## 1. Mục tiêu dự án
- Port **Bleach vs Naruto 3.5** từ ActionScript 3 / Flash sang **Rust native**.
- Sử dụng **Bevy Game Engine**.
- Hỗ trợ đa nền tảng: **Windows** và **Arch Linux** (bao gồm **Wayland** và **Niri**).
- Tái sử dụng tài nguyên game gốc mà người dùng có quyền sử dụng thông qua pipeline import/export cục bộ.
- **Không** sử dụng Flash, Ruffle, Electron hoặc WebView làm runtime của sản phẩm cuối.
- Hỗ trợ **local multiplayer** và **P2P online** trong tương lai.
- **Không** yêu cầu máy chủ trả phí (ưu tiên LAN, P2P trực tiếp, signaling/STUN miễn phí hoặc tự host nhẹ nếu cần).

## 2. Quy tắc bảo mật, bản quyền & môi trường
- **Không** tự ý cài package hệ thống bằng `sudo`.
- **Không** xóa hoặc chỉnh sửa file gốc (`original/bvn-3.5.zip` hoặc bản sao gốc của người dùng).
- **Không** upload tài nguyên game gốc lên Internet.
- **Không** commit `original/`, `imported/`, `exported/`, `target/` hay tài nguyên game chưa được cấp phép vào Git.
- **Không** tuyên bố đã hoàn thành tính năng nếu chưa biên dịch và kiểm thử thực tế.

## 3. Nguyên tắc kiến trúc & mã nguồn
- **Tách biệt Simulation và Presentation**:
  - Logic chiến đấu (`core` / simulation) phải **deterministic** (tất định), dùng số nguyên hoặc fixed-point (`i32`, `u16`, `u8`, v.v.), không phụ thuộc `f32`/`f64` không tất định hoặc RNG không kiểm soát, và trạng thái trận đấu phải hỗ trợ `Clone` để phục vụ rollback netcode (GGRS).
  - Bevy ECS đóng vai trò shell: rendering, audio, input polling, UI, networking transport.
- **Không suy đoán logic gameplay từ ảnh**:
  - Hitbox, hurtbox, frame data, sát thương, cancel window, hitstun/blockstun phải được đối chiếu trực tiếp từ ActionScript 3 / config XML trong bản game hợp lệ của người dùng.
- **Xác minh thực tế**:
  - Mọi thay đổi Rust phải qua `cargo test` và kiểm tra build/run phù hợp trước khi báo cáo.
