# NAT Traversal Testing — Phase 5C-2

Test suites & tools: [tests/phase5c2_stun_ice.rs](../tests/phase5c2_stun_ice.rs), [src/netcode/stun_client.rs](../src/netcode/stun_client.rs), [tools/test_internet_ice_dual_process.py](../tools/test_internet_ice_dual_process.py)

---

## 1. Automated Verification Coverage

### A. Unit Tests (`cargo test -j 1 --lib netcode::stun_client::tests`)
- `stun_client_discovers_mapped_addr_and_rejects_bad_source_tx_and_duplicates`:
  - Uses `LocalTestStunServer` over real loopback UDP.
  - Verifies wrong source rejection (`wrong_source_rejected`), malformed cookie rejection (`looks_like_stun_packet`), invalid transaction ID rejection (`unknown_tx_rejected`), duplicate suppression (`duplicate_responses`), and exact `mapped_addr` discovery.
- `stun_client_timeout_cancel_and_tx_cap`:
  - Verifies retry/timeout (`StunGatherState::TimedOut`), pending transaction cap (`MAX_PENDING_STUN_TRANSACTIONS = 8`), and `cancel()` (`StunGatherState::Cancelled`).

### B. Integration & NAT Simulation (`cargo test -j 1 --test phase5c2_stun_ice`)
1. `ice_gathering_role_conflict_nomination_and_exact_socket_handoff`:
   - Loopback STUN gathering -> `BVN5C2` exchange -> ICE checks & nomination -> asserts exact socket preserved without rebind -> socket handoff to `SecurePeerTransport` -> mutual `Noise_XX` auth -> encrypted Lobby packet delivery.
2. `ice_nat_simulation_packet_loss_reordering_and_unreachable_failure`:
   - Deterministic `SimulatedNatRouter` (WAN routes only `ServerReflexive` public `IP:Port`, drops direct RFC1918 private destinations) with **5% packet loss** and **10% packet reordering** across `IceHolePunched` -> `Noise_XX` -> `LanLobbyRuntime` -> `120` frames of GGRS `P2PSession` (`input_delay=2`) matching `run_synctest_scenario` hash with `0` desyncs.
   - Symmetric/firewall-blocked case verifies clean timeout into `InternetConnectionState::Failed` containing `DIRECT_P2P_UNAVAILABLE_MSG` and asserts `TurnRelayConfig::validate_5c2_disabled` rejects enabled TURN placeholders.
3. `section18_ice_security_bounds_and_diagnostics_redaction`:
   - Validates stale `connection_generation`, weak `ice_ufrag`, invalid `0.0.0.0` candidates, oversized candidate lists (`> 8`), expired descriptors, redaction in `Debug`/`ConnectionDiagnosticsReport` JSON+TXT, and strict rejection of mismatched Host/Guest Noise keys.

### C. Developer CLI & 3-Process Matrix (`tools/test_internet_ice_dual_process.py`)
Spawns 3 independent OS processes per test (`--stun-test-server`, `--internet-ice-host`, `--internet-ice-join`) and compares Host & Guest `target_frame_hash` against `--lan-ref`:
- `300f, input_delay=0` (verifies non-zero GGRS rollbacks + convergence)
- `300f, input_delay=2`
- `300f, input_delay=4`
- `1800f, input_delay=2`
- `3600f, input_delay=2`
