# BVN Native Online — Phase 6A-3 Tier 2 Rollback & Multiplayer Verification Report

Summary of determinism, GGRS `SyncTestSession`, dual-process UDP LAN, and encrypted `Noise_XX` Internet verification for all five Tier-2 additions and the canonical `v5` replay baseline ([tests/phase6a3_tier2_rollback.rs](../tests/phase6a3_tier2_rollback.rs)).

---

## 1. Snapshot Version Upgrade (`MATCH_STATE_VERSION = 5`)

Adding `chad` and `deidara_old` alphabetically before `ichigo` and `naruto` uncovered an underlying Phase 6A-2 simulation hashing bug: `MatchSimState::state_hash()` mixed ephemeral array index `f.variant_index as u8` (`CharacterRegistry::load_default()` order) instead of stable character identity, shifting replay hashes even when a matchup's `asset_fingerprint` stayed identical.
Combined with three AS3 parity fixes (`FighterMcCtrler::doAction` velocity/cancel reset on `setHitTarget`, `AnimationPlayerState::pending_enter_frame0` on `start_frame`, and `slowDown` across projectiles/assists), Phase 6A-3 bumped `MATCH_STATE_VERSION = 5`:
- Replaced `f.variant_index as u8` in `state_hash()` with load-order-invariant `f.variant_id_hash: u64` (`stable_character_id_hash(&character.id)`), verified invariant across full `11`-variant vs reverse-loaded `2`-variant registries ([tests/phase6a3_tier2_pipeline.rs](../tests/phase6a3_tier2_pipeline.rs)).
- Preserved historical `tests/fixtures/bvn_3600f_replay_fixture.json` (`v3`) and `tests/fixtures/bvn_3600f_replay_fixture_v4.json` (`v4`) untouched on disk; both are strictly rejected by `v5` simulation, config, LAN handshake, ICE/Invite descriptor, Discovery, Lobby, and `Noise_XX` prologue layers.
- Canonical `v5` fixture: `tests/fixtures/bvn_3600f_replay_fixture_v5.json` (`final_sim_hash = 0x533e89b8348f37e3`, `final_checksum = 0x6559168faa11238e6939fdd69657bfb0`).

---

## 2. GGRS `SyncTestSession` Matchup Matrix (`dist = 2, 4, 7`)

| Matchup | Stage / Assists | Verified Result |
| :--- | :--- | :--- |
| `naruto -> naruto_oneTail -> naruto_fourTail` vs `ichigo` | Default Sandbox / `kon`, `uryuu` | `0` desyncs (`dist = 2, 4, 6, 8`) |
| `naruto_fourTail` vs `ichigo_bankai` | `shuangji` / `kon`, `uryuu` | Identical hashes across `dist = 2, 4, 7` |
| `chad` vs `ikkaku` & `chad` vs `chad` | `desert` / `uryuu`, `kon` | Identical hashes across `dist = 2, 4, 7` |
| `deidara_old` vs `naruto` | `shuangji` / `kon`, `uryuu` | Identical hashes across `dist = 2, 4, 7` |
| `killerbee` vs `chad` & `killerbee` vs `killerbee` | `desert` / `uryuu`, `kon` | Identical hashes across `dist = 2, 4, 7` |
| `orochimaru` vs `naruto_fourTail` | `shuangji` / `kon`, `uryuu` | Identical hashes across `dist = 2, 4, 7` |

---

## 3. Dual-Process 3600-Frame Real Socket Runs

- **UDP LAN (`--lan-host` / `--lan-join`, `3600` frames, `input-delay=2`)**:
  - `naruto_fourTail` vs `chad` (`desert`): Host `0x816a9ff5dc93f4a0` == Guest `0x816a9ff5dc93f4a0` == `--lan-ref`, `confirmed = 3601`, `desyncs = 0`, Guest `rollbacks = 7`, `max_dist = 6`.
  - `ikkaku` vs `deidara_old` (`shuangji`): Host `0x400213421a4b9f76` == Guest `0x400213421a4b9f76` == `--lan-ref`, `confirmed = 3601`, `desyncs = 0`, Guest `rollbacks = 7`, `max_dist = 6`.
- **Encrypted `Noise_XX` Internet Invite/Reply (`--internet-invite-host` / `--internet-invite-join`, `3600` frames, `input-delay=2`)**:
  - `killerbee` vs `orochimaru` (`shuangji`): Host `0x98485fbd64dfb65d` == Guest `0x98485fbd64dfb65d` == `--lan-ref`, `confirmed = 3601`, `desyncs = 0`, `dup_entities = false`.
