# BVN Native Online — Tier 3 Character Batch 2 (`16 -> 28` Native Variants)

Pipeline conversion record for Phase 6A-4.2 (`PIPELINE_VERSION = "6A-4.2"`).

---

## 1. Converted Batch (`6` Transformation Pairs = `12` Variants)

| ID | SWF | Sprite | Select Role | Bytes | Clips | Cases | Unsupported | Port Doc |
|---|---|---|---|---:|---:|---:|---:|---|
| `rukia` | `rukia.swf` | `686` | `RootGrid` | `1,603,012` | `37` | `36` | `0` | [RUKIA_NATIVE_PORT.md](./RUKIA_NATIVE_PORT.md) |
| `rukia_shikai` | `rukia.swf` | `917` | `DualListed` | `5,139,463` | `40` | `55` | `0` | [RUKIA_SHIKAI_NATIVE_PORT.md](./RUKIA_SHIKAI_NATIVE_PORT.md) |
| `toushirou` | `toushirou.swf` | `522` | `RootGrid` | `2,651,198` | `38` | `45` | `0` | [TOUSHIROU_NATIVE_PORT.md](./TOUSHIROU_NATIVE_PORT.md) |
| `toushirou_bankai` | `toushirou.swf` | `670` | `DualListed` | `7,403,604` | `42` | `42` | `0` | [TOUSHIROU_BANKAI_NATIVE_PORT.md](./TOUSHIROU_BANKAI_NATIVE_PORT.md) |
| `ogihci` | `ichigo_zero.swf` | `680` | `DualListed` | `5,181,584` | `43` | `53` | `0` | [OGIHCI_NATIVE_PORT.md](./OGIHCI_NATIVE_PORT.md) |
| `ogihci_bankai` | `ichigo_zero.swf` | `557` | `SubmenuOnly` | `2,895,223` | `43` | `46` | `0` | [OGIHCI_BANKAI_NATIVE_PORT.md](./OGIHCI_BANKAI_NATIVE_PORT.md) |
| `ulquiorra` | `ulquiorra.swf` | `303` | `RootGrid` | `3,132,415` | `39` | `38` | `0` | [ULQUIORRA_NATIVE_PORT.md](./ULQUIORRA_NATIVE_PORT.md) |
| `ulquiorra_resurreccion` | `ulquiorra.swf` | `367` | `SubmenuOnly` | `3,556,086` | `40` | `42` | `0` | [ULQUIORRA_RESURRECCION_NATIVE_PORT.md](./ULQUIORRA_RESURRECCION_NATIVE_PORT.md) |
| `kenshin` | `kenshin.swf` | `845` | `RootGrid` | `4,263,816` | `41` | `36` | `0` | [KENSHIN_NATIVE_PORT.md](./KENSHIN_NATIVE_PORT.md) |
| `kenshin_slash` | `kenshin.swf` | `1191` | `SubmenuOnly` | `6,124,195` | `49` | `59` | `0` | [KENSHIN_SLASH_NATIVE_PORT.md](./KENSHIN_SLASH_NATIVE_PORT.md) |
| `sasuke` | `sasuke.swf` | `2` | `RootGrid` | `5,183,896` | `53` | `70` | `0` | [SASUKE_NATIVE_PORT.md](./SASUKE_NATIVE_PORT.md) |
| `sasuke_mantra` | `sasuke.swf` | `823` | `DualListed` | `3,256,663` | `36` | `43` | `0` | [SASUKE_MANTRA_NATIVE_PORT.md](./SASUKE_MANTRA_NATIVE_PORT.md) |

---

## 2. Determinism & Pipeline Verification

- **2x `--force` Rebuilds**: All 6 pairs (`12` variants) verified **100% SHA-256 bit-identical** across consecutive `--force` rebuilds.
- **Incremental Caching**: Subsequent `build_pipeline.py` without `--force` reports `"built": []` cleanly on all pairs and `ui:assets`.
- **Bundle & Roster Validation**: `validate_native_assets.py` reports **`34/34 OK`** (`28` characters + `audio/manifest` + `2` stages + `2` assists + `ui`), and `audit_character_roster.py --strict` reports `native_implemented_variants = 28`.
- **UI Mapping Updates**: Added `"sasuke_mantra" => Some("sasuke")` in `select_xml_submenu_parent` ([src/config/mod.rs](../src/config/mod.rs)) and English ASCII display names for all 12 fighters in `sanitize_ui_name` ([src/ui/mod.rs](../src/ui/mod.rs)).
