# Assist Multiplayer Verification (Phase 6B-2.1)

All runs are dual-process on loopback (`127.0.0.1`), release binary, 3600 frames, input delay 2. Each run requires host hash == guest hash == offline `--lan-ref` hash and 0 desyncs. Scripted inputs (`scripted_net_inputs`) press `BTN_ASSIST` periodically for both roles.

## Batch-1 assist scenarios — `tools/test_phase6b2_1_network.py`
| Transport | P1 / P2 | Assists | Stage | Hash |
|---|---|---|---|---|
| LAN UDP | ichigo / naruto | starrk / suigetsu | xianshi | `0x66dd4d0eec45105d` |
| LAN UDP | kenpachi / sasuke | grimmjow / jiraiya | woods | `0x9bdb4084544897f4` |
| LAN UDP | gin / byakuya | ino / obito_trueColors | louding | `0x208649a376f871c9` |
| Invite + ICE + Noise_XX | ichigo / naruto | gin / halibel | senlin | `0x6effabb5a17b6d67` |
| Invite + ICE + Noise_XX | naruto / ichigo | hiruko / ichigo_padipata | jianchang | `0x383370a822342082` |
| Invite + ICE + Noise_XX | sasuke / kenpachi | kenpachi / hinata | wenquan | `0xe70eb66d7b7103a1` |

## Rematch and ReturnToRoom with assist change
`tests/phase5c5_ui_acceptance.rs::sec_3_consecutive_encrypted_internet_matches_via_rematch_and_return_to_room` (extended): Invite → match 1 → Rematch → match 2 → ReturnToRoom → host switches stage **and P1 assist to `starrk`** → guest receives the new lobby revision → both Ready → match 3. Asserts that both agreed specs carry `p1_assist_id = starrk` and that the match-3 hash equals an offline SyncTest with the same assist. PASS.

## Regression scripts (unchanged)
| Script | Result |
|---|---|
| `test_lan_dual_process.py` | PASS, 14 runs, 110 rollbacks, 0 desyncs |
| `test_internet_dual_process.py` | PASS, 5 runs |
| `test_internet_ice_dual_process.py` | PASS, 5 runs |
| `test_internet_invite_dual_process.py` | PASS, 5 runs + failure paths |
| `test_internet_fallback.py` | PASS, 5 runs, 17 rollbacks |

## Assist fingerprint mismatch
The match fingerprint mixes each selected assist's `gameplay_fingerprint_sha256` (`src/simulation/mod.rs`). A peer whose assist bundle has different gameplay data gets a different fingerprint and the handshake refuses the match (existing fingerprint-mismatch tests cover the mechanism).

## Pending (no direct evidence)
Physical LAN between two machines, real Internet NAT traversal, interactive two-window Wayland session, Windows peer.
