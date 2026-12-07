# BVN Native Online — Performance Profiling Report (Phase 5C-5)

All measurements below were collected directly from the **Release build** (`cargo build --release --locked`, `target/release/bvn-native`, `159M`) on **Arch Linux (`7.3.6-zen1-2-zen`) / 11th Gen Intel Core i5-11400H / NVIDIA GeForce RTX 3050 Laptop GPU (`NVIDIA 620.73.04`, Vulkan) / Niri + Wayland (`15.4 GiB RAM`)** using `--perf-profile`.

---

## 1. Benchmark Conditions & Methodology

- **Asset & Registry Benchmark**: Measured wall-clock startup discovery & loading of all manifests and character/assist/stage/UI/audio metadata (`run_startup_catalog_discovery_at`, `CharacterRegistry::load_default`, `AssistRegistry::load_default`, `StageRegistry::load_default`, `AudioManifest::load_or_default`).
- **Headless Bevy UI ECS Soak**: Ran `16` distinct UI states x `5` full navigation cycles x `4` ticks (`320` schedule ticks total) using `MinimalPlugins + StatesPlugin + AssetPlugin + InputPlugin` and real production `setup_*` / `update_*` UI systems.
- **60 Hz Deterministic Simulation & GGRS Rollback**: Stepped `MatchSimState::step_with_assists` for `3600` canonical frames (`60s` simulated combat time), plus GGRS `SyncTestSession` (`check_distance = 2`) over `1200` frames with full snapshot/restore rollback on every tick.
- **3-Match Encrypted Internet P2P Soak**: Real OS UDP loopback sockets running `ManualSignalingSession` (ICE) + `SecurePeerTransport` (`Noise_XX_25519_ChaChaPoly_BLAKE2s`) + `LanLobbyRuntime` (`PKT_KIND_LOBBY`) across **Match 1 (`300f`) -> Secure Rematch -> Match 2 (`300f`) -> Return to Room Lobby -> Match 3 (`300f`)** on a single preserved encrypted session.
- **OS Memory & File Descriptors**: Sampled Linux `/proc/self/status` (`VmRSS`) and `/proc/self/fd` count directly.

---

## 2. Measured Release Metrics (`--perf-profile`)

| Category | Metric | Measured Result |
| --- | --- | --- |
| **Asset Load** | Startup discovery + registries + manifests | **44.28 ms** (`5` char variants, `2` assists, `2` stages, `21` UI PNGs, `147` audio cues) |
| **UI ECS Soak (`320` ticks / `16` states)** | Median tick time | **95 us** (`0.095 ms`) |
| | p95 tick time | **1186 us** (`1.186 ms`) |
| | Max tick time (initial screen spawn) | **3945 us** (`3.945 ms`) |
| | Active entity count (`baseline -> peak -> end`) | **101 -> 166 -> 102** (steady across cycles, zero UI node leak) |
| **60 Hz Simulation (`3600f`)** | Full 3600f canonical fixture generation + verification | **20.6 ms** (`0x79deff82a8ca4aa5` / `0x9f40c413ad7166813301e5382cab366e`) |
| | Single-frame `step_with_assists` median / p95 / max | **0 us / 0 us / 8 us** (sub-microsecond median) |
| **GGRS Rollback (`SyncTest dist=2`)** | 1200 frames rollback + resimulation total | **8.95 ms** (~`7.46 us/frame` mean) |
| **Encrypted P2P 3-Match Soak** | ICE + `Noise_XX` connection time | **255.68 ms** |
| | Match 1 / Match 2 / Match 3 durations (`300f` @ 60 Hz) | **5070.11 ms / 5069.51 ms / 5069.04 ms** |
| | Match hashes / Desync count | **0xfe727f7d09748d9b** x3 / **0 desyncs** |
| **Process Memory & FDs** | `VmRSS` (`start -> after assets -> end of 3-match soak`) | **36,328 KiB -> 42,352 KiB -> 80,440 KiB** (~78.6 MiB RSS peak) |
| | Open file descriptors (`start -> end`) | **12 -> 12** (zero leaked sockets/files) |

---

## 3. Windowed GPU & Wayland Startup Check

Launching `./target/release/bvn-native` directly under `XDG_CURRENT_DESKTOP=niri` (`WAYLAND_DISPLAY=wayland-1`) initialized `wgpu` on **NVIDIA GeForce RTX 3050 Laptop GPU** (`driver: NVIDIA 620.73.04`, `backend: Vulkan`, GPU preprocessing supported) and created `"BVN Native Online"` cleanly with zero warnings/panics in the render backend. (Live 2-player interactive Wayland pointer/clipboard testing remains pending manual user verification.)

---

## 5. Phase 6A-4.2 & 6A-4.3 Controlled Multi-Run Updates (`28 -> 43` Native Variants)

- Phase 6A-4.2 (`28` variants): `catalog_discovery_ms = 1.01 ms`, `metadata_only_ms = 0.47 ms`, `lazy_closure_2_chars_ms = 8.90 ms`, `eager_load_all_chars_ms = 60.16 ms`, `sim_3600f_ns_avg = 578 ns`, `fds = 4 -> 4`.
- Phase 6A-4.3 (`43` variants): `catalog_discovery_ms = 1.16 ms` (`p95 = 1.73 ms`), `metadata_only_ms = 0.71 ms` (`p95 = 1.08 ms`), `lazy_closure_2_chars_ms = 8.35 ms` (`p95 = 8.97 ms`), `eager_load_all_chars_ms = 90.16 ms`, `sim_3600f_ns_avg = 617 ns`, `ui_ecs_headless_soak = 83 us` median (`101 -> 283 -> 102` entities), `encrypted_p2p_3match_soak = 0` desyncs (`0x27bc00e4177c0aae`), multi-cycle RSS plateau `109,784 -> 110,340 -> 111,308 KiB` (`fds = 21 -> 21 -> 21`). See [RELEASE_PERFORMANCE_OPTIMIZATION.md](./RELEASE_PERFORMANCE_OPTIMIZATION.md).

## 4. Reproduce Locally

```sh
cargo build --release --locked -j 1
./target/release/bvn-native --perf-profile --out /tmp/bvn_perf_profile_5c5.json
```
