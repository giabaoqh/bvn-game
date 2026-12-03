# Real Internet Acceptance Checklist (Phase 5C-2 -> Phase 5C-5)

> **Status: Pending Real Internet Acceptance**
> No external public-Internet partner node, cellular/NAT hairpin network, or Windows `x86_64` test host was available during Phase 5C-2..5C-5 development on Arch Linux. **No scenario below has been marked passed without actual two-network execution.** Internet P2P remains **Experimental** until Scenarios A–G are verified end-to-end. Never alter router or firewall settings during acceptance.

For every scenario below record: `Network environment`, `Connection path`, `Authentication result`, `Gameplay result`, `RTT`, `Rollback statistics`, `Confirmed checksum`, `Disconnect behavior`, and `Failure reason`.

---

## Target Acceptance Scenarios

### Scenario A: Two Separate Residential Wi-Fi / NAT Networks
- **Setup**: Two independent residential routers (different WAN IPs), user-consented STUN enabled in `NETWORK SETTINGS`, Phase 5C-3/5C-4 `BVN-INVITE1:` / `BVN-REPLY1:` exchanged manually between Host and Guest.
- **Expected**: STUN returns `ServerReflexive`, ICE nominates `Direct ICE` (`IceHolePunched`) without relay, mutual `Noise_XX` succeeds, encrypted `RoomLobby` + 3600-frame match + encrypted Rematch complete cleanly with `0` desyncs.
- **Status**: **Pending Real Internet Acceptance**

### Scenario B: Wi-Fi + Mobile Hotspot (CGNAT / Cellular NAT)
- **Setup**: One host behind residential Wi-Fi NAT, second host tethered via mobile carrier CGNAT.
- **Expected**: Direct ICE succeeds if NAT mapping permits, or detects failure cleanly without hanging/leaking codes and routes to `InternetFallback`.
- **Status**: **Pending Real Internet Acceptance**

### Scenario C: Direct ICE Failure Path
- **Setup**: Network pair where Direct ICE times out after `12s` active checks.
- **Expected**: UI presents `"Direct P2P connection unavailable."`, `Relay fallback: not configured`, adapter choices, and exports sanitized diagnostics cleanly (`IcePathUnavailable`).
- **Status**: **Pending Real Internet Acceptance**

### Scenario D: Secure Fallback via User-Configured Virtual LAN
- **Setup**: After Scenario C failure, both users connect externally over their own Virtual LAN (e.g., WireGuard/Tailscale/ZeroTier), confirm `USE EXISTING VIRTUAL LAN`, and exchange fresh Invite/Reply codes.
- **Expected**: `ManualSignalingSession` verifies mutual `Noise_XX` auth over Virtual LAN adapter, runs encrypted Lobby + 3600f GGRS match with `0` desyncs.
- **Status**: **Pending Real Internet Acceptance**

### Scenario E: Temporary Connection Interruption
- **Setup**: Briefly pause Wi-Fi / induce `1.5s` packet blackout mid-match and restore before `connection_timeout`.
- **Expected**: `SecurePeerTransport` transitions `Connected -> Interrupted -> Connected` without corrupting `MatchSimState`, updates `interruption_count` / `recovery_duration_ms`, and finishes with matching confirmed checksum; permanent blackout halts cleanly without fake reconnect.
- **Status**: **Pending Real Internet Acceptance**

### Scenario F: Cross-OS (Arch Linux Wayland <-> Windows `x86_64` MSVC)
- **Setup**: Linux host + Windows native `x86_64` build over WAN (`Direct ICE` or `Secure Virtual LAN`).
- **Expected**: Bit-exact deterministic simulation (`MATCH_STATE_VERSION = 3`, Q24.8 fixed-point) converges identically across Linux and Windows.
- **Status**: **Pending Real Internet Acceptance & Pending Windows Native Acceptance**

### Scenario G: 3-Match Encrypted Continuity (Rematch & Return to Room Lobby over Real Internet)
- **Setup**: Two real WAN peers complete Match 1 -> vote mutual `REMATCH` -> complete Match 2 -> vote mutual `RETURN TO ROOM LOBBY` -> change stage & Ready -> complete Match 3 from the in-game UI without returning to Terminal.
- **Expected**: Unbroken `Noise_XX` keys + monotonic AEAD nonces across all 3 matches, `LobbyNetQualityText` / Battle HUD quality badge display genuine RTT/delay metrics, and confirmed checksums match identically with `0` desyncs.
- **Status**: **Pending Real Internet Acceptance**
