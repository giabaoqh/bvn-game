# BVN Native Online — Multiplayer Preview Release Notes (`0.1.0-phase5c5`)

**Release Tag**: `0.1.0-phase5c5` (Native Rust + Bevy `0.20.1` Multiplayer Preview)
**Architecture**: Deterministic `60 Hz` Q24.8 fixed-point simulation (`MATCH_STATE_VERSION = 3`, `30 FPS` animation/collision) + GGRS `0.13.0` rollback netcode + zero-server-cost LAN & encrypted Internet P2P (`Noise_XX_25519_ChaChaPoly_BLAKE2s`, `is 0.12.1` ICE, `stun-types 2.0.5` STUN).

---

## 1. Included Playable Scope (Honest Scope Disclosure)

- **Fighters (`5` variants)**: `ichigo`, `ichigo_bankai`, `ichigo_vizored`, `naruto`, `naruto_oneTail`
- **Assists (`2`)**: `kon`, `uryuu`
- **Stages (`2` full geometry bundles)**: `desert`, `shuangji` (multi-tier `FloorVO` collision)
- **Game Modes**:
  - **Local Multiplayer (2P VS Best-of-3)**
  - **Training Mode** (Dummy, auto-recover, hitbox/frame debug toggles)
  - **LAN Multiplayer** (Host/Join/Discover UDP broadcast, shared Room Lobby, Rematch & Return to Room Lobby)
  - **Internet P2P — Experimental** (Zero-server-cost Invite/Reply manual signaling, optional user-consented STUN, `Noise_XX` + ChaChaPoly E2EE, STUN NAT keepalive maintenance, Secure Rematch & Return to Room Lobby, explicit `InternetFallback` with Virtual LAN / Adapter switch; TURN relay remains `"Relay fallback: not configured"`).

---

## 2. Highlights New in `0.1.0-phase5c5`

- **Unified BVN Visual Design System & Responsive Layout**: Consistent BVN color tokens (`src/ui/theme.rs`), shared card/step-bar/header/footer components (`src/ui/components.rs`), responsive `UiScale` anchored at `800×600` (clamped `[0.85, 2.2]`) supporting `800x600`, `1024x768`, `1280x720`, `1366x768`, `1600x900`, `1920x1080`, `2560x1440`, `BorderlessFullscreen`, and `Fullscreen`.
- **Smooth Keyboard + Mouse UX**: Stationary mouse hover no longer overrides `W/S`/`Up/Down` selection; active text fields lock global audio/debug hotkeys via `UiTextFocus`; Internet screens separate everyday Invite/Reply controls from collapsible Advanced Settings & Technical Details; `InternetFallback` supports full keyboard navigation and clear plain-language messaging.
- **Portable Asset Loading Fix**: `UiAssetsResource::load_from_catalog_at(..., Some(&asset_root))` ensures UI/portrait/stage textures resolve from the bundle's `AssetRoot` even when launched from outside the bundle directory.
- **Long Manual Wait NAT Keepalive Maintenance**: Periodic STUN keepalive probes monitor NAT bindings during >120s manual Invite/Reply exchanges and fail fast (`NatMappingExpired`) if a router rebinds ports.
- **Lobby & HUD Connection Quality Indicator**: Live `NetworkQualityTier` (`[||||]` / `EXCELLENT`..`POOR`), measured RTT (`ms`), transport path (`LAN UDP` / `Direct P2P` / `Secure Virtual LAN`), and fixed Input Delay (`frames`).

---

## 3. Packaging & Cross-Platform Status

- **Arch Linux x86_64 Portable Preview**:
  ```sh
  .venv/bin/python tools/package_linux_bundle.py --out dist/bvn-native-linux-x86_64
  ```
  - Staged bundle (`284M` total with local generated/imported/referenced audio assets, `0.1.0-phase5c5`) runs cleanly outside workspace and bundle directories without Rust, Python, or FFDec installed.
- **Windows x86_64 MSVC**:
  - Build script [tools/build_windows.ps1](../tools/build_windows.ps1) and CI workflow [.github/workflows/build_cross_platform.yml](../.github/workflows/build_cross_platform.yml) updated to `0.1.0-phase5c5` (**Pending native Windows x86_64 build & hardware verification**).
- **Pending Acceptances**:
  - Manual 2-window interactive GUI test on Wayland/Niri
  - Physical 2-PC LAN acceptance
  - Real 2-network Internet P2P acceptance ([REAL_INTERNET_ACCEPTANCE.md](file:///home/giabaoqh/Projects/bvn-native/docs/REAL_INTERNET_ACCEPTANCE.md))
  - Native Windows `x86_64` MSVC build & replay fixture verification
