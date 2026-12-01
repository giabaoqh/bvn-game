# STUN Integration (RFC 8489) — Phase 5C-2

Implementation: [src/netcode/stun_client.rs](../src/netcode/stun_client.rs), [src/netcode/transport_abstraction.rs](../src/netcode/transport_abstraction.rs)

---

## 1. Crate Choice & Zero-Cost Architecture

- **STUN RFC 8489 codec**: `stun-types = "2.0.5"` (`MIT OR Apache-2.0`, pure Rust).
  - Reason: `is = "0.12.1"` (`is::stun::StunMessage::parse`) requires ICE connectivity-check attributes (`MESSAGE-INTEGRITY`, `USERNAME`, `PRIORITY`) and therefore cannot parse plain external RFC 8489 STUN Binding Responses that carry only `XOR-MAPPED-ADDRESS` / `MAPPED-ADDRESS`.
- **Zero-server-cost**:
  - `LocalTestStunServer` runs locally on loopback IPv4 (`127.0.0.1:0` via `--stun-test-server` or unit/integration tests) for offline CI and deterministic NAT simulation.
  - No hardcoded third-party STUN server is required or contacted silently; external STUN URLs in `StunServerConfig::with_servers` require explicit `user_consented = true` (`StunServerConfig::validate_for_gathering`) unless all configured endpoints target loopback (`127.0.0.1` / `localhost`).

---

## 2. Non-Blocking Gathering Flow & Socket Ownership

1. `IcePeerCoordinator::bind_and_prepare` binds IPv4 UDP sockets (`enumerate_local_ipv4_interfaces` when bound to `0.0.0.0`) **once** before gathering.
2. `resolve_stun_ipv4_with_timeout` resolves STUN hostnames on a short-lived worker thread bounded by `DEFAULT_STUN_DNS_TIMEOUT_MS` (`1200 ms`) so game startup never blocks indefinitely on offline DNS.
3. `StunBindingGatherer` builds RFC 8489 Binding Requests with 96-bit CSPRNG `TransactionId` (`getrandom`), bounded to `MAX_PENDING_STUN_TRANSACTIONS = 8`, retry interval `DEFAULT_STUN_RETRY_MS` (`200 ms`), `max_retries = 4`, and overall timeout `DEFAULT_STUN_TIMEOUT_MS` (`2000 ms`).
4. Requests go out on the **exact game UDP socket** so Cone NAT public `IP:Port` mappings discovered via `XOR-MAPPED-ADDRESS` (or legacy `MAPPED-ADDRESS` `0x0001` via `MappedSocketAddr::from_raw`) match the socket later used by ICE and `SecurePeerTransport`.

---

## 3. Demux & Hardening Rules

- `looks_like_stun_packet(buf)` checks top-2-bits `0b00`, length (`20..=1280` bytes, body multiple of 4 matching payload), and RFC 8489 magic cookie `0x2112A442` — non-overlapping with `"BVNS"` / `"BVN5"`.
- Incoming STUN responses are accepted **only** if:
  - `TransactionId` matches a pending request (duplicates in `completed_txs` increment `duplicate_responses` without adding candidates).
  - Source `SocketAddr` and receiving local socket match the pending probe (`wrong_source_rejected` otherwise).
  - Decoded endpoint is valid non-unspecified IPv4 with non-zero port.
  - STUN responses not matching an active STUN probe (`from_active_stun_server == false`) return `false` so `IcePeerCoordinator` forwards ICE connectivity check responses cleanly to `is::IceAgent`.
- Supports `cancel()`, unreachable STUN timeout (`StunGatherState::TimedOut`), and graceful fallback to Host candidates when `require_stun_success == false`.
