# Optional Relay Transport Evaluation & Preparation — Phase 5C-4

Implementation: [src/netcode/connection_fallback.rs](../src/netcode/connection_fallback.rs), [src/netcode/transport_abstraction.rs](../src/netcode/transport_abstraction.rs)

---

## 1. Current Status

- **`Relay fallback: not configured`** (`RELAY_FALLBACK_STATUS_MSG`).
- Phase 5C-4 strictly prioritizes **Direct P2P (STUN/ICE)** and **User-Configured Virtual LAN** with **0 server cost**.
- `RelayTransportConfig::validate()` rejects any unconfigured relay, rejects unauthenticated public TURN servers (`RelayAuthRequirement::ForbiddenUnauthenticated`), and refuses hardcoded/unlicensed public TURN credentials.

---

## 2. Prepared Abstractions & Protocol Analysis (RFC 8656 TURN)

| Type / Concept | Purpose | Cost & Security Considerations |
|---|---|---|
| `RelayEndpoint` | Identifies authenticated relay server `SocketAddr` and transport protocol | Requires explicit authentication (`username` + non-serialized ephemeral `credential_token`) |
| `RelayCandidate` | Represents allocated `relayed_addr` + server endpoint + TTL (`lifetime_secs`) | Relayed allocation consumes relay compute + 2-way egress bandwidth for the entire match |
| `RelayTransportConfig` | Bounded lifetime (`max_allocation_lifetime_secs`), redacted `Debug` & `#[serde(skip_serializing)]` secret | Never ships hardcoded credentials or public relay URLs |
| `RelayOverheadModel` | RFC 8656 ChannelData adds `+4B` over `BVNS` (`46B`) -> **`50B` relay+crypto framing** per packet (or `+36B` Send/Data Indication) | At 60 Hz dual-peer GGRS (`~70 kbps` per peer typical), public free-tier relays (20–50 GB/mo caps, no SLA) are unsuitable for bundled general release |

## 3. Session Lifecycle & Decision Rationale

1. Future authenticated TURN integration would follow RFC 8656: `Allocate (short-term auth)` -> `CreatePermission` -> `ChannelBind` -> periodic `Refresh` -> `Noise_XX` E2EE still terminates strictly inside the two game peers (relay cannot read inputs).
2. Because operating a reliable public TURN relay incurs ongoing outbound bandwidth egress bills (`$0.05–$0.12/GB` on standard clouds) and public free relays carry strict data limits/latency/privacy risks, bundled relay remains **disabled** under the 0-server-cost mandate.
