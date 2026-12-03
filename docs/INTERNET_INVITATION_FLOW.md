# Internet Invitation Flow (End-to-End) — Phase 5C-3 -> Phase 5C-5

Implementation: [src/netcode/manual_signaling.rs](../src/netcode/manual_signaling.rs), [src/netcode/stun_client.rs](../src/netcode/stun_client.rs), [src/netcode/ice_session.rs](../src/netcode/ice_session.rs), [src/netcode/lan_gui.rs](../src/netcode/lan_gui.rs), [src/netcode/lobby.rs](../src/netcode/lobby.rs), [src/ui/internet.rs](../src/ui/internet.rs), [src/ui/menus.rs](../src/ui/menus.rs)

---

## 1. Host -> Guest -> Host -> Lobby -> GGRS Match Pipeline

```text
Host (Player 1)                                          Guest (Player 2)
---------------                                          ----------------
1. CreateInternetRoom -> start_host_invite()
   - Optional STUN (requires user consent in Settings)
   - Binds UDP socket + Noise keypair + IceCreds
   - Produces BVN-INVITE1:<base64url>
   - Periodic STUN NAT keepalive monitors srflx mapping
          |
          +---- Copy/Paste or .txt file out-of-band ----> 2. JoinInternetRoom -> accept_invite_and_generate_reply()
                                                             - normalize_connection_code_paste (strips chat/terminal CR/LF)
                                                             - Validates prefix/version/TTL/compat/signature shape
                                                             - Gathers Guest candidates on single UDP socket
                                                             - Extends exchange wait (1800s) w/ NAT keepalive monitoring
                                                             - Produces BVN-REPLY1:<base64url>
          |<--- Copy/Paste or .txt file out-of-band --------+
          v
3. Host imports BVN-REPLY1: -> accept_reply()
   - Checks connection_id, generation, role=Guest, IceCreds
   - Both sides run ICE connectivity checks (is::IceAgent, 12s check window)
   - Both nominate SelectedTransportPath (HostLocal or IceHolePunched)
   - Handoff exact socket -> SecurePeerTransport (Noise_XX mutual pubkey pin)
   - Handoff -> LanLobbyRuntime::host_new_with_transport / guest_connecting_with_transport
   - Both enter AppState::RoomLobby (encrypted PKT_KIND_LOBBY over BVNS)
          |
          v
4. Character / Assist / Stage / Rules Sync + Ready + StartMatchAck
   - AppState::MatchLoading polls encrypted keepalive (poll_lan_loading_keepalive)
   - take_reclaimable_gameplay_socket() -> build_p2p_session_with_socket
   - AppState::InMatch runs 60 Hz deterministic GGRS rollback over BVNS AEAD
          |
          v
5. AppState::MatchResult
   - Encrypted transport reclaimed via ReclaimedInternetTransport -> Rematch OR Return to Room Lobby
   - Refuses plaintext LAN fallback if transport reclamation fails
```

---

## 2. Long Manual Exchange Wait & NAT Keepalive Maintenance (Phase 5C-5)

- **Exchange Window (`1800s`) vs Active ICE (`12s`)**: Humans exchanging Invite/Reply over external chat often take >120s. `ManualSignalingSession::poll()` runs `IcePeerCoordinator::poll_wait_maintenance()` during `WaitingForReply` / `WaitingForHost`:
  - `StunBindingGatherer::send_keepalive_probe()` periodically refreshes router NAT bindings when STUN is enabled.
  - `SignalingTimingBreakdown` reports `code_ttl_secs`, `code_remaining_secs`, `exchange_wait_window_secs`, `nat_mapping_status` (`"Verified Active (STUN Keepalive)"` / `"NAT Mapping Expired"`), `nat_keepalive_age_secs`, and `ice_active_timeout_ms`.
  - If an external NAT rebinds to a different public port mid-wait, `ManualSignalingError::NatMappingExpired` fails fast with clear recovery messaging instead of silently mutating already-exported Invite endpoints.

---

## 3. Rematch & Fallback Policies (`MatchResult` & `InternetFallback` — Phase 5C-4 -> 5C-5)

- **3-Match Verified Continuity**: On normal match completion (`confirmed_match_winner`), `LanSessionRuntime` moves `SharedControlTransport` into `ReclaimedInternetTransport`. `MatchResult` supports mutual **Rematch** (`Match 1 -> Match 2`) and mutual **Return to Room Lobby** -> stage/character edits -> Ready -> **Match 3** over the unbroken `Noise_XX` session (`0` desyncs, monotonic AEAD nonces).
- **Direct P2P Failure**: Routes into `AppState::InternetFallback` (`ConnectionFallbackManager`) where the user explicitly chooses direct retry, alternate adapter binding, or an existing Virtual LAN (`Noise_XX` still enforced).

---

## 3. Developer CLI Flags ([src/netcode/internet_cli.rs](../src/netcode/internet_cli.rs))

- `--internet-invite-test --frames <N>`: Single-process local end-to-end Invite+Reply test (`LocalTestStunServer` + Host + Guest + simulated human exchange delay + GGRS match determinism verification).
- `--internet-invite-host --bind <addr> --export-info <path> --peer-info <path> [--stun <addr> --stun-consent --frames <N>]`: Headless Host process writing `BVN-INVITE1:` and reading `BVN-REPLY1:`.
- `--internet-invite-join --bind <addr> --peer-info <path> --export-info <path> [--stun <addr> --stun-consent --frames <N>]`: Headless Guest process reading `BVN-INVITE1:` and writing `BVN-REPLY1:`.
- `--internet-fallback-test --frames <N>`, `--internet-fallback-host`, `--internet-fallback-join` with `--simulate-direct-failure --fallback-confirm virtual_lan|local_interface`: Headless dual-process Direct-failure -> Confirmed-Fallback -> `Noise_XX` -> Lobby -> GGRS harness.
