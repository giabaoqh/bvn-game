# Connection Fallback Architecture & User Consent — Phase 5C-4

Implementation: [src/netcode/connection_fallback.rs](../src/netcode/connection_fallback.rs), [src/ui/internet.rs](../src/ui/internet.rs), [src/netcode/internet_cli.rs](../src/netcode/internet_cli.rs)

---

## 1. Zero-Server-Cost Priority Order

1. **Direct P2P via STUN / ICE (`ConnectionPathKind::DirectIce`)**:
   - Attempts RFC 8445 ICE + RFC 8489 STUN (only with explicit STUN consent for external STUN servers).
2. **Direct Local Network / Alternate Adapter (`ConnectionPathKind::DirectLocalNetwork`)**:
   - Lets the user explicitly switch bind interface (e.g. Ethernet over Wi-Fi) while preserving `BVN-INVITE1:` / `BVN-REPLY1:` and `Noise_XX` mutual auth.
3. **User-Configured Virtual LAN (`ConnectionPathKind::VirtualLan`)**:
   - Supports existing user-managed WireGuard / Tailscale / ZeroTier adapters via passive `enumerate_local_ipv4_interfaces()` without auto-installing VPNs, running `sudo`, or downgrading away from `Noise_XX`.
4. **Optional Relay (`ConnectionPathKind::RelayOptional`)**:
   - Explicitly unconfigured (`RELAY_FALLBACK_STATUS_MSG = "Relay fallback: not configured"`). Never fakes connectivity and refuses unauthenticated relays.

---

## 2. Explicit State Machine (`ConnectionFallbackState`)

```text
CheckingDirect -> DirectFailed -> AwaitingUserChoice -> CheckingFallback -> Authenticating -> Connected
                       |                  |
                       +-> Cancelled <----+-> Failed(reason)
```

- **Explicit User Consent Required**: `ConnectionFallbackManager::choose_fallback_path(..., user_confirmed)` rejects any path switch unless `user_confirmed == true`.
- **No Unencrypted Downgrade**: Every fallback mode runs inside `ManualSignalingSession` + `SecurePeerTransport` (`Noise_XX_25519_ChaChaPoly_BLAKE2s`, 46B overhead) and never switches to plaintext `LanUdpSocket`.

---

## 3. Audit Highlights from Phase 5C-3 -> Phase 5C-4

- **Manual Exchange Wait vs Active ICE Timeout**:
  - `DEFAULT_MANUAL_EXCHANGE_WAIT_SECS = 1800` matches `DEFAULT_INVITE_TTL_SECS = 1800` while active ICE hole-punching remains bounded by `DEFAULT_ICE_ACTIVE_TIMEOUT_MS = 12_000` (`12s`), resetting cleanly with injected `Instant` (`reset_ice_check_timer_at`) when Host imports Reply or Guest sees `peer_traffic_seen()`.
- **Socket/Adapter Loss Detection**:
  - `IcePeerCoordinator` checks `recv_datagram` errors so removed adapters fail fast instead of spinning silently.
- **Credential Cleanup**:
  - `cleanup_manual_signaling_files()` overwrites and deletes manual `.txt` invite/reply files on connection establishment, reset, or cancellation.
- **Phase 5C-5 UX Polish (`InternetFallback`)**:
  - Updated headline to plain-language `"Unable to establish a direct connection."` with clear explanations of Direct ICE vs Local Adapter vs Virtual LAN, unconfigured zero-cost relay notice (`RELAY_FALLBACK_STATUS_MSG`), NAT mapping expiry guidance (`NatMappingExpired`), and full `W/S` / `Up/Down` / `Enter` / `Esc` keyboard navigation (`FALLBACK_NAV_ORDER`).
