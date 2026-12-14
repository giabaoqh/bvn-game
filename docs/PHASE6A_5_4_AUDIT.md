# Trạng thái Phase 6A-5.4 (Hoàn thành)

Phase 6A đạt **65 / 65** playable fighters (`gaara` đã hoàn thiện `sandMc` + attacker `setTouchFloor` + parity report và được promote từ `.staging/`), hoàn tất `23 / 23` playable Tier-4 (trên `25` audited forms gồm 2 mục internal `minato` và `sasuke_susanoo::form_susanoo` vẫn giữ ngoài selectable roster), `35 / 35` Tier-3, `19 / 19` cạnh `doWanKai` và `2 / 2` cạnh internal stance (`21 / 21`).

## Kết quả đã xác minh sau chỉnh sửa cuối (`MATCH_STATE_VERSION = 12`, `PIPELINE_VERSION = "6A-5.4"`)

- `cargo fmt --check`, `cargo clippy --all-targets -j 1 -- -D warnings`, `cargo test -j 1` (**`217 / 217`** qua `66` test binaries, gồm 4 ca tích hợp trong `tests/phase6a5_4_gaara.rs`), bản Debug & Release đều đạt.
- `49 / 49` Python `unittest` không ghi đè toàn bộ cache bundle đạt; `validate_native_assets.py` đạt **`71 / 71 OK`** (`65` fighters, `audio/manifest`, `2` stages, `2` assists, `ui`); `audit_character_roster.py --strict` PASS; `--check-completeness` ghi **`65/65`** fighters, **`0`** báo cáo parity bị thiếu (`55/65` sạch review, `10/65` giữ nguyên `attacker_hitbox_integrity` `PARTIAL` gồm `gaara`, `deidara`, `itachi`, `kakashi_kamui`, `konan`, `orochimaru`, `pain`, `sasuke_susanoo`, `starrk`, `uryuu_ginreigojiaku`), `2/19` stages và `2/37` assists.
- Ma trận đối kháng Release đạt **`4.225 / 4.225 PASS`** (`0 FAIL`, `0 SKIPPED`) ở cả `300`, `1.800` và `3.600` frame (`02c7e43f...` bit-identical `--jobs 1` vs `--jobs 4`).
- Release SyncTest `2, 4, 6, 8` hội tụ tại `0x7e39dff817d025c9`; Replay `bvn_3600f_replay_fixture_v12.json` verified `12` checkpoints (`0x2071d8acc4e5fbf1` / `0x17f43e2b74a38e1a6e144e7e4e2c935b`); historical fixtures `V3–V11` giữ nguyên và bị từ chối đúng phiên bản.
- `34 / 34` ca Python dual-process + `6 / 6` trận Gaara Release `3600f` (2x UDP LAN, 2x `Noise_XX` Invite/Reply, Secure Fallback `3600f`, Rematch soak) PASS với `0` desyncs; portable preview `0.1.0-phase6a5.4` (`792M` / `160M` engine-only) chạy V12 replay, `--synctest`, `--internet-invite-test` và khởi tạo cửa sổ Wayland RTX 3050 Vulkan sạch sẽ.

## Nghiệm thu ngoài môi trường hiện tại (giữ minh bạch)

Kiểm thử tương tác thủ công 2 cửa sổ Wayland/Niri, đo FPS/VRAM GUI liên tục, LAN 2 máy vật lý, WAN P2P qua 2 mạng khác nhau, build/verify trên Windows `x86_64`, và đối chiếu runtime Flash gốc (bị cấm theo `AGENTS.md`) vẫn chưa thực hiện.
