# Experimental Boolean matrix levels

This prototype retains the existing selected-root matrix evaluator by default. An explicit prover-only setting can instead evaluate the complete Boolean local-root group by a private graph-derived level plan. The native and slot groups and their outer loop remain serial. This is separate from the unadopted outer matrix-group scheduling experiment.

The plan contains ordered root IDs (including repeats), the exact dependency closure grouped by level with ascending IDs inside each level, interned suffix descriptors, and flat suffix-factor occurrence IDs. It contains no challenge-dependent weights, selected component mask, witness, transcript or numeric node values. It is constructed only from the validated immutable graph/directory and is omitted from serialization together with the runtime mode. Its cache cannot be injected by callers.

Each evaluation validates rank, roots and point coverage before dispatch, creates fresh suffix equality weights, and allocates one values array through the largest used ID. For each level it reads completed children, evaluates nodes through ordered `parallel::map_collect`, then scatters results serially after the collection barrier. Levels with fewer than 96 nodes are serial. The serial control uses the same plan, factors and node arithmetic without pool dispatch. Only the widest level's temporary results are live; no second complete numeric graph is retained.

The correctness argument is induction on levels. Constant, alias, split and ordered Sum evaluation preserves the original arithmetic; factor IDs preserve each Sum edge's original factor order. Each level reads precisely its completed children, so its node values equal the original evaluation. Returning the original ordered root list preserves multiplicity. Boolean matrix values are projected back to the selected directory entries before the unchanged channel/component aggregation. Inactive matrix values remain part of the original verifier equations.

The all-root plan can evaluate substantially more nodes than a sparse selection requires. Root count alone does not bound that amplification. No EVM key, identity or selected mask is hardcoded, and no universal default policy or speedup is claimed. Empty selections use the original rank-only empty traversal. Deserialized graphs rebuild their plan only after ordinary validation and a new explicit opt-in.

## Probe controls

The two probe sources are copies of the previously frozen current-key extended and generic matched-gas drivers, with only caller activation/reporting changed: make the key mutable, select an explicit experimental mode under the key-setup tracing guard, and record the chosen mode and structural plan statistics. Workload construction, exact program-ID assertion, public claims, local/tuple validation, proof/negative checks and security parameters are unchanged. The source delta is recorded in the build manifest rather than described as byte-identical to the old driver.

Use the **same frozen executable** for all three modes:

- `RCS_BOOLEAN_MATRIX_EVALUATION=selected` (default): existing selected-root traversal; no plan preparation.
- `RCS_BOOLEAN_MATRIX_EVALUATION=serial`: complete Boolean group using the structural plan, with serial level execution.
- `RCS_BOOLEAN_MATRIX_EVALUATION=parallel`: the same plan and arithmetic with parallel execution inside wide levels.

The setter prepares the plan inside the setup profile and key-preparation time. Per-point factor preparation, level evaluation and serial scatter have separate wall spans. Worker callbacks do not create tracing spans. Phase spans nest and their summed durations are not additional elapsed time. Parallel mode must be called from outside any existing pool task, including a one-worker outer dispatch: the pinned pool rejects nested dispatch. This prototype does not introduce such an outer dispatch.

Actual proof timings and exact proof-byte parity will be performed by the parent after source/feature/value-oracle review. This branch does not claim those measurements before they are recorded.
