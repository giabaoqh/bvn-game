# BVN Native Online — Tier 4 Character Batch 2 (`50 -> 55` Variants + `19/19` `doWanKai`)

Hồ sơ chuyển đổi cho đợt 2 gồm **`5` biến thể Tier-4 chưa port** (`kakashi`, `kakashi_kamui`, `karin`, `uryuu_ginreigojiaku`, `yoruichi`) cùng bản sửa parity `naruto::hurtFly` (`PIPELINE_VERSION = "6A-5.2"`, `MATCH_STATE_VERSION = 10`).

---

## 1. Danh sách `5` Biến thể Mới & Cập nhật `naruto` (`50 -> 55`)

| ID | `select.xml` Role | Symbol ID | Frames | Clips | Skills | Bundle Size (B) | Projectiles / Attackers | Cơ chế Tier-4 Chính | Parity Checks (`unsup`) |
|---|---|---:|---:|---:|---:|---:|---|---|---|
| `kakashi` | `RootGrid` | `1131` | `1497` | `45` | `27` | `4,929,274` | `projs: tzatm, zh1atm, zh12atm`; `atks: dog1, shuilong, shenwei` | `getAttacker("dog1")`, `TargetIsInAir`, `shenwei` `justHit("cbs1") -> setTargetApplyG`, cạnh `kakashi -> kakashi_kamui` | `40` (`0`) |
| `kakashi_kamui` | `SubmenuOnly` (`kakashi`) | `659` | `1623` | `50` | `38` | `7,469,890` | `projs: tzatm, tz2atm, fake, zh1atm, zh12atm`; `atks: wei, xg1, gou, xf` (`wei`/`xg1` Partial SWF) | `parent.yh` (`switch`), `--parent.dist`, `MoveOnceScaledVar` (`(dist * 20)/3` & `* -1`), `setHurtAction` | `99` (`0`) |
| `karin` | `RootGrid` | `201` | `1268` | `40` | `26` | `2,621,837` | `projs: tzatm, zh1atm, zh11atm, zh3atm`; `atks: zzz, zzz2` | `setAllAct()`, `loops < 10`, attacker `setCrossMap`/`stop`/`moveToTarget(0)`, `addHpPercent(0.03)` | `39` (`0`) |
| `uryuu_ginreigojiaku` | `SubmenuOnly` (`uryuu`) | `81` | `1440` | `47` | `32` | `4,975,986` | `projs: tkatm, k1atm, k2atm, k3atm, k32atm, k31atm, zh1atm`; `atks: kumc, sumc, wimc, wimc2` (`sumc`/`wimc2` Partial SWF) | `stopFollowTarget`, `Loop_num`, `TargetQiCmp` + `AddTargetQi`/`TransferTargetQiToSelf`, `DefineHitVo("zh2")` | `111` (`0`) |
| `yoruichi` | `RootGrid` | `533` | `1516` | `51` | `31` | `4,685,751` | `projs: tkxatm, kj1atm, sh22atm, cbsatm`; `atks: shunhong, feng` | `speedUp(1.5, 12)` (`720` ticks), `speedbuff`, `FighterEnergyCmp` / `AddEnergy`, `movePercent(1.6 + 13.5/speed, 0)` | `90` (`0`) |
| `naruto` *(cập nhật)* | `RootGrid` | `1732` | `1444` | `46` | `31` | `4,971,982` | `projs: zh1atm, zh2atm`; `atks: fenshen, fenshen2, fensheng, lxw` | Vá parity `hurtFly(-15, -5)` (`as3_action_state = 22` + tách sàn `vy < 0`) | `47` (`0`) |

---

## 2. Hoàn thiện `19/19` Cạnh Biến hình (`doWanKai`) & Nhóm Chuyển tiếp

- **Tổng biến thể native**: **`50 -> 55`** (`58` ô trong `MenuSelectionSession` gồm `55` nhân vật + `3` Random; `13/25` Tier-4 forms đã native).
- **`doWanKai` hoạt động native**: **`17/19 -> 19/19` (100%)** nhờ bổ sung **`kakashi -> kakashi_kamui`** và **`uryuu -> uryuu_ginreigojiaku`**. `validate_transformation_targets_strict()` trên `generated/characters` hoàn tất `Ok(())` không còn cảnh báo thiếu đích biến hình.
- **Loại trừ giữ nguyên**: `minato` (unlinked SWF) và `sasuke_susanoo::form_susanoo` (internal stance) giữ `ExcludedInternal`.
- **Hoãn sang Phase `6A-5.3` (`9` form)**: `gaara_old`, `itachi`, `jiraiya`, `juggo`, `mayuri`, `soifon`, `starrk`, `temari` (dùng nền tảng `getAttacker`/`targetPhysics` vừa xây dựng trong `6A-5.2`).
- **Hoãn sang Phase `6A-5.4` (`4` form)**: `gaara` (`sandMc`), `sasuke_susanoo` + `form_susanoo` (`main_mc_gotoAndStop`), cùng `minato` (`ExcludedInternal`).
- Toàn bộ `5` bundle Batch 2 + `naruto` đạt SHA-256 bit-identical qua 2 lần `--force`, `validate_native_assets.py` **`61/61 OK`**, và **`0` unsupported events** trên báo cáo parity (`generated/reports/<cid>_parity_report.json`), `Original Runtime Comparison Pending` theo `AGENTS.md`.
