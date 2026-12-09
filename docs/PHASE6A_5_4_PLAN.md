# BVN Native Online — Phase 6A-5.4 Plan (`65 / 65` Tier-4 Completion & Full Roster Verification)

Final pre-6B character milestone completing the sole remaining original playable entry (`gaara`) and full-roster verification across all `65 / 65` playable fighters.

---

## 1. Remaining Scope (`1` Playable Fighter + `addAttacker` Audit)

1. **`gaara` (`sandMc_entity` Subsystem)**:
   - Reverse-engineer `gaara.swf` sand entity / dynamic child (`sandMc`) behavior, deterministic lifecycle, and hitbox/sensor rules; extract, build, bit-identity verify, and promote **`gaara`** (raising native roster **`64 -> 65 / 65` playable entries** and enabling legacy submenu parent `gaara -> gaara_old`).
2. **Remaining `addAttacker` Partial Disclosure Review**:
   - Audit every remaining `Partial` attacker case (`orochimaru`, `deidara`, `konan`, `pain`, `kakashi_kamui`, `uryuu_ginreigojiaku`, `starrk`, `itachi`, `sasuke_susanoo`) against AS3 attacker scripts to separate true sensor-only / visual-only attackers cleanly from genuine SWF missing-shape cases.
3. **Excluded Internal Boundary Guardrails**:
   - Verify `minato` (unlinked `fighter/minato.swf`) and `sasuke_susanoo::form_susanoo` stay strictly outside playable `RootGrid`, `Random`, and standalone `CharacterRegistry` entries while full `65 / 65` roster verification runs end-to-end across GGRS SyncTest & dual-process UDP LAN / Encrypted P2P.
4. **Handoff to Phase 6B (Full Maps & Assists)**:
   - Interactive `moreFighter` tray UI, remaining `18` stages (`20` `map.xml` total), and remaining `35` assists (`37` `assist.xml` total).
