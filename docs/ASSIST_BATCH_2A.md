# Phase 6B-2.2a Assist Batch 2a (`14 -> 24 / 37` Native Assists)

All `10` planned Batch-2a assists from [docs/PHASE6B_2_2_PLAN.md](file:///home/giabaoqh/Projects/bvn-native/docs/PHASE6B_2_2_PLAN.md) were decoded strictly from AVM2 bytecode (`tools/assist_abc.py`), converted via atomic staging (`tools/extract_assists.py`), verified `2×` SHA-256 bit-identical (`40/40` files, `0` diffs), and passed `3,120 / 3,120` Fighter×Assist×Slot + `456 / 456` Assist×Stage matrix checks (`examples/assist_matrix.rs`).

| Assist ID | Original Name | Sprite / Frames | New 6B-2.2a Mechanics Exercised | Atlas Pages / Bytes | Matrix (`130` F×A, `19` A×S) | Doc |
|---|---|---:|---|---:|---|---|
| `ichigo_hollow` | 黑崎·一护 牛头 | `40` / `97` | `gotoAndPlay("act1" -> 69)` | `1` / `100,873` B | `130 PASS` / `19 PASS` | [ASSIST_ICHIGO_HOLLOW_NATIVE_PORT.md](ASSIST_ICHIGO_HOLLOW_NATIVE_PORT.md) |
| `yachiru` | 草鹿·八千流 | `36` / `99` | `setHitTarget("atm0", "攻击2")`, `defenseUp(0.3, 4)`, `setDirectToTarget()` | `1` / `55,013` B | `130 PASS` / `19 PASS` | [ASSIST_YACHIRU_NATIVE_PORT.md](ASSIST_YACHIRU_NATIVE_PORT.md) |
| `nemu` | 涅·音梦 | `35` / `101` | `setHitTarget("atm0", "攻击2")`, `gotoAndPlay("attack2" -> 75)`, `setDirectToTarget()` | `1` / `30,293` B | `130 PASS` / `19 PASS` | [ASSIST_NEMU_NATIVE_PORT.md](ASSIST_NEMU_NATIVE_PORT.md) |
| `ikkaku` | 斑目·一角 | `10` / `105` | `justHit("atm2", "攻击2", false)` (`-> 58`) | `1` / `517,736` B | `130 PASS` / `19 PASS` | [ASSIST_IKKAKU_NATIVE_PORT.md](ASSIST_IKKAKU_NATIVE_PORT.md) |
| `tsunate` | 纲手 | `107` / `79` | `addHp(ADD_HP=7.5)` × `8` (`+60` HP total) | `1` / `71,037` B | `130 PASS` / `19 PASS` | [ASSIST_TSUNATE_NATIVE_PORT.md](ASSIST_TSUNATE_NATIVE_PORT.md) |
| `tsuchikage` | 大野木 | `77` / `66` | `defenseUp(0.3, 5)` (`30%`, `300` ticks) | `1` / `221,765` B | `130 PASS` / `19 PASS` | [ASSIST_TSUCHIKAGE_NATIVE_PORT.md](ASSIST_TSUCHIKAGE_NATIVE_PORT.md) |
| `minato` | 波风·水门 | `89` / `170` | `justHit("atm2", "attack2", false)`, `gotoAndPlay("atm" -> 128)` | `1` / `243,553` B | `130 PASS` / `19 PASS` | [ASSIST_MINATO_NATIVE_PORT.md](ASSIST_MINATO_NATIVE_PORT.md) |
| `kimimaro` | 君麻吕 | `31` / `126` | `setHitTarget("atm0", "动作2")` (`-> 66`) | `1` / `443,140` B | `130 PASS` / `19 PASS` | [ASSIST_KIMIMARO_NATIVE_PORT.md](ASSIST_KIMIMARO_NATIVE_PORT.md) |
| `sakura` | 春野·樱 | `86` / `78` | `setHitTarget("atm0", "hit")` (`-> 52`) | `1` / `11,033` B | `130 PASS` / `19 PASS` | [ASSIST_SAKURA_NATIVE_PORT.md](ASSIST_SAKURA_NATIVE_PORT.md) |
| `shishio` | 志志雄·真实 | `63` / `113` | `setHitTarget("atm0", "攻击2")` (`-> 65`), `attackUp(0.1, 5)` miss branch | `1` / `910,235` B | `130 PASS` / `19 PASS` | [ASSIST_SHISHIO_NATIVE_PORT.md](ASSIST_SHISHIO_NATIVE_PORT.md) |

- All `13` Batch-2b/2c assists (`byakuya`, `gaara`, `itachi`, `madara`, `orihime`, `rangiku`, `sai`, `shikamaru`, `soifon`, `temari`, `tenten`, `yamamoto`, `yoruichi`) stay strictly blocked and absent from `AssistRegistry`.
