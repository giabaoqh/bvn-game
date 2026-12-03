# Connection Code Format (`BVN-INVITE1:` / `BVN-REPLY1:`) — Phase 5C-3

Implementation: [src/netcode/manual_signaling.rs](../src/netcode/manual_signaling.rs), [src/netcode/internet_peer.rs](../src/netcode/internet_peer.rs)

---

## 1. Envelope Layout & Encoding

- **Invite Prefix**: `INVITE_CODE_PREFIX = "BVN-INVITE1:"`
- **Reply Prefix**: `REPLY_CODE_PREFIX = "BVN-REPLY1:"`
- **Encoding**: Strict RFC 4648 base64url **without `=` padding** over UTF-8 JSON (`ConnectionCodeEnvelope`), validated via `base64url_encode` / `base64url_decode` (rejects whitespace inside payload, uncanonical trailing padding bits, invalid characters, and empty input).
- **Size Bounds**:
  - `MAX_SIGNALING_CODE_CHARS = 6144` (hard limit accepted from clipboard or `.txt` file).
  - `MAX_DECODED_PAYLOAD_BYTES = 4096`.
- **Measured Copy-Paste Length** (observed with loopback + STUN server-reflexive candidates on Arch Linux):
  - Invite code (`BVN-INVITE1:`): **`1484` – `1494` characters** (well below Discord 2000-char limit and `MAX_SIGNALING_CODE_CHARS = 6144`).
  - Reply code (`BVN-REPLY1:`): **`1486` – `1495` characters**.

---

## 2. Schema Fields (`ConnectionCodeEnvelope`)

| Field | Type / Rule | Validation & Invariants |
|---|---|---|
| `format_version` | `u16` | Must equal `MANUAL_SIGNALING_FORMAT_VERSION` (`1`) |
| `kind` | `SignalingMessageKind` | `Offer` for `BVN-INVITE1:`, `Answer` for `BVN-REPLY1:` |
| `offer_id` | `u64` | CSPRNG non-zero session offer ID linking Invite & Reply |
| `room_name` | `Option<String>` | Sanitized control characters & clamped to `MAX_ROOM_NAME_LEN = 48` |
| `descriptor` | `PeerConnectionDescriptor` | Validated `BVN5C2:` payload (`ICE_CONN_PROTOCOL_VERSION = 2`) |

### Inner `PeerConnectionDescriptor` Guarantees
- `role`: Must be `InternetRole::Host` in `InviteOffer` and `InternetRole::Guest` in `InviteAnswer`.
- `connection_id`: Non-zero 64-bit CSPRNG ID matched across Host/Guest.
- `connection_generation`: Monotonic attempt generation (`>= 1`); Host rejects stale Reply generations.
- `build_compat`, `sim_version = MATCH_STATE_VERSION (3)`, `input_protocol_version = INPUT_PROTOCOL_VERSION (1)`, `asset_fingerprint`: Must match local build.
- `public_key_hex`: 32-byte X25519 static pubkey pinned with constant-time comparison (`ct_eq`) inside `Noise_XX`.
- `ice_ufrag` / `ice_pwd`: Ephemeral ICE credentials (redacted as `[REDACTED]` in `Debug`).
- `ice_candidates`: `1..=MAX_DESCRIPTOR_CANDIDATES` (`8`) validated IPv4 `Host` / `ServerReflexive` candidates.
- `expires_at_unix_s`: Clamped TTL within `1..=MAX_DESCRIPTOR_TTL_SECS` (`86_400` s; default `DEFAULT_INVITE_TTL_SECS = 1800` s).

---

## 3. Never-Serialized Secrets

- **Never** included in Invite or Reply codes: Host/Guest Noise X25519 private static scalars (`PeerIdentityKeypair` does not implement `Serialize`), Noise symmetric transport keys, nonces, or game asset payloads.
- Custom `Debug` implementations on `ConnectionCodeEnvelope`, `InviteOffer`, and `InviteAnswer` redact `descriptor.ice_pwd` / secret fields and never echo raw connection codes.
