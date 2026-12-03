# Internet Connection Recovery & Failure Handling — Phase 5C-4

Implementation: [src/netcode/connection_fallback.rs](../src/netcode/connection_fallback.rs), [src/netcode/internet_transport.rs](../src/netcode/internet_transport.rs), [src/netcode/lan_gui.rs](../src/netcode/lan_gui.rs)

---

## 1. Failure Classification (`ConnectionFailureCategory`)

| Category | Trigger | Recovery / UI Behavior |
|---|---|---|
| `TemporaryInterruption` | Silence `>= interrupt_after` (`1200ms`) while `< connection_timeout` (`5000ms`–`8000ms`) | Keep encrypted `SecurePeerTransport`, increment `interruption_count`, send `INNER_KEEPALIVE` probes, measure `recovery_duration_ms` once traffic resumes |
| `PeerApplicationExit` | Peer sends authenticated encrypted `INNER_DISCONNECT` notice | Set `peer_graceful_exit = true`, drop GGRS session & `SharedControlTransport`, wipe keys cleanly, report peer exit in `LanDisconnected` |
| `PermanentDisconnect` | Silence exceeds `connection_timeout` or socket fatal error | Drop transport & wipe Noise keys, populate `LanDisconnectReason` + diagnostics without fake reconnect |
| `ExpiredInvitation` | Passed `DEFAULT_INVITE_TTL_SECS` (`1800s`) pre-connection | Close signaling socket & keys, require fresh Invite with bumped `connection_generation` |
| `AuthenticationFailure` | `Noise_XX` key pin mismatch, AEAD tamper, replay rejection, wrong `offer_id`/`connection_id` | Fail fast & drop socket/keys |
| `IcePathUnavailable` | ICE timeout (`12s` active checks) or STUN failure | Transition cleanly to `AppState::InternetFallback` (`Direct P2p connection unavailable.`) |

---

## 2. Deterministic Rules During Temporary Interruption

While `driver.network_interrupted == true`:
- `LanP2pDriver` continues polling network packets and `SecurePeerTransport` keepalives + `IceAgent` consent maintenance.
- GGRS prediction horizon (`max_prediction_window`, default `8`) prevents advancement past confirmed limits (`PredictionThreshold` / `WaitRecommendation`).
- **No synthetic simulation tick advances**, **no valid local inputs are discarded**, and **no unbounded catch-up loop** runs upon recovery.
- BVN Native Online does **not** claim seamless mid-match socket migration or unconfirmed snapshot injection if the Noise session breaks permanently; an unrecoverable disconnect always halts the match safely and requires a clean new session.
