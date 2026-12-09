# BVN Native Online — AS3 Conditional Event Extraction & Runtime

Architecture of the structured ActionScript 3 conditional event AST parser ([tools/extract_animations.py](../tools/extract_animations.py), updated to `PIPELINE_VERSION = "6A-5.3"`), JSON schema validator ([tools/validate_native_assets.py](../tools/validate_native_assets.py)), and bounded deterministic evaluator ([src/assets.rs](../src/assets.rs), [src/simulation/mod.rs](../src/simulation/mod.rs)).

---

## 1. Decompiler Obfuscation & AST Parsing (`extract_animations.py`)

Real FFDec frame scripts frequently use AVM2 control-flow obfuscation (`var _locN_:Boolean = false; ...`), stack temporaries (`§§push(cond); if(§§pop())`), local boolean caching (`this.justHit = ...; if(this.justHit)`), `switch(parent.yh)`, and nested `else if` / `else` chains. The extractor handles these systematically:
1. **Brace-Walking Control Flow & `switch`**: parses `if (<cond>) { ... } else if (<cond2>) { ... } else { ... }` and `switch (parent.yh) { case K: ... }` into positive `ConditionExpr` nodes and negated `Not(...)` fallback branches.
2. **Dead-Code Decoy Filtering**: resolves deterministic constant boolean locals / comparisons so unreachable obfuscator branches (including decoys splitting stack pushes across a frame) do not pollute extracted events.
3. **Stack-Normalized Expressions & Trailing LIFO Matching**: folds `§§push(expr); if (§§pop())`, multi-push `§§push(lhs); §§push(rhs); §§pop() == §§pop()`, `var _locN_ = int(loops + 1)` local variable bindings, and trailing LIFO stack pops when multiple calls share a frame.

---

## 2. Typed Schema & Bounded Rollback Evaluation

- **`ConditionExpr` Variants (`src/assets.rs`)**:
  - `JustHit { hit_id, include_defense }`
  - `TargetInRange { x_min_fp, x_max_fp, y_min_fp, y_max_fp }`
  - `TargetStateCmp { op: CmpOp, value: i32 }` *(covers `getTargetState()` and `getTargetSP().actionState`)*
  - `FighterHpCmp { op: CmpOp, value: i32 }` *(covers `self.hp` / `$fighter_ctrler.hp` predicates such as `lee` `超必杀` `>= 300`, added in Phase 6A-5.1)*
  - `FighterEnergyCmp { op: CmpOp, value_fp: i32 }` *(covers `.energy` comparisons in Phase 6A-5.2)*
  - `TargetQiCmp { op: CmpOp, value: i32 }` *(covers `getTargetSP().qi` comparisons in Phase 6A-5.2)*
  - `TargetIsInAir`, `HasAttacker { name }`, `SpeedBuffActive`, `VarCmp { name, op, value }` *(Phase 6A-5.2)*
  - `FighterEnergyOverload`, `FighterIsInAir`, `FighterSpeedCmp { op, value_fp }`, `FighterBeHit`, `OwnerActionStateCmp { op, value }` *(Phase 6A-5.3)*
  - `Not { expr }`, `And { exprs }`, `Or { exprs }`
  - `UnknownUnsupported { raw: String }` *(honestly rejects unparsed conditionals without silent defaults; `0` occurrences across all converted Batch-3 bundles & internal stances)*
- **Depth Safety (`src/simulation/mod.rs`)**: recursive `eval_fighter_condition_with_entities` enforces `MAX_CONDITION_EVAL_DEPTH = 16`, guaranteeing cycle-free deterministic evaluation during frame execution and GGRS rollback resimulations ([tests/phase6a4_1_conditional_events.rs](../tests/phase6a4_1_conditional_events.rs), [tests/phase6a5_2_attacker_queries.rs](../tests/phase6a5_2_attacker_queries.rs), [tools/test_phase6a5_2.py](../tools/test_phase6a5_2.py)).
