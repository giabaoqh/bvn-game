# Assist Animation Transitions & `gotoAndPlay` System

Evidence: [exported/main/scripts/net/play5d/game/bvn/fighter/ctrler/AssisiterCtrler.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/fighter/ctrler/AssisiterCtrler.as#L198-L201), [exported/main/scripts/net/play5d/game/bvn/fighter/Assister.as](file:///home/giabaoqh/Projects/bvn-native/exported/main/scripts/net/play5d/game/bvn/fighter/Assister.as#L112-L163).

## Original AS3 Semantics
- `AssisiterCtrler.gotoAndPlay(target)` delegates to `Assister.gotoAndPlay(param1)`: `_mainMc.gotoAndStop(param1); _isRenderMainAnimate = true;`.
- `target` resolves either a MovieClip frame label (`"act1"`, `"attack2"`, `"atm"`) or a 1-based frame index.
- Used cleanly in Batch 2a by `ichigo_hollow` (f47 `gotoAndPlay("act1")` -> frame `69`, skipping dead frames `56..68`), `nemu` (f65 `gotoAndPlay("attack2")` -> frame `75`, skipping `f72` early finish), and `minato` (f60 `gotoAndPlay("atm")` -> frame `128`).

## Native Implementation
- [tools/extract_assists.py](file:///home/giabaoqh/Projects/bvn-native/tools/extract_assists.py): extracts `labels: BTreeMap<String, u32>` from `SwfDocument` root `main_mc` sprite and fails extraction if any `gotoAndPlay` target does not resolve to `1..=total_frames` or a label. `labels` is folded into `gameplay_fingerprint_sha256` whenever non-empty.
- [src/assist/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/assist/mod.rs): `AssistDef::resolve_frame_target` validates and resolves labels and numeric frames at bundle load time.
- [src/simulation/mod.rs](file:///home/giabaoqh/Projects/bvn-native/src/simulation/mod.rs): inside `MatchSimState::step_assists` (`anim_tick == 0`), `"gotoAndPlay"` sets `a.anim_frame = target_f` (or marks removal when `target_f >= a.total_frames`), sets `jumped = true`, breaks out of remaining events on the source frame, and skips the trailing `anim_frame += 1` so the destination frame displays and executes deterministically without duplicate entry events or unbounded loops.

## Verification
- Tested in [tests/phase6b2_2a_assists.rs](file:///home/giabaoqh/Projects/bvn-native/tests/phase6b2_2a_assists.rs) and [tools/test_phase6b2_2a.py](file:///home/giabaoqh/Projects/bvn-native/tools/test_phase6b2_2a.py).
