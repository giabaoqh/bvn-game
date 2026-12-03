# Internet Fallback & Recovery Verification — Phase 5C-4

Tests: [tests/phase5c4_fallback.rs](../tests/phase5c4_fallback.rs), [tools/test_internet_fallback.py](../tools/test_internet_fallback.py)

---

## 1. Automated Rust Integration Tests (`tests/phase5c4_fallback.rs`)

4 integration tests covering Section 14 requirements:
1. `fallback_detection_validation_consent_and_relay_boundaries`:
   - Virtual adapter enumeration (`tailscale0`, `wg0`), private/CGNAT IPv4 validation (`100.64.1.2:7200`, `10.8.0.2:7200`) & rejection (`0.0.0.0`, `:0`, multicast, unconsented loopback).
   - `RelayTransportConfig::disabled()` -> `"Relay fallback: not configured"`; unauthenticated/incomplete TURN configs refused.
   - `ConnectionFallbackManager` rejects unconfirmed fallback switching, enforces `no_virtual_adapter_guidance()` when no virtual adapter is present, disables external STUN on Virtual LAN fallback, and supports clean `Cancelled`.
2. `delayed_manual_exchange_over_120s_timeout_and_failure_isolation`:
   - Verifies Direct ICE timeout fails cleanly with `ManualSignalingError::DirectP2pUnavailable` and clears sockets.
   - Advances simulated clock by **+150 seconds (`> 120s`, `< 1800s` Invite TTL)** between Guest generating `BVN-REPLY1:` and Host importing it (`rearm_ice_checks_preserving_socket` + synchronized `SecurePeerTransport::poll_at`), verifying preserved sockets, duplicate Reply rejection (`AlreadyConsumed`), and clean ICE + `Noise_XX` completion (`0` real sleep!).
   - Verifies expiration past `1800s` cleans up socket/keys and bumps `next_generation()` (`2`).
3. `connection_recovery_adapter_loss_auth_failure_and_encrypted_rematch`:
   - Adapter removal `recv_datagram` error detection (`Network is unreachable` / `Cannot assign requested address`).
   - `Noise_XX` pinned public-key mismatch fails cleanly (`InternetConnectionState::Failed`).
   - Simulated `110ms` blackout -> `Interrupted` -> `Connected`, recording `interruption_count >= 1` & `recovery_duration_ms`, plus `INNER_DISCONNECT` distinguishing `PeerApplicationExit` cleanly.
   - End-to-end **Encrypted Internet Lobby -> Match 1 (`120f`) -> `take_reclaimed_transport` -> `resume_post_match_with_transport` -> Mutual `PostMatchChoice::Rematch` -> Match 2 (`120f`)**, matching Host/Guest/deterministic `run_synctest_scenario` hash cleanly without dropping `Noise_XX` or resetting AEAD nonces.
4. `fallback_ui_state_schedule_and_diagnostics_privacy_verification`:
   - Bevy ECS schedule check for `AppState::InternetFallback`, `ConnectionDiagnosticsReport` Section 13 fields (zero secrets/codes exported), and `AppState::MatchResult` non-downgrade check when reclaimed transport is unavailable.

---

## 2. Dual-Process Fallback Verification (`tools/test_internet_fallback.py`)

Measured on Arch Linux loopback (`LocalTestStunServer` / localhost socket simulation — marked **Simulated/Local Acceptance**; real WAN/Virtual LAN acceptance tracked in [REAL_INTERNET_ACCEPTANCE.md](REAL_INTERNET_ACCEPTANCE.md)):

- Unconfirmed fallback refusal after simulated Direct ICE failure: **PASS** (`Direct P2P connection unavailable.`, `Relay fallback: not configured`)
- Single-process `--internet-fallback-test --frames 300`: **PASS** (`gen=2 path=Secure Virtual LAN hash=0x485d19ec4d6df267 overhead=46B`)
- 2-process matrix (`5/5 PASS`, `0` desyncs, `28` total rollbacks, `46B` AEAD overhead, identical hashes vs `--lan-ref`):
  - `fb_d0_300f` (`Secure Virtual LAN`): `hash=0x7a695c1316674339`, `conf=(300,300)`, `rb=(17,11)`, `max_d=(1,1)`, `wall_ms=5931`
  - `fb_d2_300f` (`Secure Virtual LAN`): `hash=0x485d19ec4d6df267`, `conf=(301,301)`, `rb=(0,0)`, `wall_ms=5913`
  - `fb_d4_300f` (`Direct Local Network`): `hash=0xe1c1663ca2241d13`, `conf=(303,303)`, `rb=(0,0)`, `wall_ms=5919`
  - `fb_d2_1800f` (`Secure Virtual LAN`): `hash=0x680ec06f177c463f`, `conf=(1801,1801)`, `rb=(0,0)`, `wall_ms=30938`
  - `fb_d2_3600f` (`Secure Virtual LAN`): `hash=0x8e842e1ec91d4f58`, `conf=(3601,3601)`, `rb=(0,0)`, `wall_ms=60913`
