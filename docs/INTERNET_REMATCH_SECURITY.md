# Secure Internet Rematch Architecture — Phase 5C-4 -> Phase 5C-5

Implementation: [src/netcode/transport_abstraction.rs](../src/netcode/transport_abstraction.rs), [src/netcode/lobby.rs](../src/netcode/lobby.rs), [src/netcode/lan_gui.rs](../src/netcode/lan_gui.rs), [src/ui/multiplayer.rs](../src/ui/multiplayer.rs), [src/ui/menus.rs](../src/ui/menus.rs), [tests/phase5c5_ui_acceptance.rs](../tests/phase5c5_ui_acceptance.rs)

---

## 1. Preserving E2EE Across `InMatch -> MatchResult -> Rematch / ReturnToRoom`

In Phase 5C-4 & 5C-5, `SharedControlTransport` (`Arc<Mutex<Option<Box<dyn LobbyControlTransport>>>>`) + `ReclaimableGameplaySocket` decouple **gameplay session lifetime** from **cryptographic association lifetime**:

1. **Match Entry (`setup_lan_in_match`)**:
   - `wrap_reclaimable_control_transport(ctrl)` shares the authenticated `SecurePeerTransport` inside `LanSessionRuntime.shared_control` while `ggrs::P2PSession` holds `ReclaimableGameplaySocket`.
2. **Match End (`step_lan_fixed_simulation`)**:
   - When `confirmed_match_winner.is_some()`, the exact `SharedControlTransport` slot moves into `ReclaimedInternetTransport` before `LanSessionRuntime` (`P2PSession`) drops.
3. **Post-Match Consensus (`setup_internet_post_match_on_result`)**:
   - `setup_match_result` checks `take_reclaimed_transport(&slot)` and verifies `ctrl.is_ready_for_lobby()`.
   - If healthy & authenticated, `LanLobbyRuntime::resume_post_match_with_transport(...)` resumes `LobbyPhase::PostMatch` **over encrypted `BVNS` `PKT_KIND_LOBBY`**, displaying `"Encrypted Internet Session Preserved (Noise_XX + AEAD)"` (distinct from plaintext LAN votes) and unlocking mutual `REMATCH (NEEDS BOTH)` and `RETURN TO ROOM LOBBY`.
   - Mutual Rematch allocates a **fresh `session_id`**, increments `match_seed` (Host authoritative), resets `MatchSeriesState` deterministically, and starts a fresh `P2PSession` over the **exact same `Noise_XX` `StatelessTransportState`**.
   - Mutual `ReturnToRoom` returns both peers cleanly to `LobbyPhase::InLobby` (`host_ready = false`, `guest_ready = false`) to pick new characters, assists, stages, or rules before launching subsequent matches.

---

## 2. Cryptographic & Multi-Match Verification (`Phase 5C-5`)

- **Strict Monotonic Nonces**: `SecurePeerTransport.send_nonce` and `ReplayNonceWindow` are **never reset** on Rematch or Return-to-Room, guaranteeing strictly unique AEAD `(key, nonce)` pairs for every packet across all rematches.
- **3-Match Continuity Verified (`sec_3_consecutive_encrypted_internet_matches_via_rematch_and_return_to_room`)**:
  - Verified Match 1 (Initial Lobby Start) -> Reclaim -> Mutual `Rematch` -> Match 2 (fresh `session_id`) -> Reclaim -> Mutual `ReturnToRoom` -> Host stage edit & revision-synced Ready -> Match 3 (`session_id` distinct from Matches 1 & 2), confirming deterministic convergence (`0` desyncs) matching offline `SyncTestSession`.
- **Stale Session Rejection & No Plaintext Fallback**: Stale `old_session_id` packets are rejected after session transitions; if `ReclaimedInternetTransport` is missing or `!is_ready_for_lobby()`, `setup_match_result` refuses `LanUdpSocket::bind` and routes strictly to `INTERNET_RESULT_MENU_ITEMS` (`["INTERNET P2P MENU (NEW INVITE)", "MAIN MENU"]`).
