# ICE Candidate Descriptor Exchange (`BVN5C2:`) — Phase 5C-2

Implementation: [src/netcode/internet_peer.rs](../src/netcode/internet_peer.rs)

---

## 1. Backward Compatibility & Wire Format

- Phase 5C-1 descriptors (`INTERNET_CONN_PROTOCOL_VERSION = 1`, prefix `BVN5C1:`) remain decodable and usable for direct `--internet-host` / `--internet-join` flows.
- Phase 5C-2 descriptors use `ICE_CONN_PROTOCOL_VERSION = 2` and compact prefix `BVN5C2:` (base64url JSON, `MAX_DESCRIPTOR_TEXT_BYTES = 4096`).
- Phase 5C-3 adds friend-exchange connection codes ([src/netcode/manual_signaling.rs](../src/netcode/manual_signaling.rs), `MANUAL_SIGNALING_FORMAT_VERSION = 1`): `BVN-INVITE1:` (`InviteOffer`) and `BVN-REPLY1:` (`InviteAnswer`) wrapping the validated `BVN5C2:` `PeerConnectionDescriptor` plus optional host label, STUN usage hint, and expiry checks (`MAX_SIGNALING_CODE_CHARS = 6144`). See [CONNECTION_CODE_FORMAT.md](CONNECTION_CODE_FORMAT.md).

---

## 2. Schema Fields (`PeerConnectionDescriptor`)

| Field | Purpose | Validation / Security Bound |
|---|---|---|
| `version` | Protocol version (`2` for ICE) | `ICE_CONN_PROTOCOL_VERSION = 2` |
| `connection_id` | 64-bit CSPRNG session identifier | Non-zero, matched against local session |
| `connection_generation` | Monotonic session generation | Prevents replay of stale descriptors across attempts |
| `role` | `Host` / `Guest` | Checked against expected peer role |
| `build_compat_id` | Build & compat tag | Must equal local `BUILD_COMPAT_ID` |
| `match_state_version` | Simulation version | Must equal `MATCH_STATE_VERSION` (`3`) |
| `input_protocol_version` | Input framing | Must equal `INPUT_PROTOCOL_VERSION` (`1`) |
| `public_key_hex` | 32-byte X25519 static pubkey | Pinned for constant-time `Noise_XX` auth (`ct_eq`) |
| `ice_ufrag`, `ice_pwd` | Ephemeral ICE credentials | Required (`ufrag` `>= 4`, `pwd` `>= 22`, `<= 128` chars) |
| `ice_candidates`, `sdp_candidates` | Host / ServerReflexive candidates | `1..=MAX_DESCRIPTOR_CANDIDATES` (`8`), valid non-zero-port IPv4 |
| `expires_at_unix_s` | Optional descriptor expiry | Default `1800s`, max `86_400s`; expired descriptors rejected |

- **Secret Redaction**: `PeerConnectionDescriptor` derives a custom `Debug` implementation replacing `ice_ufrag` and `ice_pwd` with `[REDACTED]`. No private Noise key is ever serialized.
