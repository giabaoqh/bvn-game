# Internet Invite & Reply Testing — Phase 5C-3

Tests: [tests/phase5c3_manual_signaling.rs](../tests/phase5c3_manual_signaling.rs), [tools/test_internet_invite_dual_process.py](../tools/test_internet_invite_dual_process.py)

---

## 1. Automated Rust Integration Suite (`tests/phase5c3_manual_signaling.rs`)

Run:
```sh
cargo test -j 1 --test phase5c3_manual_signaling -- --nocapture
```

Covers 3 comprehensive integration scenarios:
1. `connection_code_validation_security_expiry_tamper_and_redaction`:
   - Rejects non-loopback STUN when `user_consented = false`.
   - Generates `BVN-INVITE1:` & `BVN-REPLY1:`, measures copy-paste length (`1484`–`1486` chars), checks clipboard round-trip without LAN field truncation.
   - Rejects malformed prefix, whitespace, invalid base64url, oversized (`> MAX_SIGNALING_CODE_CHARS`), unsupported version, wrong candidate count, wrong role, mismatched `offer_id` / `connection_id` / `connection_generation`, Invite-in-Reply slot, secret leaks in `Debug` / `ConnectionDiagnosticsReport`, expiry cleanup + regeneration (monotonic generation `2`), and explicit cancel (`Cancelled`).
2. `delayed_reply_exchange_socket_preservation_duplicate_reject_and_full_ggrs_match`:
   - Preserves Host socket, `IceCreds` (`ufrag`), and `PeerIdentityKeypair` while Guest joins asynchronously after simulated delay.
   - Rejects duplicate Reply import (`AlreadyConsumed`) without dropping active ICE / Noise state.
   - Completes `IceHolePunched` nomination -> `Noise_XX` auth -> encrypted `LanLobbyRuntime` selection/Ready/`StartMatchAck` -> `MatchLoading` keepalive -> GGRS `P2PSession` match (`0` desyncs vs `run_synctest_scenario`), plus `Net_XX` wrong-offer/wrong-cipher security checks cleanly handled.
3. `experimental_internet_ui_states_and_non_downgrade_result_flow`:
   - Boots Bevy app, verifies unlocked `"INTERNET P2P — EXPERIMENTAL"` row in `MultiplayerMenu`, navigates `InternetP2pMenu` <-> `CreateInternetRoom` <-> `JoinInternetRoom`, verifies `LanActiveRoomMeta.is_encrypted` and non-downgrade `MatchResult` behavior.

---

## 2. Three-Process Automated CLI & NAT Traversal Matrix (`tools/test_internet_invite_dual_process.py`)

Spawns:
1. Independent `LocalTestStunServer` (`--stun-test-server --bind 127.0.0.1:0`)
2. Independent Host (`--internet-invite-host --invite-out <file> --reply-in <file>`)
3. Independent Guest (`--internet-invite-join --invite-in <file> --reply-out <file>`)

Verified observed matrix (`5/5 PASS`, `0` desyncs, `path=IceHolePunched`, `stun_rtt=Some(3)`, compared against `--lan-ref` deterministic baseline):
- `invite_d0_300f`: delay `0`, `300` frames -> `hash=0x7a695c1316674339`, `rollbacks=17` (on Host), `desyncs=0`, `invite_len=1492`, `reply_len=1494`
- `invite_d2_300f`: delay `2`, `300` frames -> `hash=0x485d19ec4d6df267`, `desyncs=0`, `invite_len=1491`, `reply_len=1493`
- `invite_d4_300f`: delay `4`, `300` frames -> `hash=0xe1c1663ca2241d13`, `desyncs=0`, `invite_len=1494`, `reply_len=1495`
- `invite_d2_1800f`: delay `2`, `1800` frames -> `hash=0x680ec06f177c463f`, `desyncs=0`, `invite_len=1492`, `reply_len=1494`
- `invite_d2_3600f`: delay `2`, `3600` frames -> `hash=0x8e842e1ec91d4f58`, `desyncs=0`, `invite_len=1492`, `reply_len=1494`
- Additional CLI negative tests: invalid Invite / Reply / malformed file rejection, zero raw codes leaked to stdout.

---

## 3. Manual Graphical Wayland Two-Window Acceptance Checklist

Interactive GUI menu clicking / clipboard pasting across two Wayland windows is **not** automated as mouse-driven acceptance and remains for manual user verification:
1. Run two instances from portable bundle or `./target/debug/bvn-native`:
   - Window 1 (Host): `ONLINE MULTIPLAYER -> INTERNET P2P — EXPERIMENTAL -> CREATE INVITE ROOM -> Generate Invite -> Copy Invite`.
   - Window 2 (Guest): `ONLINE MULTIPLAYER -> INTERNET P2P — EXPERIMENTAL -> JOIN WITH INVITE CODE -> Paste Invite -> Generate Reply -> Copy Reply`.
   - Window 1 (Host): `Paste Reply -> Connect & Enter Lobby`.
2. Verify both enter `RoomLobby` displaying Encrypted Internet P2P transport, select characters + Ready, start match cleanly without blank sprites/SFX, finish Best-of-3 match, and verify `MatchResult` disables LAN Rematch and returns cleanly to `InternetP2pMenu`.
3. Real two-network NAT & cross-OS Windows acceptance remain **Pending Real Internet Acceptance** & **Pending Windows Native Acceptance** ([REAL_INTERNET_ACCEPTANCE.md](REAL_INTERNET_ACCEPTANCE.md)).
