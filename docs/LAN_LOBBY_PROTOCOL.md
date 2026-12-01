# LAN Lobby Protocol Specification (Phase 5B-3)

## Overview

The LAN Lobby Protocol coordinates pre-match room setup, synchronized fighter/stage selection, Ready status, atomic `MatchConfig` verification, seamless handoff to GGRS `P2PSession`, and post-match Rematch/Return-to-Room consensus over UDP (`PKT_KIND_LOBBY = 0x03`).

Implementation: [src/netcode/lobby.rs](../src/netcode/lobby.rs) over framing in [src/netcode/udp_transport.rs](../src/netcode/udp_transport.rs).

---

## Wire Framing & Envelope

All packets share the `BVN5` 13-byte header:
- Bytes `0..4`: `BVN5` magic
- Byte `4`: Packet kind (`PKT_KIND_HANDSHAKE = 0x01`, `PKT_KIND_GGRS = 0x02`, `PKT_KIND_LOBBY = 0x03`)
- Bytes `5..13`: `session_id` / `room_id` (`u64` little-endian)

Payload for `PKT_KIND_LOBBY` is `bincode`-serialized `LobbyEnvelope`:
- `lobby_protocol_version`: `1` (`LOBBY_PROTOCOL_VERSION`)
- `build_compat`: `BUILD_COMPAT_ID`
- `sim_version`: `MATCH_STATE_VERSION`
- `input_protocol_version`: `INPUT_PROTOCOL_VERSION`
- `room_id`: `u64`
- `seq`, `ack_seq`: monotonic sequence numbers (duplicate `seq` filtered idempotently)
- `revision`: authoritative `selection_revision`

Incompatible versions receive `JoinRejected` (Host) or transition cleanly with an explicit compatibility error (Guest).

---

## Synchronization & Ready Invalidation Rules

1. **Authoritative Host State (`LobbySyncState`)**:
   - Carries `selection_revision`, `p1_character_id`, `p1_is_random`, `p1_assist_id`, `p2_character_id`, `p2_is_random`, `p2_assist_id`, `stage_id`, `round_time_secs`, `wins_to_win`, `hp_scale_pct`, `host_ready`, `guest_ready`, `guest_connected`, `match_seed`, `next_session_seq`.
2. **Deterministic Random Resolution**:
   - Whether Host selects Random P1 or Guest sends `GuestPickChoice::Random { comic_filter, seed }`, the Host resolves `resolve_random_character_id(...)` to a concrete validated character ID and replicates it in `LobbySyncState`. Both peers load the exact same fighter bundle.
3. **Ready Invalidation**:
   - Any change to P1/P2 Character, Assist, Stage, or Round Rules increments `selection_revision` and resets `host_ready = false` and `guest_ready = false` on **both** peers.
   - Any `ReadyState { for_revision, .. }` matching an older `for_revision != state.selection_revision` is ignored cleanly as stale.

---

## Atomic Match Start & GGRS Handoff

1. Host calls `host_initiate_start()` (guarded by `both_ready()` and `LobbyPhase::InLobby`, preventing duplicate `StartMatch`).
2. Host allocates unique non-zero `session_id` and sends `MatchConfigOffer { session_id, for_revision, match_config, asset_fingerprint, input_delay, max_prediction_window }` (retried at 120ms intervals).
3. Guest validates `LanHandshakeSpec::validate_against_local` + tuning against local registries/fingerprints, replying `MatchConfigAccept` (or `MatchConfigRejected`).
4. Host enters `StartingMatch`, sends `StartMatch`; Guest replies `StartMatchAck`, sets `sock.set_session_filter(session_id, peer_addr)`, and emits `LobbyEvent::MatchReadyToStart`.
5. Host receives `StartMatchAck`, sets `sock.set_session_filter(session_id, peer_addr)`, and emits `LobbyEvent::MatchReadyToStart`.
6. Both pass their already-bound `LanUdpSocket` + `LanAgreedSession` directly through `LanHandshakeRuntime` -> `MatchLoading` -> `setup_lan_in_match` (`P2PSession`). Early `PKT_KIND_GGRS` packets arriving during `MatchLoading` are buffered by `LanUdpSocket::poll_lobby_packets()`.

---

## Post-Match Consensus (`MatchResult`)

- Exiting `InMatch` on `MatchOver` drops `LanSessionRuntime` (`P2PSession`) cleanly and reconstructs `LanLobbyRuntime::resume_post_match` on the preserved local socket port.
- **Rematch (`PostMatchChoice::Rematch`)**: Strictly requires **both** Host and Guest votes. Host issues a brand-new `new_session_id` via `LobbySyncState::allocate_session_id()`, broadcasts `PostMatchResolution`, resets series state, and launches a fresh `MatchLoading` -> `P2PSession` cleanly.
- **Return to Room (`PostMatchChoice::ReturnToRoom`)**: Requires mutual agreement, clears Ready flags, and returns both peers to `AppState::RoomLobby`.
- **Leave Room (`LeaveRoom`)**: Cleanly notifies peer and releases sockets without leaking into `MainMenu`.

---

## Reliability Hardening (Phase 5B-4)

- **Sliding-window Replay Deduplication (`RemoteSeqWindow`)**: O(1) 64-bit window on `seen_remote_seqs` prevents duplicate processing under packet duplication without rejecting legitimate reordered packets inside the 64-sequence window.
- **2-Step `StartMatch` Handoff**: Guest stays in `LobbyPhase::StartingMatch` retrying `StartMatchAck` until Host echoes `StartMatch` or buffered `PKT_KIND_GGRS` packets arrive (`has_buffered_ggrs()`), and `poll_lan_loading_keepalive` continues servicing late acks during `AppState::MatchLoading`.
- **Rematch & Post-Match Resend**: Guest no longer double-increments `match_seed` on `Rematch`; Host resends `PostMatchResolution` if `ReturnToRoom` or `Rematch` packets arrive for a recently resolved session (bounded `MAX_RESOLVED_HISTORY = 32`).
- **Pending `ReadyState` / `GuestSelection` Retries**: Critical lobby intents automatically retransmit until echoed by Host's updated `LobbySyncState` or `selection_revision`.
