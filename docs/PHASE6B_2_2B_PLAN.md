# Phase 6B-2.2b Preparation Plan — Child Attackers & Projectiles (`24 -> 31 / 37` Assists)

Following Phase 6B-2.2a (`24 / 37` native assists), [generated/catalog/assist_dependency_plan.json](file:///home/giabaoqh/Projects/bvn-native/generated/catalog/assist_dependency_plan.json) records **`13` remaining blocked playable assists** (`7` targeted for **6B-2.2b**, `6` deferred to **6B-2.2c**). Do NOT implement Batch 2b/2c inside Phase 6B-2.2a.

## Batch 2b Targets (`7` Assists -> Projected `31 / 37`)

Verified bytecode blockers from `assist_dependency_plan.json`:
1. **`soifon`** (`['api:addAttacker']`): spawn assist-owned child attacker (`AssistAttacker` lifecycle, collision & removal).
2. **`rangiku`** (`['api:addAttacker']`): spawn assist-owned child attacker.
3. **`madara`** (`['api:addAttacker']`): spawn assist-owned child attacker.
4. **`shikamaru`** (`['api:addAttacker']`): spawn assist-owned child attacker.
5. **`tenten`** (`['api:fire']`): assist projectile emission (`AssisiterCtrler.fire`).
6. **`gaara`** (`['api:addAttacker', 'api:set:judge']`): assist-owned child attacker + local state flag property `judge`.
7. **`sai`** (`['api:addAttacker', 'api:speedUp']`): assist-owned child attacker + `FighterBuffCtrler.speedUp` on owner.

## Remaining Deferred for Batch 2c (`6` Assists -> `37 / 37`)
- **`orihime`** (`['api:checkHitOwner', 'conditional_runtime_branch']`)
- **`yamamoto`** (`['api:checkHitOwner', 'conditional_runtime_branch']`)
- **`byakuya`** (`['api:addAttacker', 'api:getCtrler', 'api:getTargetState', 'api:set:judge', 'conditional_runtime_branch']`)
- **`temari`** (`['api:Fuuton', 'api:setCross', 'api:speedUp', 'conditional_runtime_branch']`)
- **`itachi`** (`['api:addAttacker', 'api:getCtrler', 'api:getHitVO', 'api:getTargetSP', 'conditional_runtime_branch']`)
- **`yoruichi`** (`['api:getCtrler', 'api:moveOnce', 'api:speedUp']`)

## Required Engine & Pipeline Work for 6B-2.2b
1. Extend `AssistEntityState` / `SkillEntityState` ownership so an assist can spawn deterministic assist-owned `Bullet` (`fire`) and `FighterAttacker` (`addAttacker`) entities with rollback-safe lifetime cleanup when the assist or round ends.
2. Add bounded owner `speedUp` buff (`sai`) and safe assist local flag handling (`gaara` `judge`) if runtime-verified non-conditional.
3. Extend `tools/assist_abc.py` & `tools/extract_assists.py` to decode nested `DefineSprite` bullets/attackers inside `fighter/fz/*.swf` and pack deterministic child atlases + HitVOs.
4. Preserve `V14` / version cleanly if `SkillEntityState` or `AssistEntityState` schema changes incompatibly.
