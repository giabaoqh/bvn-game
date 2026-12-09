# BVN Native Online — Phase 6A-5.3 Audit & Dependency Reconciliation

Baseline audit for **Phase 6A-5.3 (`PIPELINE_VERSION = "6A-5.3"`, `MATCH_STATE_VERSION = 11`)**, reconciling all `25` Tier-4 forms against the `65` original playable roster entries (`67` audited forms), verifying Phase 6A-5.2 regressions, and establishing canonical replay compatibility.

---

## 1. Tier-4 & Roster Reconciliation (`55 -> 64` Native Playable Variants)

| Metric | Phase 6A-5.2 | Phase 6A-5.3 |
| --- | ---: | ---: |
| Original playable `fighter.xml` entries | `65` | `65` |
| Audited AS3 action forms (`mechanics_matrix.json`) | `67` | `67` |
| Native playable bundles (`generated/characters/`) | `55` | **`64`** |
| Remaining unported playable entry | `10` | **`1`** (`gaara`, blocked on `sandMc_entity`) |
| Tier-3 native forms | `35 / 35` | **`35 / 35`** |
| Tier-4 native forms (including internal stance `form_susanoo`) | `13 / 25` | **`22 / 25`** (`naruto` + 7 B1 + 5 B2 + 9 B3) |
| Native `doWanKai` DAG edges | `19 / 19` | **`19 / 19` (`100%`)** |
| Native internal reversible stance edges (`sasuke_susanoo <-> form_susanoo`) | `0 / 2` | **`2 / 2` (`100%`)** |
| Combat API Coverage (`46` tracked APIs) | `41S / 2P / 3U` | **`45S / 1P / 0U`** |

- **Roster Boundaries Preserved Strictly**:
  - `sasuke_susanoo` classifies directly as `RosterSelectRole::RootGrid` per [select.xml:32](../imported/assets/config/select.xml#L32) (`<item moreFighter="sasuke_susanoo_old">sasuke_susanoo</item>`), fixing a stale `SubmenuOnly` mapping in [src/config/mod.rs](../src/config/mod.rs).
  - `sasuke_susanoo::form_susanoo` (`main_mc` frame `3`, sprite `807`) is packed inside `sasuke_susanoo/internal_stances.json` (`ExcludedInternal` standalone, never listed in playable roster or `Random`).
  - `minato` remains an unlinked SWF (`ExcludedInternal`), never selectable.
  - `gaara` remains unported (`BLOCKED_DEPENDENCY`: `sandMc_entity`), queued cleanly for **Phase 6A-5.4**.

---

## 2. Phase 6A-5.2 Baseline Audit & Fixes

1. **`moveToTarget` Partial -> Supported (`45S / 1P / 0U`)**: Audited remaining attacker/fighter `moveToTarget` call sites, fixed obfuscated `var _temp_N = <rhs>` / `{ ("§§pop()"): null }` argument resolution and `"x".addAttacker("prop", {(val): null})` extraction (`gaara_old@270`, `itachi@861`) in [tools/extract_animations.py](../tools/extract_animations.py).
2. **`CancelWindows::defense` & `CancelWindows::move_cancel` (`itachi::招2`)**: Added `TypedAnimationEvent::SetDefense` (`FighterMcCtrler.as:298`) and `TypedAnimationEvent::SetMove` (`FighterMcCtrler.as:282`, used at `itachi` frame `508`), wiring explicit cancel checks in `render_floor_action` ([src/simulation/mod.rs](../src/simulation/mod.rs)) rather than ignoring `mc_ctrler.setMove()`.
3. **`this.justHit` Cross-Frame Carry vs Step-1 Emission**: `parse_timeline_events` persists `this.justHit` assignments cleanly while preserving `TypedAnimationEvent::JustHit` emission on non-pushed RHS assignments (`test_phase6a4_1.py` compatibility).
4. **`audit_character_roster.py` Stance Target Closure**: Recognized `owner/internal_stances.json` entries for `native_supported_edges` (`21/21`) and `missing_target_bundles_for_native_chars = []` without conflating internal stances with `64` playable character variants.

---

## 3. Canonical V11 Replay Fixture & Snapshot Accounting

- Historical replay fixtures `v3` through `v10` remain byte-identical and cleanly rejected when verified under `MATCH_STATE_VERSION = 11` (`fixture sim_version N != local 11`).
- Locked **`tests/fixtures/bvn_3600f_replay_fixture_v11.json`**:
  - `final_sim_hash`: `0x7163aa056e92f1e2`
  - `final_checksum`: `0xc08c049d8ab3d060942780789829523d`
  - Release `--synctest` hash: `0x95522eb28e448a04` (`distances = 2, 4, 6, 8`)
  - Release Snapshot Accounting (`RollbackSnapshot`): `snap_struct_bytes = 1904 B`, `snap_heap_est_bytes = 153 B` (up to `340 B` during active entities), `snap_serialized_json_bytes = 4529 B` (`5160 B` in `--synctest`).
