# BVN Native Online — Tier 3 Character Batch 3 (`28 -> 43` Variants)

Conversion record for all `15` remaining Tier-3 fighters across Batches 3A–3D (`PIPELINE_VERSION = "6A-4.3"`, `MATCH_STATE_VERSION = 8`).

---

## 1. Converted Batches (`15` Fighters -> `43` Total Native Variants)

| Batch | ID | `select.xml` Role | Symbol ID | Clips | Bundle Size (B) | Attackers / Projectiles / Probes | Parity (`unsup`) |
|---|---|---|---|---:|---:|---|---|
| 3A | `gin` | `RootGrid` | `171` | `40` | `3,263,021` | `moveTarget` (`zh10`), `justHit` | `51` (`0`) |
| 3A | `kimimaro` | `RootGrid` | `692` | `46` | `3,304,579` | `zh1atm`, `gutou`, `huanshu`, `setHitTarget` | `48` (`0`) |
| 3A | `konan` | `RootGrid` | `474` | `39` | `3,182,136` | `bsmc` (`bsatm`); visual `zh2mc/aabb/sbsmc` | `40` (`0`) |
| 3A | `madara` | `RootGrid` | `252` | `42` | `85,089,427` | `5` projectiles, `targetInRange`, `justHitToPlay` | `45` (`0`) |
| 3A | `neji` | `RootGrid` | `552` | `39` | `2,691,737` | `zh1atm`, `justHitToPlay` | `50` (`0`) |
| 3A | `sakura` | `RootGrid` | `421` | `44` | `2,681,242` | `4` projectiles, `stone`, `setHitTarget` | `49` (`0`) |
| 3B | `lee_domen` | `SubmenuOnly` (`lee`) | `1154` | `53` | `4,744,415` | `setHitTarget("tz0atm")`, `justHitToPlay` | `57` (`0`) |
| 3B | `pain` | `RootGrid` | `198` | `41` | `10,974,797` | `9` attackers (`zh2`/`zh3` `setHitTarget`), visual `zh20` | `49` (`0`) |
| 3B | `pain_old` | `LegacyOldVariant` (`pain`) | `630` | `40` | `14,348,183` | `man1`, `jiachong`, `moveTarget`, `bs0atm` | `46` (`0`) |
| 3B | `sasuke_susanoo_old` | `LegacyOldVariant` (`sasuke_susanoo`) | `250` | `44` | `15,413,848` | `tianzhao`, `moveTarget`, `kj10atm` | `45` (`0`) |
| 3C | `byakuya` | `RootGrid` | `482` | `40` | `3,640,718` | `liuzhang`, `shijie`, `getTargetSP().actionState == 21` | `41` (`0`) |
| 3C | `ichigo_zero` | `RootGrid` | `197` | `39` | `1,934,836` | `zh1atm`, `doWanKai -> ogihci -> ogihci_bankai` | `42` (`0`) |
| 3C | `uryuu` | `RootGrid` | `294` | `37` | `5,573,157` | `8` projectiles, `jian` (`offset.y=-500`, `applyG`) | `35` (`0`) |
| 3D | `obito` | `RootGrid` | `301` | `41` | `9,945,007` | `zh3mc`, `sbs0ckm` probe (`49` frames), `doWanKai -> obito_trueColors` | `39` (`0`) |
| 3D | `obito_trueColors` | `DualListed` (`obito`) | `12` | `42` | `43,269,283` | `kj2mc`, `bs0ckm` probe (`30` frames), `2070x731` wide atlas page | `45` (`0`) |

---

## 2. Pipeline & Validation Guarantees

- **2x `--force` Reproducibility**: All 4 batches verified bit-for-bit identical SHA-256 across back-to-back `--force` rebuilds (`Batch 3A`: `120` files, `Batch 3B`: `72` files, `ichigo_zero`: `13` files, `byakuya`: `14` files, `uryuu`: `15` files, `Batch 3D`: `83` files).
- **Incremental Skip**: Repeated runs without `--force` report `"built": []`.
- **Full Validation**: `python3 tools/validate_native_assets.py` -> **`43/43` characters OK**, `audio/manifest OK`, `stage:desert OK`, `stage:shuangji OK`, `assist:kon OK`, `assist:uryuu OK`, `ui OK`.
- **Parity Reports**: `generated/reports/<cid>_test_cases.json` and `<cid>_parity_report.json` emitted for all `15` new variants (`unsupported_events_count = 0`; `Original Runtime Comparison Pending`).
