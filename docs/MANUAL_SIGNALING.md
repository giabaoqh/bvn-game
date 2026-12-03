# Manual Signaling & Serverless Friend Invitation — Phase 5C-3

Implementation: [src/netcode/manual_signaling.rs](../src/netcode/manual_signaling.rs)

---

## 1. Zero-Server-Cost Guarantee

- Phase 5C-3 requires **0 server cost**: no hosted signaling server, matchmaking backend, SQL/NoSQL database, WebSocket relay, or TURN relay.
- Players exchange text connection codes (`BVN-INVITE1:` and `BVN-REPLY1:`) manually over any external chat/messaging app (Discord, Messenger, Zalo, Telegram, SMS, LAN chat) or via `.txt` files.
- All cryptography (`Noise_XX_25519_ChaChaPoly_BLAKE2s` via `snow`), ICE NAT traversal (`is`), and STUN probing (`stun-types`) run locally on the two peers' machines.

---

## 2. Non-Blocking 12-State Machine (`ManualSignalingState`)

`ManualSignalingSession` avoids blocking the Bevy UI thread (`FixedUpdate` / `Update`) and tracks:

1. `Idle`
2. `GatheringCandidates` (non-blocking `StunBindingGatherer` probe, or immediate Host-only completion when STUN is disabled)
3. `InviteReady` (Host generated `BVN-INVITE1:` while retaining its open socket, `PeerIdentityKeypair`, and `IceCreds`)
4. `WaitingForReply` (Host waiting for Guest `BVN-REPLY1:` while keeping socket/credentials alive)
5. `ProcessingInvite` (Guest validating Host `BVN-INVITE1:` + gathering its own candidates)
6. `ReplyReady` (Guest generated `BVN-REPLY1:` while ICE coordinator awaits peer traffic up to `DEFAULT_GUEST_EXCHANGE_WAIT_MS = 120_000` ms)
7. `CheckingConnectivity` (`IcePeerCoordinator` checking Host/Srflx pairs; tightens Guest timer to `DEFAULT_ICE_ACTIVE_TIMEOUT_MS = 12_000` ms via `reset_ice_check_timer()` once `peer_traffic_seen()` becomes `true`)
8. `Authenticating` (socket handed into `SecurePeerTransport`, running `Noise_XX` mutual auth bounded by `DEFAULT_NOISE_AUTH_TIMEOUT_MS = 8_000` ms)
9. `Connected` (`into_lobby_runtime()` wraps authenticated `SecurePeerTransport` inside `LanLobbyRuntime`)
10. `Expired` (invite/session exceeded `DEFAULT_INVITE_TTL_SECS = 1800` s or active timeout; releases socket & credentials)
11. `Cancelled` (user cancelled or invalidated Invite/Reply; clears socket & advances monotonic `connection_generation`)
12. `Failed` (tamper, mismatch, malformed code, or unpunchable NAT -> `DIRECT_P2P_USER_FAILURE_MSG`)

---

## 3. Single-Socket Preservation & Invariant Guards

- **No socket rebind across signaling steps**: Host binds once when creating the Invite and keeps the exact UDP socket, `PeerIdentityKeypair`, and ICE `ufrag`/`pwd` until the Guest returns `BVN-REPLY1:`, through ICE nomination, `Noise_XX`, `LanLobbyRuntime`, `MatchLoading` keepalive (`poll_lan_loading_keepalive`), and GGRS `P2PSession` (`take_control_transport().into_gameplay_socket()`).
- **Generation monotonicity & replay/duplicate rejection**: Cancelling or regenerating an invite increments `connection_generation`, invalidating stale invites/replies; duplicate `BVN-REPLY1:` codes after transitioning past waiting or mismatched `connection_id` / `role` / version / `asset_fingerprint` are rejected via `ManualSignalingError`.
- **Delayed manual exchange tolerance**: Guest initializes active check timeout to `DEFAULT_GUEST_EXCHANGE_WAIT_MS` (`120_000` ms) when exporting `BVN-REPLY1:`, so a 10-second human chat delay does not prematurely drop the ICE session.
- **Zero secret leaks**: Custom `Debug` implementations on `InviteOffer`, `InviteAnswer`, `PeerConnectionDescriptor`, and `PeerIdentityKeypair` redact keys and ICE passwords. Raw connection codes are never logged to stdout or diagnostics JSON/TXT.
