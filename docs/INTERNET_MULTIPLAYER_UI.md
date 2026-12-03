# Experimental Internet P2P UI — Phase 5C-3 -> Phase 5C-5

Implementation: [src/app_state.rs](../src/app_state.rs), [src/ui/internet.rs](../src/ui/internet.rs), [src/ui/multiplayer.rs](../src/ui/multiplayer.rs), [src/ui/theme.rs](../src/ui/theme.rs), [src/ui/navigation.rs](../src/ui/navigation.rs), [src/config/mod.rs](../src/config/mod.rs)

---

## 1. Entry Point, Grouping & Responsive Screen Map

In `AppState::MultiplayerMenu`, items are grouped cleanly into **LAN MULTIPLAYER**, **INTERNET MULTIPLAYER** (`Create Internet Room`, `Join Internet Room`, `Internet Options`), and **SUPPORT** (`Network Settings`, `Connection Diagnostics`), fitting `800×600` baselines cleanly and scaling dynamically via `update_responsive_ui_scale`.

1. `AppState::InternetP2pMenu`
   - Choose **CREATE INTERNET ROOM (HOST)** -> `CreateInternetRoom`, **JOIN WITH INVITE CODE (GUEST)** -> `JoinInternetRoom`, **NETWORK SETTINGS (STUN OPT-IN)** -> `NetworkSettings`, **CONNECTION DIAGNOSTICS**, or **BACK**.
   - Explains zero server cost, manual Invite/Reply exchange, and explicit STUN privacy disclosure.
2. `AppState::CreateInternetRoom` (`Host` flow)
   - Uses a guided multi-step bar (`Step 1: Invite` -> `Step 2: Paste Reply` -> `Step 3: Connect`) and separates everyday actions from collapsible **Advanced Settings** (Bind Mode, STUN Opt-In, TTL) and **Technical Details** (endpoints, NAT keepalive status, fingerprint).
   - **Generate Invite Code**: drives `ManualSignalingResource` non-blockingly while maintaining STUN NAT keepalives during long waits.
   - **Masked Code Preview Toggle**, **Copy Invite**, **Save Invite (.txt)**, **Paste Reply** (`normalize_connection_code_paste`), **Clear Input**, and **Reset Invite**.
   - Text editing activates `UiTextFocus.active = true`, blocking global `M` / `-` / `=` / `[` / `]` hotkeys while typing.
   - Stationary mouse hover never overrides `W/S` / `Up/Down` keyboard navigation (`hover_newly_entered`).
3. `AppState::JoinInternetRoom` (`Guest` flow)
   - Guided steps (`Step 1: Paste Invite` -> `Step 2: Generate Reply` -> `Step 3: Connect`) with collapsible Advanced & Technical sections, **Clear Input**, explicit Clipboard/File buttons, and non-blocking `Waiting` + keepalive polling.

---

## 2. Shared Lobby, HUD Quality & Network Settings Updates

- `AppState::RoomLobby`: Displays Stage preview thumbnail (`LobbyStageThumbImg`), Ready pill badges (`LobbyReadyPill`), real measured `LobbyNetQualityText` (`NetworkQualityTier`), and encrypted transport indicator (`Direct P2P (Noise_XX)` / `Secure Virtual LAN`).
- `InMatch` HUD: Displays compact top-center `HudNetQualityBox` with live `NetworkQualityTier` bars, measured RTT `ms`, path, and fixed `Input Delay (frames)`.
- `AppState::MatchResult`: Clearly distinguishes `"Encrypted Internet Session Preserved (Noise_XX + AEAD)"` from `"LAN Votes"`.
- `AppState::NetworkSettings` & Unified `Settings`: `Settings` (`TOTAL_SETTINGS_ROWS = 35`) also exposes shortcuts to `Network Settings` and `Connection Diagnostics`, plus `WindowDisplayMode::Fullscreen` and 7 `RESOLUTION_PRESETS` (`800x600`..`2560x1440`).

---

## 3. Fallback UI (`AppState::InternetFallback` — Phase 5C-4 -> 5C-5)

- Presents clear plain-language guidance: `"Unable to establish a direct connection."`, failure reason, **Network Ping (RTT)** vs **Input Delay (frames)**, `Relay fallback: not configured`, and full `W/S` / `Up/Down` / `Enter` / `Esc` keyboard navigation (`fallback_menu_index` + hover deconfliction).

## 4. Clipboard, File Cleanup & Logging Safety

- Clipboard read (`read_clipboard_text`) NEVER runs automatically on frame ticks or screen focus; it only triggers on explicit user Paste action.
- Temporary manual code files (`internet_invite_code.txt`, `internet_reply_code.txt`) are overwritten & unlinked automatically via `cleanup_manual_signaling_files()` once connected, cancelled, or reset.
- Raw `BVN-INVITE1:` / `BVN-REPLY1:` strings are never printed to stdout/stderr or saved into `ConnectionDiagnosticsReport` JSON/TXT exports.
