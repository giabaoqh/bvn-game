# BVN Native Online — UI Acceptance Testing

## 1. Automated End-to-End Bevy UI Acceptance (`tests/phase5c5_ui_acceptance.rs`)

All automated UI/UX, portability, security, NAT keepalive, and lifecycle checks run headlessly against real Bevy ECS schedules (`MinimalPlugins` + `StatesPlugin` + `AssetPlugin` + `InputPlugin` + `init_asset::<Image>()`) and real loopback OS UDP sockets:

| Test Case | Verified Scope |
| --- | --- |
| `end_to_end_ui_acceptance_flows_a_to_o_and_portability` | Flows A–O (`MainMenu` order/arrow/no stale badge -> `LocalMultiplayer` -> `CharacterSelection`/`AssistSelection`/`StageSelection` -> `MatchLoading`, `Training Mode`, `MultiplayerMenu` grouped entries, `CreateInternetRoom`, `JoinInternetRoom`, `UiTextFocus` isolation, `InternetFallback` keyboard nav, `RoomLobby` stage thumbnail / Ready pills / Network Quality badge, `MatchResult` non-downgrade warning & preserved `Noise_XX` vote label, `Settings` Fullscreen + 7 `RESOLUTION_PRESETS` round-trip, `compute_responsive_ui_scale` across `800x600`..`2560x1440`, out-of-CWD `UiAssetsResource::load_from_catalog_at`) |
| `sec_3_consecutive_encrypted_internet_matches_via_rematch_and_return_to_room` | Full Invite/Reply -> ICE -> `Noise_XX` -> Match 1 (`120f`) -> encrypted transport reclaim -> mutual `Rematch` -> Match 2 (`120f`, fresh `session_id`) -> reclaim -> mutual `ReturnToRoom` -> Host stage change -> revision-synced `Ready` -> Match 3 (`120f`) + offline `synctest` determinism check |
| `long_manual_exchange_nat_keepalive_maintenance_and_expiry_detection` | `LocalTestStunServer` NAT mapping + `normalize_connection_code_paste` (CRLF wrapping) + `140s` manual wait with periodic STUN keepalives (`"Verified Active (STUN Keepalive)"`) + simulated NAT port rebind triggering `ManualSignalingError::NatMappingExpired` without mutating exported Invite data |
| `resource_lifecycle_and_soak_cleanup` | 10-cycle soak across `MultiplayerMenu`, invalid `HostRoom` port validation, `DiscoverRooms` UDP bind/cleanup, `CreateInternetRoom`, `InternetFallback`, `LanDisconnected`, and `MainMenu`: verifies steady `Node` and active entity counts, OS UDP socket immediate release after `cancel()`/`drop()`, and `cleanup_manual_signaling_files()` |

Run independently:
```sh
cargo test --test phase5c5_ui_acceptance -j 1
```

---

## 2. Manual Wayland / Niri 2-Window Interactive GUI Checklist

> **Status: Pending Manual Interactive 2-Window Acceptance**
> Automated tests verify headless ECS schedules, loopback UDP, keyboard focus, and window scaling formulas. Two-window interactive mouse/clipboard/Wayland testing by the user remains pending:

1. **Window Scaling & Layout**: Open `Settings` on Arch Linux + Niri and switch across `Windowed 800x600`, `1280x720`, `1920x1080`, `BorderlessFullscreen`, and `Fullscreen`. Confirm zero clipped cards or unreadable text (`UiScale` baseline `800x600`).
2. **2-Window LAN Flow (`./bvn-native` x2)**:
   - Window A: `Online Multiplayer -> Host LAN Room -> Start Room`.
   - Window B: `Discover LAN Rooms` -> click Window A's room -> confirm Stage thumbnail + P1/P2 selection + Ready pill updates.
   - Start match -> verify HUD top-center Network Quality badge -> finish Best-of-3 -> verify mutual `REMATCH` and `RETURN TO ROOM LOBBY`.
3. **2-Window Internet P2P Manual Flow (`./bvn-native` x2)**:
   - Window A: `Create Internet Room` -> toggle STUN consent if testing external NAT -> `Create Invite` -> `Copy Invite`.
   - Window B: `Join Internet Room` -> `Paste Invite` -> `Generate Reply` -> `Copy Reply`.
   - Window A: `Paste Reply` -> `Connect` -> verify transition to `RoomLobby` with `Direct P2P` / `Noise_XX` badge -> finish match -> verify `"Encrypted Internet Session Preserved (Noise_XX + AEAD)"` on `MatchResult`.
4. **Input Focus Isolation**: Click inside `Room Name` / `STUN Server` / `Reply` field and type characters including `m`, `-`, `=`, `[`, `]`. Verify audio mute/volume/preview hotkeys do not trigger while typing.
