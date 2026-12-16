# Lộ trình phát triển — BVN Native Online

## Giai đoạn 0: Khởi tạo & Chuẩn hóa Workspace (Hiện tại)
- [x] Đọc và đánh giá mã nguồn hiện có (`README.md`, `Cargo.toml`, `src/`, `tools/`).
- [x] Kiểm tra read-only cấu trúc `bvn-3.5.zip` (cần đặt hoặc trỏ tới `original/bvn-3.5.zip` khi chạy pipeline).
- [x] Thiết lập `AGENTS.md`, `docs/ARCHITECTURE.md`, `docs/ROADMAP.md`, `docs/PROGRESS.md`.
- [x] Cập nhật `.gitignore` bảo vệ `original/`, `imported/`, `exported/`, `target/` và tài nguyên chưa cấp phép.
- [x] Xác nhận `cargo test` và `cargo run` chạy thành công trên prototype hiện tại.

## Giai đoạn 1: Asset Pipeline & Đối chiếu ActionScript 3
- Chuẩn hóa pipeline import từ `original/bvn-3.5.zip` sang `imported/`.
- Xuất và phân tích 1 nhân vật mẫu (ví dụ `ichigo.swf`) + 1 map mẫu:
  - Trích xuất sprite, nested timeline, pivot/anchor, frame label, duration.
  - Đối chiếu mã AS3 để định nghĩa schema dữ liệu combat (state machine, hitbox, hurtbox, frame data, sát thương, knockback, mana/chakra, assist).
- Xây dựng công cụ đóng gói asset sang định dạng native (sprite atlas + clip metadata).

## Giai đoạn 2: Deterministic Combat Core
- Mở rộng `core` với:
  - Fixed-point / integer physics (vị trí, vận tốc, trọng lực, va chạm sàn/tường).
  - State machine nhân vật (Idle, Walk, Dash, Jump, Guard, Light/Heavy/Special/Ultimate attacks, Hitstun, Knockdown).
  - Hệ thống Hitbox / Hurtbox / Projectile và camera bounds.
  - Bộ test replay deterministic & state hashing.

## Giai đoạn 4A: Original Physics & Character State Machine (Hiện tại)
- [x] Port vật lý 60 Hz & animation 30 FPS từ `BaseGameSprite.as`, `FighterMain.as`, `FighterMcCtrler.as`, `GameLogic.as` và `main_mc.as`.
- [x] State machine nhân vật (`Idle`, `Walking`, `Dashing`, `JumpStartup`, `Ascending`, `Falling`, `Landing`), nhảy kép và thông số riêng cho `ichigo` / `ichigo_bankai`.
- [x] Tích hợp các `AnimationEvent` di chuyển & điều khiển timeline (`loop`, `idle`, `dash`, `dashStop`, `move`, `damping`, `isApplyG`).

## Giai đoạn 4B: Combat Core & Two-Fighter Sandbox (Hiện tại)
- [x] Đối chiếu `HitVO`, `FighterHitModel`, `FighterMcCtrler`, `GameMainLogicCtrler`, `ConfigVO`, `FighterKeyCtrl`.
- [x] Triển khai `MatchSimState` 2 đấu sĩ, collision `bdmn`/`*atm`, combo `砍1→砍2→砍3`, `跳砍`, `招1`/`招3`, guard/break-defense, hurt/hurt-fly, Bankai (`万解` `ichigo` → `ichigo_bankai`), round timer & KO.
- [x] Two-fighter sandbox kèm chế độ Training Dummy (`F4`) và versioned snapshot/restore (`MATCH_STATE_VERSION = 1`).

## Giai đoạn 4C: Projectiles, Bisha, Sub-timelines & Audio (Hoàn thành)
- [x] Port `fire` (`tzatm`/`bsatm` projectiles), `setHitTarget`, `setCross`, `setSteelBody`, `moveToTarget`, `bisha`/`super` freeze-frame, `摔1/2`, nested MovieClip sub-timelines và hệ thống âm thanh MP3 native kèm manifest/deduplication (`MATCH_STATE_VERSION = 2`).

## Giai đoạn 4D: Character Expansion, Stages & Assist System (Hoàn thành)
- [x] Port `ichigo_vizored`, `naruto`, `naruto_oneTail` cùng chuỗi biến hình `doWanKai` dữ liệu hóa và `CharacterRegistry` tự động khám phá + kiểm định chu trình.
- [x] Port `StageRegistry` (`desert`, `shuangji`), sàn nhiều tầng `FloorVO`, tụt tầng `S+K` (`doJumpDown`) và tách biệt camera presentation-only.
- [x] Port `AssistRegistry` (`kon`, `uryuu`), thanh `fzqi` và `AssistEntityState`, nâng cấp rollback snapshot `MATCH_STATE_VERSION = 3` kèm canonical asset fingerprint & incremental batch pipeline (`tools/build_pipeline.py`).

## Giai đoạn 4E: Native Game UI, Character Selection & Local Multiplayer (Hiện tại — Hoàn thành)
- [x] Trích xuất tài nguyên UI/SFX gốc từ `imported/modules/{9,12,15,17,22}.swf`, `font1.xml`, và `main.swf` (`tools/extract_ui_assets.py`).
- [x] Kiến trúc `AppState` Bevy `0.20.1` đầy đủ (`MainMenu`, `CharacterSelection`, `AssistSelection`, `StageSelection`, `MatchLoading`, `InMatch`, `Paused`, `RoundResult`, `MatchResult`, `Settings`), dọn tài nguyên qua `DespawnOnExit` & cleanup helpers.
- [x] `MatchConfig` serializable + validation + fingerprint, `SettingsConfig` (Graphics/Audio/Key Rebinding lưu XDG), Battle HUD gốc, Local Multiplayer Best-of-3, và Training Mode độc lập.

## Giai đoạn 5A: GGRS Rollback Netcode & Deterministic Synchronization (Hoàn thành)
- [x] Kiểm toán determinism (`MatchSimState::state_hash()` mở rộng cho `cancel_windows`, `hurt_fly_frame`, `active_skill_id`, `hit_target_*`).
- [x] Tích hợp `ggrs = "=0.13.0"` (`src/netcode/`): `NetInput` bitmask `u16` suy luận rising-edge an toàn rollback, `RollbackSnapshot` in-memory `Clone`, FNV-1a/SplitMix64 128-bit checksum.
- [x] `SyncTestSession` (`--synctest` / `--rollback-test` khoảng cách `2, 4, 6, 8`), `SimulatedNetworkHub` (Zero/Low/MediumJitter/HighLossReorder), audio/outcome/entity reconciliation, và `DesyncDiagnosticReport`.

## Giai đoạn 5B-1: Real UDP Transport & LAN Connection Foundation (Hoàn thành)
- [x] `LanUdpSocket` (`NonBlockingSocket<SocketAddr>` IPv4 non-blocking, framing `BVN5`, lọc `peer_addr` & `session_id`, giới hạn gói `2048` bytes).
- [x] Pre-session compatibility handshake (`LanHandshakeSpec`: protocol, build compat, `MATCH_STATE_VERSION = 3`, `MatchConfig`, `asset_fingerprint`, idempotency, timeout/reject).
- [x] `BvnLanGgrsConfig` + `LanP2pDriver` (`P2PSession`, `LanPlayerRole::Host`/`Guest`, `NetworkStats` RTT thật, headless CLI `--lan-host` / `--lan-join`, kiểm thử 3600 frames qua localhost UDP).
- [x] **Phase 5B-1.1**: Khắc phục lỗi đồng bộ `PredictionThreshold` & confirmed target frame hash qua 2 process độc lập (`tools/test_lan_dual_process.py`, `--diag-log`, `--lan-ref`).

## Giai đoạn 5B-2: Bevy LAN Gameplay Integration (Hoàn thành)
- [x] Tích hợp `LanP2pDriver` và `HostHandshakeMachine`/`GuestHandshakeMachine` non-blocking vào Bevy `AppState` (`LanConnecting`, `MatchLoading`, `InMatch`, `LanDisconnected`, `MatchResult`).
- [x] Graphical LAN CLI (`--lan-host --gui`, `--lan-join --gui`), local keyboard input ownership, `RollbackAudioReconciler`, `ConfirmedMatchOutcome`, `RollbackOverlayStats` (RTT thật), và vô hiệu hóa dev keys chỉnh sửa state trong LAN.
- [x] **Phase 5B-2.1**: `AssetRootResolver` (`src/asset_root.rs`) khắc phục tải asset khi chạy trực tiếp executable `./target/debug/bvn-native`.

## Giai đoạn 5B-3: Native LAN Multiplayer UI & Room System (Hoàn thành)
- [x] Mở khóa nút `Online Multiplayer` trên `MainMenu`, triển khai `MultiplayerMenu`, `HostRoom`, `JoinRoom`, `DiscoverRooms`, `RoomLobby` và `NetworkSettings`.
- [x] Giao thức UDP Room Lobby (`PKT_KIND_LOBBY = 0x03`): đồng bộ P1/P2 Character (bao gồm Random), Assist, Stage, Rules, Ready invalidation, Start Match handoff vào GGRS và mutual Rematch / Return to Room.
- [x] Khám phá phòng LAN UDP Broadcast non-blocking (`LanDiscoveryBeacon` / `LanDiscoveryListener`), lọc gói lỗi/khác phiên bản, tự hết hạn và lưu `NetworkSettingsConfig` theo XDG/Windows.

## Giai đoạn 5B-4: Physical LAN Testing, Cross-Platform Compatibility & Network Reliability (Hoàn thành phần mềm — chờ nghiệm thu 2 máy & Windows native)
- [x] Củng cố độ tin cậy LAN Lobby (`RemoteSeqWindow`, retry `ReadyState`/`GuestSelection`/`PostMatchResolution`, 2-step `StartMatchAck`, bounded GGRS buffer).
- [x] Chẩn đoán kết nối vật lý (`ConnectionDiagnostics`, ưu tiên card mạng Ethernet/Wi-Fi, xuất JSON/TXT cục bộ) & lớp trừu tượng vận chuyển chuẩn bị Phase 5C.
- [x] Ma trận kiểm thử suy giảm mạng (RTT 20..200ms, loss 0..10%, duplication, reorder, blackout, disconnect), soak test, và fuzzing gói lỗi.
- [x] Canonical 3600f replay fixture (`--export-replay-fixture` / `--verify-replay-fixture`), tương thích cross-platform & portable Linux bundle (`tools/package_linux_bundle.py`), kèm script/CI build Windows (`tools/build_windows.ps1`).
- [ ] Nghiệm thu thủ công trên 2 máy LAN vật lý thật (Kịch bản A/B/C/D) và build/verify trên Windows `x86_64` native.

## Giai đoạn 5C-1: Internet P2P Transport Foundation & Secure Peer Connection (Hoàn thành phần mềm — chờ Phase 5C-2 NAT/STUN & Internet thật)
- [x] Đánh giá & tích hợp `snow = "0.10.3"` (`Noise_XX_25519_ChaChaPoly_BLAKE2s` + `StatelessTransportState`) + `getrandom = "0.4"` thuần Rust.
- [x] `PeerConnectionDescriptor` (`BVN5C1:`), `PeerIdentityKeypair`, `InternetConnectionState`, `SecurePeerTransport` (AEAD + AAD + `ReplayNonceWindow`), và chuẩn bị interface `CandidateGatherer` / `IceAgentPrep`.
- [x] Tích hợp chung `LanLobbyRuntime` (`LobbyControlTransport`) & GGRS (`build_p2p_session_with_socket` / `BoxedGameplaySocket`) và developer CLI (`--internet-connection-info`, `--internet-host`, `--internet-join`, `--internet-transport-test`).

## Giai đoạn 5C-2: STUN, ICE Connectivity Establishment & NAT Traversal (Hoàn thành phần mềm — chờ nghiệm thu Internet thật 2 mạng & Windows)
- [x] Đánh giá & tích hợp `is = "0.12.1"` (Sans-IO RFC 8445 ICE) và `stun-types = "2.0.5"` (RFC 8489 STUN) thuần Rust, chi phí máy chủ 0 đồng.
- [x] `StunBindingGatherer` + `LocalTestStunServer` ([src/netcode/stun_client.rs](../src/netcode/stun_client.rs)), mở rộng `BVN5C2:` descriptor ([src/netcode/internet_peer.rs](../src/netcode/internet_peer.rs)) và `IcePeerCoordinator` ([src/netcode/ice_session.rs](../src/netcode/ice_session.rs)) bảo toàn cùng socket UDP tới `SecurePeerTransport` & `LanLobbyRuntime`.
- [x] Chẩn đoán `InternetIceDiagnostics`, developer CLI (`--internet-gather-candidates`, `--internet-ice-host`, `--internet-ice-join`, `--internet-ice-test`, `--stun-test-server`), và 3-process matrix `tools/test_internet_ice_dual_process.py`.
- [ ] Nghiệm thu giữa 2 mạng Internet thật (Residential NAT / CGNAT) và cross-OS Windows `x86_64`.

## Giai đoạn 5C-3: Manual Signaling, Connection Codes & Friend Invitation (Hoàn thành phần mềm — chờ nghiệm thu Internet thật 2 mạng & Windows)
- [x] Giao thức mã kết nối thủ công không máy chủ (`src/netcode/manual_signaling.rs`): `BVN-INVITE1:` / `BVN-REPLY1:`, RFC 4648 base64url nghiêm ngặt, TTL/generation/replay/tamper validation, không rò rỉ bí mật.
- [x] Kết nối trọn chuỗi single-socket non-blocking từ `ManualSignalingSession` -> `IcePeerCoordinator` -> `SecurePeerTransport` (`Noise_XX` + ChaChaPoly) -> `LanLobbyRuntime` (`PKT_KIND_LOBBY` mã hóa) -> `MatchLoading` keepalive -> GGRS `P2PSession`, vô hiệu hóa Rematch hạ cấp LAN trên `MatchResult`.
- [x] Giao diện `InternetP2pMenu` / `CreateInternetRoom` / `JoinInternetRoom`, mở khóa `INTERNET P2P — EXPERIMENTAL`, STUN opt-in trong `NetworkSettings`, clipboard explicit-only & file `.txt` fallback, cùng CLI `--internet-invite-host` / `--internet-invite-join` / `--internet-invite-test`.
- [ ] Nghiệm thu giữa 2 mạng Internet thật (Residential NAT / CGNAT) và cross-OS Windows `x86_64`.

## Giai đoạn 5C-4: Free Connection Fallback, Internet Reliability & Connection Recovery (Hoàn thành phần mềm — chờ nghiệm thu Internet thật 2 mạng & Windows)
- [x] Kiến trúc dự phòng 0 đồng (`src/netcode/connection_fallback.rs`): `DirectIce` -> `DirectLocalNetwork` -> `VirtualLan` (phát hiện thụ động qua `enumerate_local_ipv4_interfaces`, bắt buộc người dùng xác nhận và giữ nguyên `Noise_XX` E2EE), giữ `RelayOptional` ở trạng thái `"Relay fallback: not configured"`.
- [x] Khôi phục gián đoạn kết nối tạm thời (`TemporaryInterruption` vs `PeerApplicationExit` / `PermanentDisconnect`), tách biệt thời gian chờ nhập mã (`1800s`) khỏi ICE check (`12s`), và **Secure Internet Rematch** qua `ReclaimableGameplaySocket` / `ReclaimedInternetTransport`.
- [x] Giao diện `AppState::InternetFallback`, mở rộng `ConnectionDiagnosticsReport` (không lộ secret) + CLI `--internet-fallback-host` / `--internet-fallback-join` / `--internet-fallback-test`.
- [ ] Nghiệm thu giữa 2 mạng Internet thật (Scenario A–F), Wayland 2 cửa sổ thủ công, và cross-OS Windows `x86_64`.

## Giai đoạn 5C-5: Internet Multiplayer UI/UX Polish, Performance & End-to-End Acceptance (Hoàn thành phần mềm — bản Preview `0.1.0-phase5c5`, chờ nghiệm thu Internet thật / Physical LAN / Windows / Wayland thủ công)
- [x] Chuẩn hóa Visual Design System BVN 3.5 ([src/ui/theme.rs](../src/ui/theme.rs), [src/ui/components.rs](../src/ui/components.rs), [src/ui/navigation.rs](../src/ui/navigation.rs)), sửa lỗi `UiAssetsResource` khi chạy portable ngoài workspace, cô lập gõ phím (`UiTextFocus`), tránh chuột đứng yên ghi đè bàn phím (`hover_newly_entered`), và responsive `UiScale` (`800x600`..`2560x1440` + `Fullscreen`).
- [x] Tinh gọn UX `MainMenu`, `MultiplayerMenu` (nhóm LAN / Internet / Support), `CreateInternetRoom` / `JoinInternetRoom` (guided step bar + Advanced/Technical toggles + `normalize_connection_code_paste`), `InternetFallback` (phím điều hướng + ngôn ngữ thân thiện), `RoomLobby` (stage thumb, Ready pill, Network Quality), Battle HUD Network Quality Indicator, `MatchResult` (nhãn `Encrypted Internet Session Preserved`), và `Settings` hợp nhất.
- [x] Bảo trì NAT mapping qua STUN keepalive (`poll_wait_maintenance`, `NatMappingExpired`) cho phiên chờ >120s, kiểm chứng 3 trận `Noise_XX` liên tiếp (`Match 1 -> Secure Rematch -> Match 2 -> ReturnToRoom -> Match 3`) & test soak giải phóng entity/socket.
- [x] Bộ kiểm thử tự động `tests/phase5c5_ui_acceptance.rs`, Release `--perf-profile` trên Arch Linux RTX 3050 Vulkan, portable bundle `0.1.0-phase5c5`, cùng bộ tài liệu hướng dẫn người dùng & release preview.
- [ ] Nghiệm thu thủ công 2 cửa sổ Wayland, Physical LAN 2 máy thật, Real Internet 2 mạng khác nhau ([docs/REAL_INTERNET_ACCEPTANCE.md](../docs/REAL_INTERNET_ACCEPTANCE.md)), và Windows `x86_64` MSVC native.

## Giai đoạn 6: Mở rộng Roster, Audio & Đóng gói
- **Phase 6A-1 (Hoàn thành — Full Roster Audit & Parity Foundation)**:
  - [x] Kiểm toán toàn bộ `fighter.xml` (`79` entries: `65` playable + `3` random + `11` Mosou NPC), `assist.xml` (`40` entries: `37` playable + `3` random), `select.xml`/`salect.xml`/`mission.xml`/`mosou.xml`, cùng SWF chưa liên kết (`fighter/minato.swf`, `6` assist `fz/*.swf`) và `2` face PNG thừa.
  - [x] Lập đồ thị biến hình (`19` cạnh `doWanKai` DAG phi chu trình + `2` cạnh đảo stance `sasuke_susanoo <-> form_susanoo`), ma trận cơ chế `44` API trên `67` action forms (Tier 1..4), độ bao phủ animation/`clip_depth`/`*ckm`, và baseline parity 5 biến thể hiện có (`setSkill1/2`, `justHit`, `justHitToPlay`, `getTargetState`, `moveOnce`, `endAct`, `ichigo_vizored_half`/`naruto_fourTail`).
  - [x] Công cụ kiểm toán tự động `tools/audit_character_roster.py`, `tools/audit_character_mechanics.py`, `tools/audit_animation_coverage.py` + test (`tools/test_phase6a1.py`, `tests/phase6a1_roster_audit.rs`) và bộ 8 tài liệu kiến trúc/porting (`FULL_ROSTER_AUDIT.md`, `CHARACTER_MECHANICS_MATRIX.md`, `TRANSFORMATION_GRAPH.md`, `ANIMATION_COVERAGE.md`, `NATIVE_ENGINE_FEATURE_GAPS.md`, `CHARACTER_PARITY_BASELINE.md`, `CHARACTER_PORTING_ROADMAP.md`, `CHARACTER_CONVERSION_GUIDE.md`).
- **Phase 6A-2 (Hoàn thành — Data-Driven Pipeline, Core Combat Mechanics & Pilot `ikkaku`)**:
  - [x] Pipeline hướng dữ liệu đọc từ `generated/catalog/*.json` (`tools/extract_animations.py`, `tools/build_atlas.py`, `tools/build_pipeline.py` `6A-2.1`, atomic `.staging`, `--character`/`--tier`/`--dry-run`, zero timestamp variance) & gỡ giới hạn `5` nhân vật trong `MenuSelectionSession`.
  - [x] Triển khai cơ chế AS3 cốt lõi (`CancelWindows::{skill1, skill2}`, `slowDown` time dilation 1.5x / `20 FPS`, `endAct` xóa steel body & flag, `JustHitToPlay`, `MoveOnce`) và nâng cấp `MATCH_STATE_VERSION = 4` kèm `tests/fixtures/bvn_3600f_replay_fixture_v4.json` (giữ nguyên fixture v3 lịch sử).
  - [x] Port và xác minh pilot **`ikkaku`** (Tier 1, `tests/phase6a2_ikkaku.rs`, `tools/generate_character_test_cases.py`, `tools/verify_character_parity.py`, 3600f UDP hash `0x23c5f5f7f17672df`), cùng dry-run kiểm tra sẵn sàng Tier 2 (`naruto_fourTail`, `chad`, `deidara_old`, `killerbee`, `orochimaru`).
- **Phase 6A-3 (Hoàn thành — Tier 2 Character Batch Conversion & Transformation Expansion)**:
  - [x] Export FFDec (`chad`, `deidara_old`, `killerbee`, `orochimaru`) và convert toàn bộ **5** biến thể Tier 2 (`naruto_fourTail`, `chad`, `deidara_old`, `killerbee`, `orochimaru`), nâng tổng roster native lên **`11`** biến thể (`8` root/dual + `2` submenu + `1` legacy `_old`) kèm SHA-256 bit-identity và báo cáo parity (`0` unsupported events; giữ trung thực thiếu hụt dictionary `zzz1`/`snake` của `orochimaru.swf`).
  - [x] Khắc phục obfuscation `extract_animations.py`, `Bullet.as` visual-bounds projectile fallback, `AttackerSpawnParams` offset override, `MoveToTarget` wall-flip (`dx > 0`), `slowDown` cho projectiles/assists, `FighterMcCtrler::doAction` velocity reset, `pending_enter_frame0` ở `start_frame`, và `variant_id_hash` bất biến thứ tự nạp (`MATCH_STATE_VERSION = 5`, giữ nguyên `v3` & `v4`, khóa mới `bvn_3600f_replay_fixture_v5.json`).
  - [x] Tách kiến trúc chọn tướng theo `select.xml` (`RosterSelectRole` & `Random` filter), kiểm thử GGRS `SyncTestSession` toàn bộ ma trận đấu cặp Tier 2 (`dist=2,4,7`), 3600f UDP LAN & Encrypted `Noise_XX` Internet, Release `--perf-profile`, bản đóng gói portable `0.1.0-phase6a3`, và bộ tài liệu Phase 6A-3.
- **Phase 6A-4.1 (Hoàn thành — Advanced Combat Mechanics Foundation & Tier 3 Pilot Batch)**:
  - [x] Vá `pending_enter_frame0` loop/idle/cadence=1 ([src/animation/mod.rs](../src/animation/mod.rs)), thêm cảnh báo động empty SWF hitbox trên `CharacterSelection`, và lập đồ thị phụ thuộc toàn bộ `35` form Tier-3 ([tools/generate_tier3_plan.py](../tools/generate_tier3_plan.py)).
  - [x] Triển khai `setBishaAIR`, `justHit`, `getTargetState`, `targetInRange`, `HitVoOverride` cùng bộ trích xuất & đánh giá AST điều kiện AS3 có giới hạn độ sâu `16` (`27` Supported / `3` Partial / `15` Unsupported, `PIPELINE_VERSION = "6A-4.1"`, `MATCH_STATE_VERSION = 6`, giữ nguyên `v3`/`v4`/`v5` và khóa `bvn_3600f_replay_fixture_v6.json`).
  - [x] Convert và kiểm thử 5 pilot Tier-3 (`deidara`, `grimmjow`, `naruto_hermit`, `naruto_kurama`, `renji` -> `16` biến thể native), sửa hoán đổi `select.xml` `naruto_hermit`/`naruto_kurama`, kiểm chứng GGRS `dist = 2, 4, 6, 8` tới `3600f`, dual-process LAN & `Noise_XX`, `--perf-profile`, và portable bundle `0.1.0-phase6a4.1`.
- **Phase 6A-4.2 (Hoàn thành — Transformation Chains, Advanced Movement & Tier 3 Expansion)**:
  - [x] Export & convert trọn bộ **6 cặp `doWanKai` (`12` biến thể -> `28` biến thể native tổng cộng)**: `rukia`/`rukia_shikai`, `toushirou`/`toushirou_bankai`, `ogihci`/`ogihci_bankai`, `ulquiorra`/`ulquiorra_resurreccion`, `kenshin`/`kenshin_slash`, `sasuke`/`sasuke_mantra` (`11/19` cạnh `doWanKai` hoạt động native).
  - [x] Triển khai `MoveTargetParamVO`/`moveTarget` (`follow_anchors`, tạm ngưng/khôi phục gravity), `SetActionSlot` (loại bỏ raw `getAction()`), `DoWanKai` `initMc->idle` reset, `AttackerSpawnParams` `range_x/y` + `followTarget`, `*ckm` `check_rects` probe (`28` Supported / `3` Partial / `15` Unsupported), `ensure_loaded_closure` + closure fingerprinting, và nâng `MATCH_STATE_VERSION = 7` + `PIPELINE_VERSION = "6A-4.2"` (`v7` replay fixture `0x47f6f23849c5a55f`).
  - [x] Khắc phục tràn grid `CharacterSelection` bằng scrollable viewport `CharSelectScrollContainer` (`MouseWheel` + auto-scroll con trỏ) cho `31` thẻ, kiểm chứng Release `--perf-profile` 6 lần (`1.01 ms` catalog / `8.90 ms` lazy closure), 6 suite test Rust + dual-process 3600f LAN & `Noise_XX` + portable bundle `0.1.0-phase6a4.2` (`410M`).
- **Phase 6A-4.3 (Hoàn thành — Remaining Tier-3 Character Conversion, Hit-Probe System & Advanced Combat Completion)**:
  - [x] Khắc phục toàn bộ 4 điểm khác biệt baseline & tái kiểm toán `15` form Tier-3 cuối (`docs/PHASE6A_4_3_AUDIT.md`, `46` API tổng cộng = `29` Supported / `2` Partial / `15` Unsupported).
  - [x] Triển khai hệ thống probe `*ckm` `FrameCollision::check_rects` (`obito`, `obito_trueColors`), `FighterAttackerCtrler::setHitTarget` + `AttackerDef::check_rects_by_frame` (`pain::zh2/zh3`), nới điều kiện fighter `renderCheckTargetHit` (`!is_hurting() && != Dead`), `clear_move_target_for_fighter`, `getTargetSP().actionState`, gỡ rối obfuscation `{("x"):...}` / `"move_mc".moveTarget(null)`, mở rộng giới hạn page atlas (`<= 4096`), và sửa `select.xml` (`sasuke_susanoo_old`, `obito_trueColors`), nâng `MATCH_STATE_VERSION = 8` + `PIPELINE_VERSION = "6A-4.3"` (`v8` replay fixture `0x855fa986a962b0a8`).
  - [x] Export & convert trọn bộ **`15` form Tier-3 còn lại (`43` biến thể native, hoàn tất `35/35` Tier-3 & `13/19` cạnh `doWanKai`)**: `gin`, `kimimaro`, `konan`, `madara`, `neji`, `sakura`, `lee_domen`, `pain`, `pain_old`, `sasuke_susanoo_old`, `byakuya`, `ichigo_zero`, `uryuu`, `obito`, `obito_trueColors`, lập roadmap phụ thuộc Tier-4 (`generated/catalog/tier4_dependency_plan.json`), cùng portable bundle `0.1.0-phase6a4.3`.
- **Phase 6A-5.1 (Hoàn thành — Tier 4 Special Combat Foundation & Batch 1)**:
  - [x] Tái kiểm toán toàn bộ `25` form Tier-4 (`8` native = `naruto` + `7` Batch 1), chuẩn hóa phân chia Tier 4 thành `6A-5.1`–`6A-5.4` (giữ nguyên Phase 6B cho Full Maps & Assists) và vá triệt để khôi phục `MoveTarget` `is_apply_g` trên hurt/endAct/KO + bổ sung `estimate_snapshot_heap_bytes` (`src/netcode/session.rs`) + tối ưu `build_atlas.py`.
  - [x] Triển khai `setHurtAction` counter (`actionState = 16`), `setCatch1`/`setCatch2` + `allowCatch` (`hitType = 11`, `isBreakDef = true`), `addHpPercent`, `loseHp` + `ConditionExpr::FighterHpCmp` (`$fighter_ctrler.hp`), `loseEnergy`, `SetTargetApplyG` và `"万解W"`/`"万解S"`, đạt **`33` Supported / `2` Partial / `11` Unsupported (`46` APIs)**, nâng `MATCH_STATE_VERSION = 9`, `PIPELINE_VERSION = "6A-5.1"` và khóa `tests/fixtures/bvn_3600f_replay_fixture_v9.json` (`0xbcba4384925d5a7a`, giữ nguyên `v3..v8`).
  - [x] Export & convert **Batch 1 Tier-4 (`7` biến thể -> `50` biến thể native, `17/19` cạnh `doWanKai`)**: `aizen`, `byakuya_bankai`, `ichigo_vizored_half`, `itachi_old`, `kenpachi`, `lee`, `orihime`, kèm portable bundle `0.1.0-phase6a5.1`.
- **Phase 6A-5.2 (Hoàn thành — Advanced Attacker, Target Control & Special Movement Mechanics)**:
  - [x] Triển khai generic `getAttacker` (`HasAttacker`, `BindAttackerAlias`, `AttackerControl`), lifecycle attacker nâng cao (`SkillEntityState::{playing, allow_cross_x, allow_cross_bottom}`), `SetTargetVelocity`, `SetTargetDamping`, `HurtFly` (`22` + tách sàn `vy < 0`), `SetAllAct`, `SpeedUp`, `AddTargetQi`/`TransferTargetQiToSelf`, `DefineHitVo`, `MoveOnceScaledVar` (`yh`/`dist`/`loops`/`Loop_num`), `TargetIsInAir`, `FighterEnergyCmp`/`AddEnergy`, và trích xuất split-stack `setActionSlot` (`41` Supported / `2` Partial / `3` Unsupported = `46` APIs, `MATCH_STATE_VERSION = 10`, `PIPELINE_VERSION = "6A-5.2"`, khóa `bvn_3600f_replay_fixture_v10.json`, giữ nguyên `v3..v9`).
  - [x] Tối ưu `pack_sprites_shelf` (`aizen`: `82 -> 62` trang atlas) kèm đo VRAM RTX 3050 Vulkan, export & convert trọn bộ Batch 2 **`5` biến thể -> `55` biến thể native, hoàn tất `19/19` (100%) cạnh `doWanKai`**: `kakashi`, `kakashi_kamui`, `karin`, `uryuu_ginreigojiaku`, `yoruichi`, cùng vá `naruto::hurtFly` và portable bundle `0.1.0-phase6a5.2` (`723M`).
- **Phase 6A-5.3 (Hoàn thành — Internal Stance System, Energy Overload & Batch 3: `64 / 65` Playable Variants)**:
  - [x] Triển khai `getEnergy()`, `getEnergyOverload()` (`energy_overload` ngưỡng `30 * FP_SCALE`), `SwitchInternalStance` (`main_mc::gotoAndStop`), `InternalStanceDef` + `internal_stances.json`, `SetBeHitFlag`, `SetDefense`, `SetMove` (`CancelWindows::move_cancel`), AST predicates (`FighterIsInAir`, `FighterSpeedCmp`, `FighterBeHit`, `OwnerActionStateCmp`) và sửa obfuscation `addAttacker`, đạt **`45` Supported / `1` Partial (`addAttacker`) / `0` Unsupported (`46` APIs)**, nâng `MATCH_STATE_VERSION = 11`, `PIPELINE_VERSION = "6A-5.3"` và khóa `tests/fixtures/bvn_3600f_replay_fixture_v11.json` (`0x7163aa056e92f1e2`, giữ nguyên `v3..v10`).
  - [x] Export & convert trọn bộ **Batch 3 (`9` biến thể -> `64 / 65` playable variants, `22/25` Tier-4, `19/19` `doWanKai` + `2/2` internal stance edges)**: `soifon`, `starrk`, `temari`, `jiraiya`, `mayuri`, `juggo`, `itachi`, `gaara_old`, `sasuke_susanoo` (kèm internal stance `3` sprite `807`, giữ `minato` & standalone `form_susanoo` ngoài roster), kiểm chứng `213` Rust tests, `39` Python unit tests, UDP LAN/`Noise_XX` stance rollback, đo VRAM RTX 3050 (`1,432 MiB` peak) và portable bundle `0.1.0-phase6a5.3` (`807M`).
- **Phase 6A-5.4 & Phase 6A-6 (Hoàn thành — Gaara `sandMc` System, `65 / 65` Playable Roster & Full Verification)**:
  - [x] Triển khai `AnimationPlayerState::pending_stopped_entry` (`flyMode` + `"落"` `56` -> `sandMc#155`) và `SkillEntityState::{is_touch_floor, touch_floor_action}` (`setTouchFloor("floor")` cho `sbs`/`sbs2`), nâng `MATCH_STATE_VERSION = 12` (`bvn_3600f_replay_fixture_v12.json`, giữ nguyên `v3..v11`) & `PIPELINE_VERSION = "6A-5.4"`.
  - [x] Convert & verify **`gaara`** (`64 -> 65 / 65` playable entries, hoàn tất `gaara -> gaara_old`, `0` missing parity reports, `71/71` asset validation), giữ `minato.swf` & standalone `sasuke_susanoo::form_susanoo` ngoài roster, giữ minh bạch `Partial` `addAttacker`, đạt **`4.225 / 4.225`** matchups ở `300`/`1.800`/`3.600`f, `217/217` Rust tests, `6/6` Gaara Release `3600f` P2P/LAN/Fallback/Rematch, và portable preview `0.1.0-phase6a5.4`.
- **Phase 6B-1 (Hoàn thành phần mềm — Full Stage Conversion, Map Rendering, Collision Geometry & Stage Selection)**:
  - [x] Kiểm toán `map.xml` (`19` playable SWFs + `1` `random` selector -> `generated/catalog/stage_catalog.json`), export FFDec và convert trọn vẹn `17` sân thiếu -> **`19/19` sân native** (`2x --force` SHA-256 bit-identical, `19/19` stage parity reports, `validate_native_assets.py` `88/88 OK`).
  - [x] Lazy per-stage GPU atlas loading (`build_stage_render_registry_for_stage`), lọc debug layer `"floor"`, parallax `bg`/`front` & optical alpha fade `0.5`, phân trang `StageSelection` `4×2` (`800×600..2560×1440`) + đồng bộ `Random Stage` trên RoomLobby/Rematch, **`1.235/1.235` (`65 × 19`)** matrix PASS, `224/224` Rust tests, `34/34` dual-process + `8/8` Release `3600f` LAN/`Noise_XX`, portable preview `0.1.0-phase6b1` (`870M`/`160M`), và kế hoạch Phase 6B-2 (`generated/catalog/assist_dependency_plan.json`).
- **Phase 6B-2.1 (Hoàn thành phần mềm — Assist Foundation, Catalog-Driven Pipeline & Batch 1)** ([docs/PHASE6B_2_1_COMPLETION_REPORT.md](PHASE6B_2_1_COMPLETION_REPORT.md)):
  - [x] Bộ đọc bytecode AVM2 có giới hạn (`tools/assist_abc.py`), catalog `37` playable + `3` random + `6` unlinked, pipeline staging/promote nguyên tử, tái lập 2× SHA-256.
  - [x] `MATCH_STATE_VERSION = 13` (assist giữ phím, cho phép khi Defending, kết thúc ngầm `totalFrames-1`, `moveToTarget` setDirect, `slowDown`, `fzqi` giữ qua round), fixture V13.
  - [x] `14 / 37` assist native (`12` mới), ma trận `1820` fighter×assist×slot + `266` assist×stage PASS, SyncTest d=2/4/6/8, `6/6` LAN/Noise invite với assist batch 1, ReturnToRoom đổi assist.
- **Phase 6B-2.2a (Hoàn thành phần mềm — Timeline Transitions, Hit Memory, Healing & Defense Mechanics: `14 -> 24 / 37` Assists)** ([docs/PHASE6B_2_2A_COMPLETION_REPORT.md](PHASE6B_2_2A_COMPLETION_REPORT.md)):
  - [x] Bổ sung AVM2 `Trait_Const` (`tsunate.ADD_HP = 7.5`), trích xuất `labels` & `check_rects_by_frame`, triển khai tất định `gotoAndPlay`, `setHitTarget`, `setDirectToTarget`, `justHit` + `AssistEntityState::hit_records` (`GuardBroken` riêng biệt), `addHp` `hp_frac_fp`, `defenseUp` (`(100 - bonus).clamp(10, 100)`), nâng `MATCH_STATE_VERSION = 14`, khóa `bvn_3600f_replay_fixture_v14.json` (giữ `v3..v13`).
  - [x] Convert & kiểm thử **`10` assists Batch 2a -> `24 / 37` native** (`ichigo_hollow`, `yachiru`, `nemu`, `ikkaku`, `tsunate`, `tsuchikage`, `minato`, `kimimaro`, `sakura`, `shishio`), `3.120/3.120` F×A + `456/456` A×S, `247/247` Rust tests, `72/72` Python checks, `49/49` network runs (`0` desyncs), portable `0.1.0-phase6b2.2a` (`813M`/`95M`), và lập kế hoạch `6B-2.2b` ([docs/PHASE6B_2_2B_PLAN.md](PHASE6B_2_2B_PLAN.md)).
- **Phase 6B-2.2b & 6B-2.2c — Remaining 13 Assists** (Chưa bắt đầu — [docs/PHASE6B_2_2B_PLAN.md](PHASE6B_2_2B_PLAN.md)).
- **Phase 6C — Gameplay parity và UI**. Chờ đối chiếu hành vi và nghiệm thu giao diện, gồm menu chọn biến thể `moreFighter`.
- **Phase 6D — Tối ưu và đóng gói Windows/Linux**. Bản portable Linux `0.1.0-phase6b2.2a` đã chạy V14 replay, `--synctest`, `--internet-invite-test` và Wayland boot từ ngoài workspace; Windows còn chờ build và verify trực tiếp trên Windows.
- **Phase 6E — Nghiệm thu và phát hành**. Dùng `.venv/bin/python tools/validate_native_assets.py --check-completeness` để kiểm kê bundle và các vấn đề còn mở trong báo cáo kỹ năng. Kiểm thử tương tác, Windows, LAN trên hai máy vật lý và P2P qua hai mạng thực được nghiệm thu riêng.
