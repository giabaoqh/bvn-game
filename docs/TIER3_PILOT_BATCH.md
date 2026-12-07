# BVN Native Online — Phase 6A-4.1 Tier 3 Pilot Batch (`5` Variants)

Summary of the **5 unblocked Tier-3 pilot variants** converted and promoted natively in Phase 6A-4.1, expanding the native playable roster from `11 -> 16` variants (`12` root/dual + `3` submenu transformations + `1` legacy `_old`).

---

## 1. Pilot Batch Metrics & Parity Reports

| Variant ID | `select.xml` Role | SWF / Sprite | Clips / Files / Bytes | Mechanics Exercised | SHA-256 (16-char prefix) | Doc |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`deidara`** | `RootGrid` (`moreFighter="deidara_old"`) | `deidara.swf` / `209` | `40` / `17` / `7,202,416` B | `setBishaAIR`, `4` proj, `8` atk (`su` empty SWF shape disclosed) | `6ec623dac517a55c` | [DEIDARA_NATIVE_PORT.md](./DEIDARA_NATIVE_PORT.md) |
| **`grimmjow`** | `RootGrid` | `grimmjow.swf` / `553` | `41` / `14` / `3,476,843` B | `targetInRange([0,1000])`, `招3MISS`, `setBishaAIR` | `21a5bd4b7f2b2082` | [GRIMMJOW_NATIVE_PORT.md](./GRIMMJOW_NATIVE_PORT.md) |
| **`naruto_hermit`** | `RootGrid` (`moreFighter="naruto_kurama"`) | `naruto_hermit.swf` / `526` | `47` / `17` / `9,271,451` B | `justHit`, `getTargetState`, `kbsmc`, `doWanKai -> naruto_kurama` | `b4b28216b2060ba7` | [NARUTO_HERMIT_NATIVE_PORT.md](./NARUTO_HERMIT_NATIVE_PORT.md) |
| **`naruto_kurama`** | `SubmenuOnly` (`naruto_hermit`) | `naruto_hermit.swf` / `775` | `46` / `20` / `10,761,455` B | `doWanKai` target form (`RootGrid`/`SubmenuOnly` fixed per `select.xml:71`) | `9f4a577376bd1448` | [NARUTO_KURAMA_NATIVE_PORT.md](./NARUTO_KURAMA_NATIVE_PORT.md) |
| **`renji`** | `RootGrid` | `renji.swf` / `229` | `37` / `14` / `3,185,035` B | `getTargetState() == 21 -> 上必杀2`, `dao` attacker | `6fa9449cf19d4928` | [RENJI_NATIVE_PORT.md](./RENJI_NATIVE_PORT.md) |

All 5 pilots verified **SHA-256 bit-identical** across 2x `--force` rebuilds, skipped cleanly (`"built": []`) on incremental runs, passed `tools/validate_native_assets.py` (`22/22 OK`), and generated clean parity reports (`0` unsupported events; `Original Runtime Comparison Pending`). Total `generated/characters/` footprint = `61M`, total `generated/` = `98M`.

---

## 2. Pilot Selection Rationale (`gin` Excluded Honestly)

`gin` was evaluated during FFDec export and excluded from the pilot batch after script/ABC inspection confirmed it invokes `moveTarget` (continuous opponent-tracking controller outside Phase 6A-4.1 scope), whereas `deidara`, `grimmjow`, `naruto_hermit`, `naruto_kurama`, and `renji` require **zero** unimplemented Tier-4 APIs.
