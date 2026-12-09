# BVN Native Online — Internal Stance Rollback Verification

Rollback determinism, snapshot round-trip, entity reconciliation, and real socket convergence evidence for two-way `SwitchInternalStance` (`sasuke_susanoo` `0 <-> 3`).

---

## 1. Unit & Synthetic Stance State Tests ([tests/phase6a5_3_internal_stance.rs](../tests/phase6a5_3_internal_stance.rs))

- **Conditions & Stance Entry/Exit**: Verified `FighterIsInAir`, `FighterSpeedCmp` (`12 * 256` base vs `10 * 256` stance `3`), `OwnerActionStateCmp`, `SwitchInternalStance` preserving HP/Qi/world coordinates across `0 -> 3 -> 0`, and `energy_overload` bouncing immediately back to base frame `2` without stranding `is_steel_body`.
- **Snapshot Hash Coverage**: `active_stance_frame`, `stance_be_hit`, `CancelWindows::defense`, `CancelWindows::move_cancel`, `SkillEntityState::owner_stance_frame`, and `CharacterData::internal_stances` are hashed in `state_hash()` and `compute_match_asset_fingerprint_with_closures`.

---

## 2. Live `sasuke_susanoo` GGRS `SyncTestSession` Matrix ([tests/phase6a5_3_rollback.rs](../tests/phase6a5_3_rollback.rs))

| Matchup | Frames | Check Distances | Snapshot Save/Restore | Stance 3 Activated | Entity Reconciliation | Result |
| --- | ---: | --- | --- | --- | --- | --- |
| `sasuke_susanoo vs starrk` | `3600` | `2, 4, 6, 8` | Tested every `120` frames (`qi`/`hp` mut + restore) | **Yes** (`招2` -> `3`, `瞬步` -> `0`) | `duplicate_ids_found = false` | **PASS** (identical hash across all distances) |
| `juggo vs sasuke_susanoo` | `300` | `2, 4, 6, 8` | Tested every `120` frames | **Yes** (P2 `招2` -> `3`, `瞬步` -> `0`) | `duplicate_ids_found = false` | **PASS** (identical hash across all distances) |
| `64`-variant closure soak | `64` switches | `10f` stepping w/ `down+attack` | `CharacterRegistry::discover_metadata_only` + `ensure_loaded_closure` | Verified across cycles | Open FDs bounded (`<= start + 4`) | **PASS** |

---

## 3. Real Network Matches Exercising Live Stance Transitions

- **Localhost UDP LAN (`3600f`, `input_delay=0`, `--input-script stance`)**: `sasuke_susanoo vs starrk @ shuangji` converged identically on Host, Guest, and deterministic reference (`target_hash = 0xc876cda015223b22`, `p1_s3 = 1731`, Guest `rollbacks = 335`, `max_dist = 8`, `desyncs = 0`, `dup_entities = false`).
- **STUN + ICE + `Noise_XX` Invite/Reply (`3600f`, `input_delay=0`, `--input-script stance`)**: `sasuke_susanoo vs jiraiya @ desert` converged identically (`host = guest = ref = 0x8c2346522b4cb760`, `p1_s3 = 2031`, Host `rollbacks = 308`, `max_dist = 1`, `desyncs = 0`).
- **Secure Virtual LAN Fallback (`300f`, `--input-script stance`)**: `sasuke_susanoo vs itachi @ desert` converged (`hash = 0xdfe5552fb7044980`, `p1_s3 = 146`, `desyncs = 0`).
- **3-Cycle Encrypted Soak (`--perf-profile` `sasuke_susanoo vs starrk`)**: Invite/Reply -> Secure Rematch -> `ReturnToRoom` -> Match 3 converged on all 3 matches (`0x09021b2b49b8909f`, `desyncs = 0`).
