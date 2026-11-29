# Network Settings Guide (Phase 5B-3)

## Overview

`NetworkSettingsConfig` in [src/config/mod.rs](../src/config/mod.rs) persists user-configurable LAN & rollback netcode preferences inside `SettingsConfig` (`$XDG_CONFIG_HOME/bvn-native/settings.json` on Linux, `%APPDATA%\bvn-native\settings.json` on Windows), editable in `AppState::NetworkSettings` ([src/ui/multiplayer.rs](../src/ui/multiplayer.rs)).

---

## Persistent Fields & Defaults

| Setting | Field | Default | Range / Constraints |
|---|---|---|---|
| Default LAN Game Port | `default_lan_port` | `7000` | `1024..=65535`, must differ from `discovery_port` |
| Discovery Broadcast Port | `discovery_port` | `7070` | `1024..=65535`, must differ from `default_lan_port` |
| Default Input Delay | `input_delay` | `2` | `0..=6` frames (UI presets: `0`, `2`, `4`) |
| Max Prediction Window | `max_prediction_window` | `8` | `2..=12` frames (UI presets: `4`, `6`, `8`) |
| Connection Timeout | `connection_timeout_ms` | `10000` | `3000..=30000` ms |
| Rollback/Network Overlay | `show_network_overlay` | `true` | `bool` (`ON` / `OFF`) |

---

## Input Delay vs Network Ping (RTT)

- **Input Delay (frames)** holds local button inputs for `N` simulation ticks (`16.67 ms` per frame at 60 Hz) before applying them, giving remote packets time to arrive and reducing visual rollback jitter.
- **Ping / Round-Trip Time (RTT)** is the measured physical network round-trip latency reported by GGRS telemetry and lobby heartbeats.
- They are **not the same metric**: setting Input Delay to `0` does **not** eliminate physical latency; instead it lowers local response delay at the expense of larger rollbacks on high-latency links.

---

## Active Match Lock & Backward Compatibility

- Backward compatible deserialization via `#[serde(default)]` ensures pre-5B-3 `settings.json` files load cleanly with safe defaults.
- When `LanSessionRuntime` is active (`InMatch`), port and rollback tuning controls (`default_lan_port`, `discovery_port`, `input_delay`, `max_prediction_window`, `connection_timeout_ms`) are locked so netcode parameters cannot diverge mid-session.
