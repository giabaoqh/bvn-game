# BVN Native Online — Full Native Roster Verification Matrix (`64 / 65` Variants)

Authoritative verification inventory across all `65` original playable `fighter.xml` entries, `11` Mosou NPCs, `37` assists (`2` native), `19` stages (`2` native) plus the `Random` selector, `19` `doWanKai` DAG edges, and `2` internal stance swap edges as of **Phase 6A-5.3 (`PIPELINE_VERSION = "6A-5.3"`, `MATCH_STATE_VERSION = 11`)**.

---

## 1. Roster & Transformation Coverage Summary

| Category | Original Count | Native Implemented | Honest Exclusions / Remaining |
| --- | ---: | ---: | --- |
| Tier 1 (`ikkaku`) | `1` | **`1 / 1`** | — |
| Tier 2 | `6` | **`6 / 6`** | `orochimaru::{zzz1,snake}` empty SWF shapes preserved (`PARTIAL`) |
| Tier 3 | `35` | **`35 / 35`** | `deidara::su`, `konan::{zh2mc,aabb,sbsmc}`, `pain::zh20` preserved (`PARTIAL`) |
| Tier 4 Playable Entries | `23` | **`22 / 23`** | `gaara` (`sandMc_entity`) deferred to Phase `6A-5.4`; `kakashi_kamui::{wei,xg1}`, `uryuu_ginreigojiaku::{sumc,wimc2}`, `starrk::{wj,wi}`, `itachi::fenshen0`, `sasuke_susanoo::{susanoo1,xiaoshi,susanoo}` preserved (`PARTIAL`) |
| **Total Playable Variants** | **`65`** | **`64 / 65` (`98.5%`)** | Only **`gaara`** remains unported |
| `ExcludedInternal` Non-Roster Forms | `2` (`minato`, `sasuke_susanoo::form_susanoo`) | `1` internal stance integrated (`form_susanoo`) | Both kept strictly out of selectable roster & `Random` |
| `doWanKai` DAG Edges | `19` | **`19 / 19` (`100%`)** | Verified by `audit_character_roster.py --strict` & rollback suites |
| Internal Stance Swap Edges (`2 <-> 3`) | `2` | **`2 / 2` (`100%`)** | `sasuke_susanoo` internal frame toggle verified under GGRS |

---

## 2. Verification & Policy Guardrails Verified in Phase 6A-5.3

- **All `64` Character Smoke Tests**: [tests/phase6a5_3_character_batch.rs](../tests/phase6a5_3_character_batch.rs) runs 240-frame dual-run deterministic verification on every single native bundle (`0` state-hash divergences).
- **Asset Schema Integrity**: `.venv/bin/python tools/validate_native_assets.py` -> **`70 / 70 OK`** (`64` characters + `1` audio manifest + `2` stages + `2` assists + `1` UI manifest).
- **No Unbounded Leak**: [tests/phase6a5_3_rollback.rs](../tests/phase6a5_3_rollback.rs) cycles metadata discovery & closure loading across all `64` variants cleanly with `fds_end <= fds_start + 4`; `--perf-profile` keeps `fds_start = 21 -> fds_end = 21`.
- **Honest Parity Status**: Zero native bundles claim Flash Original Runtime Comparison (`PENDING` by `AGENTS.md`); known empty SWF attacker dictionaries keep `PARTIAL` disclosures honestly surfaced in `app_state.rs` and `generated/reports/`.

## Ma trận headless của Phase 6A-5.4

Lượt kiểm thử mới bao phủ 4.096 cặp native ở mỗi độ dài 300, 1.800 và 3.600 frame. Kết quả theo từng slot P1/P2, checksum và tình trạng các cặp thiếu bundle nằm trong báo cáo ma trận. [Ma trận đối kháng](FULL_ROSTER_MATCHUP_MATRIX.md) · [Kiểm toán Phase 6A-5.4](PHASE6A_5_4_AUDIT.md)
