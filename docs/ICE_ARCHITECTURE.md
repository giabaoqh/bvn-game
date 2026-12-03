# ICE Connectivity Establishment Architecture — Phase 5C-2

Implementation: [src/netcode/ice_session.rs](../src/netcode/ice_session.rs), [src/netcode/internet_transport.rs](../src/netcode/internet_transport.rs)

---

## 1. Crate Choice

- **`is = "0.12.1"`** (`MIT OR Apache-2.0`, MSRV `1.89.0`, pure-Rust Sans-IO RFC 8445 ICE extracted from `str0m`).
- Runs inside the synchronous, single-threaded polling model of Bevy (`FixedUpdate`) and CLI harnesses with no `tokio` or background networking threads.
- Preserves determinism: no cryptographic or ICE timing randomness enters `MatchSimState` or `RollbackSnapshot`.

---

## 2. State Machine & Single-Socket Lifecycle

```text
Idle / bind_and_prepare
   |
   +--> GatheringCandidates (StunBindingGatherer non-blocking STUN srflx probes)
   |        |
   |        v (Completed or Host-only fallback)
   +--> WaitingForPeerInfo (export BVN5C2 descriptor; socket + Noise keys + ICE creds stay alive!)
            |
            v (import_remote_descriptor)
        CheckingConnectivity (is::IceAgent checks on Host/Srflx pairs, bounded <= 32 pairs)
            |
            +--> NominatingPair (NominatedSend selected -> socket handoff to SecurePeerTransport)
            |        |
            |        v (into_secure_transport: exact selected socket + early_bvns + Box<IceAgent>)
            |    Connecting -> Authenticating (Noise_XX mutual auth) -> Connected <-> Interrupted
            |
            +--> Failed ("Direct P2P connection unavailable. Relay or virtual LAN fallback may be required.")
```

---

## 3. Socket Ownership, Role Tie-Breaker & Buffer Preservation

1. **No socket rebind across export/connect**: `IcePeerCoordinator` retains its bound `OwnedUdpSocket` and `PeerIdentityKeypair` while waiting for the peer's `BVN5C2:` descriptor.
2. **Controlling / Controlled roles & tie-breaker**: Host defaults to controlling (`tie | 1`), Guest defaults to controlled (`tie & !1`), with `is::IceAgent` resolving 487 Role Conflict automatically.
3. **Single-reader demux & early `BVNS` preservation**:
   - While in `CheckingConnectivity` / `NominatingPair`, `IcePeerCoordinator::poll` is the sole reader on owned sockets.
   - STUN/ICE packets feed `StunBindingGatherer` or `is::IceAgent::handle_packet`.
   - Early `"BVNS"` packets (e.g., peer nominated slightly earlier and already sent `Noise_XX` `msg1`) are queued into `early_bvns` (`MAX_EARLY_BVNS_PACKETS = 32`) instead of dropped!
4. **Handoff into `SecurePeerTransport`**:
   - `into_secure_transport` transfers the **exact socket** matching `nominated_local`, `early_bvns`, and the live `Box<IceAgent>` (`attach_ice_context`).
   - `SecurePeerTransport::poll` drains `early_bvns` before `recv_datagram`, demuxes ongoing STUN/ICE consent checks via `looks_like_stun_packet` -> `drive_ice_maintenance`, and enforces `InternetTransportConfig::for_ice_mutual` (`require_remote_pubkey_pin = true`).

---

## 4. Explicit Limitations (Symmetric NAT / Relay) & Phase 5C-3 Integration

- No TURN relay or paid signaling server is implemented (`TurnRelayConfig::validate_5c2_disabled` stays enforced; zero server cost).
- If direct UDP connectivity checks fail (for example dual Symmetric NAT or restrictive stateful firewalls blocking inbound hole punches), `IcePeerCoordinator` enters `InternetConnectionState::Failed` with `DIRECT_P2P_UNAVAILABLE_MSG` / `DIRECT_P2P_USER_FAILURE_MSG` rather than hanging or claiming connected.
- In Phase 5C-3 ([src/netcode/manual_signaling.rs](../src/netcode/manual_signaling.rs)), `ManualSignalingSession` drives `IcePeerCoordinator` without blocking Bevy UI: Host stays open with the same bound socket, `PeerIdentityKeypair`, and `IceCreds` while waiting for the Guest's `BVN-REPLY1:`, and Guest extends `exchange_wait_timeout` (`DEFAULT_GUEST_EXCHANGE_WAIT_MS = 120_000` ms) while awaiting peer ICE traffic, tightening back to `ice_active_timeout` (`DEFAULT_ICE_ACTIVE_TIMEOUT_MS = 12_000` ms) via `reset_ice_check_timer` as soon as `peer_traffic_seen()` turns `true`.
