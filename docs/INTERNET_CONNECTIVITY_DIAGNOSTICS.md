# Internet Connectivity Diagnostics — Phase 5C-2

Implementation: [src/netcode/net_diag.rs](../src/netcode/net_diag.rs), [src/netcode/internet_cli.rs](../src/netcode/internet_cli.rs)

---

## 1. `InternetIceDiagnostics` Report Schema

`ConnectionDiagnosticsReport` embeds an optional `internet_ice: Option<InternetIceDiagnostics>` section when reporting an ICE / Internet P2P session and renders it in both `--diag-out` JSON and human-readable TXT exports (and UI diagnostics summaries):

| Field | Meaning |
|---|---|
| `gathering_state` | `Idle`, `Gathering`, `Completed`, `TimedOut`, `Cancelled`, `Failed` |
| `stun_status` | Configured/resolved STUN server status (`No STUN`, server response state) |
| `candidate_types` | Discovered candidate categories (`Host`, `ServerReflexive`, etc.) |
| `pair_check_status` | Active ICE connection check status (`Checking`, `Connected`, `Completed`, `Disconnected`) |
| `ice_role` | `Controlling` or `Controlled` |
| `selected_transport_path` | `DirectUdpIpv4` or `IceHolePunched` |
| `connection_establishment_ms` | Measured STUN + ICE + Noise connection setup latency (ms) |
| `direct_connection_available` | Boolean indicating direct P2P reachability |
| `noise_auth_status` | Mutual `Noise_XX` authentication result |
| `stun_rtt_ms` | Measured RTT to responding STUN server (ms) |
| `packet_loss_pct_x100` | Observed packet loss telemetry when available |
| `prediction_stalls` | Count of `PredictionThreshold` pauses during match |

---

## 2. Redaction Guarantee

- Diagnostics NEVER include Noise static private keys, Noise transport cipher keys, ephemeral X25519 keys, `ice_ufrag`, or `ice_pwd` (verified automatically by `section18_ice_security_bounds_and_diagnostics_redaction`).
