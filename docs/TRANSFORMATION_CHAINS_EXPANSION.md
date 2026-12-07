# BVN Native Online — Transformation Chains Expansion & Closure Fingerprinting

Implementation of `doWanKai` state cleanup parity, transitive closure fingerprinting, and lazy closure loading across **`11 / 19`** active `doWanKai` edges.

---

## 1. Completed `doWanKai` Edges (`11 / 19` Native)

| Base Character | Target Variant | Phase | Notes |
|---|---|---|---|
| `ichigo` | `ichigo_bankai` | 4B/4D | `万解` |
| `ichigo_bankai` | `ichigo_vizored` | 4D | `万解` |
| `naruto` | `naruto_oneTail` | 4D | `万解` |
| `naruto_oneTail` | `naruto_fourTail` | 6A-3 | `万解` (completes Naruto chain) |
| `naruto_hermit` | `naruto_kurama` | 6A-4.1 | `万解` |
| **`rukia`** | **`rukia_shikai`** | **6A-4.2** | `万解` (`80f` `开场` intro -> `endWanKai` -> `Idle`) |
| **`toushirou`** | **`toushirou_bankai`** | **6A-4.2** | `万解` |
| **`ogihci`** | **`ogihci_bankai`** | **6A-4.2** | `万解` |
| **`ulquiorra`** | **`ulquiorra_resurreccion`** | **6A-4.2** | `万解` |
| **`kenshin`** | **`kenshin_slash`** | **6A-4.2** | `万解` |
| **`sasuke`** | **`sasuke_mantra`** | **6A-4.2** | `万解` (`145` frames / `290` ticks, `doWanKai@1269`) |

---

## 2. AS3 `initMc()` -> `idle()` Cleanup Parity & Round Reset

When `TypedAnimationEvent::DoWanKai` executes ([src/simulation/mod.rs](../src/simulation/mod.rs)):
- Resets `variant_id_hash`, `jump_times_left`, `air_hit_times_left`, `cancel_windows.clear()`, `hit_target_checker = None`, `hit_target_action = None`, `touch_floor_action = None`, `touch_floor_break_act = false`, `is_steel_body = false`, `is_super_steel_body = false`, `is_cross = false`, `is_apply_g = true`, `last_hurt_hit_id = None`, `last_defense_hit_id = None`, `hit_vo_overrides.clear()`, `move_target = None`, and `nested_children.clear()`.
- Launches evolved form's `"开场"` clip (`CharacterMoveState::WanKai`, `is_allow_be_hit = false`) until `EndWanKai` restores `Idle` (`is_allow_be_hit = true`), or enters `"站立"` directly if `"开场"` is absent.
- `RollbackSnapshot` round transitions ([src/netcode/rollback.rs](../src/netcode/rollback.rs)) clear `move_target = None` cleanly.

---

## 3. Transitive Closure Fingerprinting & Lazy Loading

- **`CharacterRegistry::ensure_loaded_closure`** ([src/character/mod.rs](../src/character/mod.rs)) loads `root_id` plus every resolved transitive target from `MatchConfig::collect_required_character_ids`.
- **`compute_config_fingerprint_with_closures`** ([src/config/mod.rs](../src/config/mod.rs)) and **`compute_match_asset_fingerprint_with_closures`** ([src/simulation/mod.rs](../src/simulation/mod.rs)) hash every character in both players' closures (`id`, `gameplay_fingerprint_sha256`).
- Verified in [tests/phase6a4_2_asset_scalability.rs](../tests/phase6a4_2_asset_scalability.rs): tampering ONLY `rukia_shikai/character.json` while `rukia` is untouched is caught immediately (`FingerprintMismatch`), while lazy reverse-order closure loading matches the full `28`-variant registry bit-for-bit.
