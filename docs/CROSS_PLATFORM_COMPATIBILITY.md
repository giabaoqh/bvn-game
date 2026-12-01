# Cross-Platform Compatibility Audit (Linux x86_64 & Windows x86_64)

## 1. Tổng quan Dependencies & Platform Surface

| Thành phần | Tình trạng Linux x86_64 | Kế hoạch / Ghi chú Windows x86_64 | Rủi ro |
|---|---|---|---|
| **Bevy `0.20.1` (`2d`, `ui`, `audio`, `mp3`)** | Verified (`cargo test`, Wayland/Vulkan RTX 3050) | Hỗ trợ qua `winit` + `wgpu` (DX12 / Vulkan) | Pending Windows runtime check |
| **GGRS `=0.13.0` (`sync-send`)** | Verified (deterministic Q24.8, 0 desyncs) | Pure Rust integer/fixed-point simulation | **Cần chạy `--verify-replay-fixture` trên Windows thực** |
| **UDP Sockets (`LanUdpSocket`, Discovery)** | Verified (`WouldBlock`, `ConnectionReset` ignored) | `WSAEINPROGRESS` / `WSAECONNRESET` (`ErrorKind::ConnectionReset`) đã được xử lý tường minh | Kiểm tra Windows Defender Firewall UDP prompt |
| **Audio (`symphonia`, `rodio`, `cpal`)** | Verified (ALSA/PipeWire MP3) | WASAPI trên Windows | Pending Windows audio playback verify |
| **Keyboard Input (`ButtonInput<KeyCode>`)** | Verified (`A/D/W/S/J/K/U/I/O`...) | Phím `KeyCode` chuẩn `winit` | Độc lập OS |
| **Clipboard Integration** | `wl-copy`/`xclip`/`xsel` + `IN_APP_CLIPBOARD` fallback | `powershell Get-Clipboard` / `cmd /C clip` + `IN_APP_CLIPBOARD` fallback | An toàn ngay cả khi thiếu binary clipboard |
| **Filesystem Paths & `AssetRootResolver`** | Verified (`std::path::Path`, chạy được từ `/tmp`) | Hỗ trợ `\`, case-insensitive & Unicode via `PathBuf`; asset manifest giữ đường dẫn tương đối `/` | Đã loại bỏ mọi `/home/` path khỏi `src/` |
| **`SettingsConfig` Persistence** | `$XDG_CONFIG_HOME/bvn-native/settings.json` | `%APPDATA%\bvn-native\settings.json` (`#[cfg(target_os = "windows")]`) | Pending Windows write verify |
| **Simulation & Snapshot Checksums** | Integer `i32`/`u16`/`u8` + Q24.8 fixed-point; FNV-1a/SplitMix64 | Không phụ thuộc architecture pointer size hay đường dẫn tuyệt đối trong `asset_fingerprint` | Cần đối chiếu chéo replay fixture |
| **`BUILD_COMPAT_ID`** | `"bvn-native-0.1.0-phase5b1"` | Giống nhau giữa Linux & Windows (không nhúng OS path) | Khớp đa nền tảng |

---

## 2. Yêu cầu Runtime đối với người chơi cuối

- Khi chạy bản đóng gói (kèm tài nguyên `generated/` và `imported/` hợp lệ do người dùng tạo):
  - **Không** cần cài Rust (`rustc`/`cargo`).
  - **Không** cần cài Python.
  - **Không** cần cài Java / JPEXS FFDec (FFDec/Python chỉ phục vụ bước chuyển đổi `tools/` của developer/người dùng khi trích xuất từ bản ZIP hợp lệ).
