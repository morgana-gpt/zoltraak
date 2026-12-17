# Experimental Boolean matrix evaluation by dependency levels

This is an opt-in runtime prototype, based on main `da8a07ff334acb69759afc43dd7074cff6cc283b`. It changes only prover evaluation of the Boolean local-matrix group. The selected-root evaluator remains the default; native and slot groups and their outer loop remain serial. Source/key identity, serialization, verifier/scalar evaluation, equations, transcript and security parameters are unchanged. Actual proof timings and proof-byte parity remain pending the parent-controlled comparison.

“Boolean” names the matrix group, whose authored coefficients are Boolean. Its values at an off-cube point are arbitrary field elements. The prototype does not assume those evaluated values are bits or remove inactive matrices.

## Representation and equivalence

A local matrix root is a tensor graph evaluated at the existing local row/source point, with the channel and component axes empty. The global matrix root has different channel/component coordinates and is not used for this plan. For a node v, define level(v) = 0 when it has no children, and otherwise 1 + max(level(child)). The structural plan stores the ordered complete Boolean root list, including repeats, its exact dependency closure, ascending node IDs inside each level, and flat suffix-factor occurrence IDs. It does not duplicate native node operations or coefficients. See the [plan representation](https://github.com/morgana-gpt/zoltraak/blob/c4866c7a3340a58bc097fb5550394b446358d642/src/recursive_tensor.rs#L99-L125) and [construction](https://github.com/morgana-gpt/zoltraak/blob/c4866c7a3340a58bc097fb5550394b446358d642/src/recursive_tensor.rs#L526-L583).

For a suffix s = (axis, low, high, block), its weight is the product of p[axis][low+j] when block bit j is 1 and 1 + p[axis][low+j] otherwise. Descriptors are interned once; factor occurrences retain each original Sum edge's factor order. Each new point creates a fresh immutable field-weight array. No challenge-dependent value, selected mask, witness or transcript is cached.

The [evaluator](https://github.com/morgana-gpt/zoltraak/blob/c4866c7a3340a58bc097fb5550394b446358d642/src/recursive_tensor.rs#L585-L648) preserves the existing constant, alias, split and ordered Sum arithmetic, coefficient conversion and value-equals-one shortcut. A level reads previously completed values, obtains ordered results through `parallel::map_collect`, then scatters them serially after its barrier. Levels with fewer than 96 nodes use the serial control. Only one full values array and one current-level result vector are live.

Induction on levels establishes exact equality with the existing evaluator at every well-shaped field point: every child already has its original graph value, each weight is the original suffix product, and each callback therefore computes the original node value. Ordered root IDs preserve multiplicity. The [Boolean caller](https://github.com/morgana-gpt/zoltraak/blob/c4866c7a3340a58bc097fb5550394b446358d642/src/verifier/matrices.rs#L387-L437) projects complete-group results back to the selected directory entries before unchanged aggregation. Channel scales, slot gamma/tail weights, source affine coordinate and component weighting remain unchanged.

The [cache and mode](https://github.com/morgana-gpt/zoltraak/blob/c4866c7a3340a58bc097fb5550394b446358d642/src/verifier/matrices.rs#L20-L60) are private and serde-skipped. Only [explicit preparation](https://github.com/morgana-gpt/zoltraak/blob/c4866c7a3340a58bc097fb5550394b446358d642/src/verifier/matrices.rs#L181-L200) derives the cache from the same validated immutable graph/directory. Callers cannot supply a plan or numeric cache. A cloned program retains its matching graph-owned mode/plan; serialization and reload discard them, and the reloaded graph requires validation and a new opt-in.

## Validation and boundary behavior

Rank, root existence and point coverage are checked before factors or worker dispatch. Empty selections use the old rank-only empty traversal, without imposing the complete group's widths. For a nonempty selected root, the validated directory guarantees uniform Boolean group dimensions, so its point coverage also covers all complete-group roots. This uniformity is a matrix-directory invariant, not a claim about arbitrary Description subsets.

The original generic evaluator remains an independent oracle. The new API introduces no Send/Sync requirements on generic symbolic or recursive Scalar implementations and no unsafe code. Parallel mode must be called outside the pinned pool: nested dispatch, including a one-worker outer pool task, is forbidden. Native field operations and callbacks do not dispatch internally, and the production source-contraction outer loop stays serial.

Exact checks passed:

- [Direct graph oracle](https://github.com/morgana-gpt/zoltraak/blob/c4866c7a3340a58bc097fb5550394b446358d642/src/recursive_tensor.rs#L1130-L1194): independent authored closure, dependency levels/ordering, constants/aliases/splits/ordered sums, repeated roots, arbitrary off-cube and Boolean points, native/portable equality, serial/parallel equality, reload, invalid roots/rank/dimensions and empty roots. Its wide scalar level exercises actual dispatch.
- [Source-view oracle](https://github.com/morgana-gpt/zoltraak/blob/c4866c7a3340a58bc097fb5550394b446358d642/src/verifier/matrices/tests.rs#L165-L227): native/bit/mixed/RMFE views; all/none/single/sparse/dense/changing selections; exact portable and sparse contraction equality; identical serialized program bytes/identity across mode changes; cloned-cache and reloaded-default behavior; short selected masks; empty selection with short source point.
- [Current full-key oracle](https://github.com/morgana-gpt/zoltraak/blob/c4866c7a3340a58bc097fb5550394b446358d642/src/verifier/matrices/tests.rs#L443-L488): two independent off-cube points, the original inactive selection and all components, default/serial/parallel equality against portable E and the sparse oracle. The reported key is exactly the current 998-component key. This is a value oracle, not a proof run or timing benchmark.
- Native TOOL release build, native all-target compilation, generic no-prover library compilation and generic prover-without-BitZ compilation passed. Runtime uses TOOL lock SHA256 `87aa6882442d4f6b84df1972aa49892587ff94b3d37b098463dc99775b0d5ef3`; root checks use distinct lock `c2c59ca0b3b3fe23e31f3325705e8aa35ac25b35c6973c108d1531f5ad76580b`.

The reviewed proposal is retained [verbatim](data/boolean-matrix-levels/reviewed-proposal.md), SHA256 `3c33567e2c3e5d7445f5005c472bf3dea48e70fc181f949280c724de1cca50bd`. The separate [source review](data/boolean-matrix-levels/independent-source-review.md), SHA256 `be0e5d920308156ac22db32cd65e7274ebadd74844eaf27f581347d00829a8a9`, found no blocker; its historical unpublished-status wording describes review time. Its three reviewed source hashes still match the published core. No build, oracle or proof was run by that reviewer.

## Current-key structural cost

| Retained plan quantity | Measured value |
| --- | ---: |
| Ordered Boolean roots | 2,665 |
| Reachable native nodes | 646,960 |
| Levels | 29 |
| Widest level | 57,093 nodes |
| Native Sum suffix descriptors | 715 |
| Factor occurrences | 354,154 |
| Structural cache capacity | 14,600,176 bytes |

The cache-capacity count includes vector capacities and the plan object, not temporary construction buffers or the containing OnceLock. The full graph's 815,983 nodes bound a per-point dense field array by 13,055,728 bytes, and the widest result vector by 913,488 bytes. No second complete numeric graph is allocated. Point conversion, fresh weights and small root-result vectors are additional temporary storage.

One uncached plan preparation took 107.713 ms in the full-key value-oracle process. It is reported separately and is not a proof benchmark. The retained one-copy inactive Boolean closure has 581,275 nodes, so this complete-group plan adds 65,685 nodes (11.30%) for that selection. Another valid selection can have a much larger amplification; root count does not bound it. The [published geometry study](https://github.com/morgana-gpt/zoltraak/blob/26ee1e33b800f2526d38e2eadf85b46968bbc0a5/benchmarks/prover-matrix-levels/README.md#L3-L22) counts 716 authored suffixes; native split/alias recognition leaves 715 Sum descriptors in this sidecar. No universal default policy or speedup is claimed.

## Controlled probe

Use the same frozen executable for all three runtime modes: `RCS_BOOLEAN_MATRIX_EVALUATION=selected` (default), `serial`, or `parallel`. Selected mode prepares no plan. Serial mode separates structural caching/factor preparation from scheduling; parallel mode uses the same plan and arithmetic with within-level dispatch. The original integrated main binaries remain a separate reference.

The [extended probe activation](https://github.com/morgana-gpt/zoltraak/blob/c4866c7a3340a58bc097fb5550394b446358d642/benchmarks/prover-matrix-levels/evm_workload_scaling.rs#L234-L257) and [generic probe activation](https://github.com/morgana-gpt/zoltraak/blob/c4866c7a3340a58bc097fb5550394b446358d642/benchmarks/prover-matrix-levels/storage_control.rs#L230-L251) change only key mutability, explicit caller mode/preparation and metadata reporting. Workloads, claims, exact key assertions, frame/tuple validation, proof/negative checks and all parameters remain unchanged. The complete [caller source deltas](data/boolean-matrix-levels/caller-source-deltas.json) are recorded rather than claiming the probe sources are byte-identical to old drivers. The inherited `baseline_commit` report literal is historical; use the build manifest's runtime core revision.

Plan preparation is charged to key setup. Fresh factor preparation, level evaluation and serial scatter have wall spans. Callback bodies have no worker tracing spans. Spans nest and must not be added. The [probe instructions](../benchmarks/prover-matrix-levels/EVALUATOR.md) explain the nonnested caller contract and closed-PermCS repetition scope.

| Frozen artifact | SHA256 |
| --- | --- |
| Mode-selectable extended probe | `23b0db79ed039701435d9ee1fc3fcd33d6a9a2564f1b8be389879391e177ea6e` |
| Mode-selectable generic-gas probe | `89d31a0f68a80c01c9ea4d1177908d20e7886e4c594e361ec1fc52115ee31109` |
| Native runtime library | `29c8abc620b90e0816e7ec9a1ca1d25dfe552d4690bcaa9ed73322f0508693b6` |

The [build/link manifest](data/boolean-matrix-levels/build.json), [validation summary](data/boolean-matrix-levels/validation.json), [feature checks](data/boolean-matrix-levels/feature-checks.json), [full-key values/statistics](data/boolean-matrix-levels/full-key-values.json) and [check log hashes/results](data/boolean-matrix-levels/check-logs.json) preserve provenance. Executables and generated source/witness artifacts remain on HDD and are not committed. No proof has been run by this child; actual proof acceptance, tamper rejection and byte parity must precede adoption.
