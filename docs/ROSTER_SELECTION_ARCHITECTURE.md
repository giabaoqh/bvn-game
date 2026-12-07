# BVN Native Online — Original Roster Selection (`select.xml`) vs Transformation Graph Architecture

Architecture specification separating menu selection visibility (`select.xml`) from runtime `doWanKai` transformation chains ([src/config/mod.rs](../src/config/mod.rs), [src/app_state.rs](../src/app_state.rs), [tests/phase6a3_roster_selection.rs](../tests/phase6a3_roster_selection.rs)).

---

## 1. Why Selection Hierarchy Is Separate from Transformation Graph

Previously, `MenuSelectionSession::build_character_slots` inferred base-roster status purely from `!transform_targets.contains(id)`. That caused three parity errors against BVN 3.5 `imported/assets/config/select.xml`:
1. **Dual-listed characters (`ichigo_bankai`, `naruto_oneTail`)** appeared as `[TRANSFORM VARIANT]` (`is_base_roster = false`), even though `select.xml` puts them directly on the root character-select rows AND inside `ichigo`/`naruto` `moreFighter` submenus.
2. **Legacy `_old` variants (`deidara_old`)** have zero `doWanKai` transforms (`transformations = []`), which falsely promoted them onto the root grid (`[BASE ROSTER]`) and into `Random` even though `select.xml` nests `deidara_old` exclusively under `deidara`'s `moreFighter` submenu.
3. **`Random` / `Random (Bleach)` / `Random (Naruto)`** picked from all loaded variants rather than only root-grid playable candidates.

---

## 2. `RosterSelectRole` Classification (`43` Native Variants)

`classify_select_role(id, summaries)` & `select_xml_submenu_parent(id)` classify every discovered bundle cleanly (updated Phase 6A-4.3 with `"sasuke_susanoo_old" => Some("sasuke_susanoo")` via `select.xml:32` and `"obito_trueColors"` `DualListed` via `select.xml:69,136`; `CharSelectScrollContainer` holds **`46`** cards including `3` deterministic Random slots):

| Role (`RosterSelectRole`) | `is_base_roster` | `Random` Eligible | Native Variants (`43` total) |
| :--- | :--- | :--- | :--- |
| `RootGrid` (`[BASE ROSTER]`) | `true` | `true` | `byakuya`, `chad`, `deidara`, `gin`, `grimmjow`, `ichigo`, `ichigo_zero`, `ikkaku`, `kenshin`, `killerbee`, `kimimaro`, `konan`, `madara`, `naruto`, `naruto_hermit`, `neji`, `obito`, `orochimaru`, `pain`, `renji`, `rukia`, `sakura`, `sasuke`, `toushirou`, `ulquiorra`, `uryuu` (`26`) |
| `DualListed` (`[BASE + SUBMENU]`) | `true` | `true` | `ichigo_bankai` (`ichigo`), `naruto_oneTail` (`naruto`), `obito_trueColors` (`obito`), `ogihci` (`ichigo_zero`), `rukia_shikai` (`rukia`), `sasuke_mantra` (`sasuke`), `toushirou_bankai` (`toushirou`) (`7`) |
| `SubmenuOnly` (`[SUBMENU VARIANT]`) | `false` | `false` | `ichigo_vizored` (`ichigo`), `kenshin_slash` (`kenshin`), `lee_domen` (`lee`), `naruto_fourTail` (`naruto`), `naruto_kurama` (`naruto_hermit`), `ogihci_bankai` (`ogihci`), `ulquiorra_resurreccion` (`ulquiorra`) (`7`) |
| `LegacyOldVariant` (`[LEGACY VARIANT]`) | `false` | `false` | `deidara_old` (`deidara`), `pain_old` (`pain`), `sasuke_susanoo_old` (`sasuke_susanoo`) (`3`) |
| `ExcludedInternal` (`[INTERNAL]`) | `false` | `false` | Excluded (`minato`, `sasuke_susanoo::form_susanoo`) |

- All `43` converted native variants remain explicitly selectable (`selectable: true`) in `CharGridSlot::Character` so players and CLI flags (`--p1 obito`, `--p1 sasuke_susanoo_old`, etc.) can launch every converted form cleanly.
- `resolve_random_character_id` restricts random picks (`random`, `random_bleach`, `random_naruto`) strictly to `RootGrid | DualListed` (`33` variants: `15` Bleach/Guest + `18` Naruto).
- Verification: [tests/phase6a3_roster_selection.rs](../tests/phase6a3_roster_selection.rs), [tests/phase6a4_2_character_batch.rs](../tests/phase6a4_2_character_batch.rs), and [tests/phase6a4_3_roster_selection.rs](../tests/phase6a4_3_roster_selection.rs).
