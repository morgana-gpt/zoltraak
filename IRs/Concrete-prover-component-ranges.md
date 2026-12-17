# Private component ranges for normalized prover support

The universal reduction previously rediscovered component slices by scanning the entire normalized sparse support on every proof. It now retains those slices' start/end offsets with the same immutable support cache. Matrix coefficients, entry order, program identity, serialized keys, source views and proof parameters are unchanged.

This is separate from a proposed numeric graph traversal/factor plan. No such graph optimization is implemented here.

## Cache ownership

`ProverSupport` contains the normalized `Vec<Entry>` and one `Range<usize>` per component. Both fields are private to the prover. The verifier has one `OnceLock<ProverSupport>`; no independent range file or external cache is accepted.

The two existing trusted paths construct it:

- Sparse construction first validates and compiles its original sparse input, then normalizes that same input and derives the ranges.
- A graph-loaded key derives support from its validated authoritative graph, then derives the ranges from that support.

Graph-only verification does not need to initialize this cache. It continues to evaluate the graph. The additional index is not serialized and is not part of the program identity.

## Exact slice invariant

Let E be the existing normalized entry array, sorted by component, and C the validated number of components. For component c, define a_c as the number of entries with component less than c, and b_c as the number with component at most c. The cached range is a_c..b_c and its slice is exactly E[a_c..b_c].

The constructor advances one position through E while visiting c=0,…,C−1. It neither changes an entry nor reorders or recombines coefficients. It checks that all entries were consumed. This check relies only on the component order and bounds already established by the two trusted support constructors.

An empty component has a_c=b_c, including gaps before, between and after nonempty components. The reduction preserves its previous empty behavior. Every nonempty indexed slice has the same start pointer, length, coordinates, coefficients and order as the former `chunk_by` result.

The index is tied to the program's component count, not a statement's visit counts. It is valid across different active-component masks and repeated proofs under the same key.

## Reduction and cost

The active reduction borrows `support.component(c)` instead of constructing a vector of slices from a new whole-support scan. Its matrix assembly, source folding and later inactive off-cube matrix recovery remain unchanged. Inactive matrix values are still retained for the component-axis product.

Construction costs one O(|E|+C) pass once per private support cache. An interval uses two `usize` values; 910 intervals occupy 14,560 bytes on this 64-bit host, plus the vector header. Each component lookup is O(1). No witness word, component, visit or public packet is added.

The frozen 910-component key has 10,266,202 normalized entries. Only 962,313 belong to active components in the retained success workload, yet the old range-discovery loop visited all entries each proof. This is a concrete eliminated pass, not a measured whole-proof speedup claim. Key preparation includes index construction and must be reported separately from proving time.

## Profiling and validation status

The preceding profiling-only commit adds narrow spans for active projections, row weights, support-range lookup, active matrix assembly, source folding, inactive graph recovery and the final component product. Nested graph spans separate validation, reachability, allocation, evaluation and outer aggregation. They preserve the transcript and equations.

Default-feature and no-prover library checks pass. The existing support-identity check now compares indexed slices against the original `chunk_by` slices for ordinary and RMFE backends, native and bit source views, sparse construction and graph-deserialized fallback. It also covers completely empty support and leading, internal and trailing empty-component gaps. The focused check passes.

The native full EVM oracle passes for both matched packed-Boolean builds. It covers the same 910-component key and two off-cube probes selecting 790 and 910 IDs; fast graph, portable graph and sparse evaluations agree. The candidate additionally checks every cached slice against the old chunks for all 910 IDs. Native focused source-view and fallback checks also pass.

Both frozen extended-harness executables pass identical validation-only closures at 1×, 64× and 512×. They share packed-Boolean implementation `b48944aa9f467d0ac216bd669f00fab28718c30a` and the same profiling spans; only the range cache differs. Their build, library/executable hashes and validation evidence are recorded in `IRs/data/prover-component-ranges-build.json`. This repeats a closed PermCS workload with fresh public read-once addresses, not a transaction batch.

The root agent then ran the matched native proof comparison. All ten candidate proofs verify, reject the changed public statements and have identical bytes to their corresponding baseline proofs under the same key. The candidate author independently checked every stored proof pair, size and SHA256, and the identical statement/header files. No additional proof was generated during that audit.

## Actual matched proof measurements

Both arms use the same packed-Boolean implementation, profiling spans, native CPU flags, ordinary profile, fixed source/key, typed base claim and extended harness. Each runs one warmup and three rotated measured rounds at 1×, 64× and 512×. The warmup is excluded from these medians. This repeats a closed PermCS workload; it is not a block, transaction batch or one larger EVM message.

| Workload copies | Baseline prove ms | Indexed prove ms | Baseline range lookup ms | Indexed range lookup ms | Baseline / indexed proof bytes |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 235.492 | 215.502 | 18.451437 | 0.000330 | 114,529 / 114,529 |
| 64 | 411.211 | 384.478 | 18.519526 | 0.000249 | 249,761 / 249,761 |
| 512 | 1,444.360 | 1,354.963 | 18.176015 | 0.000300 | 285,217 / 285,217 |

The supported attribution is approximately 18 ms saved per proof by removing the repeated whole-support scan. At 1×, the universal contraction falls from 130.388 to 111.067 ms, while inactive graph recovery stays at 89.603 versus 89.792 ms. The larger total reductions at 64× and 512× include timing variation in other phases and are not credited to the index. There is no graph-evaluation speedup claim.

Construction of the index takes 18.008 ms once during key preparation. Total key preparation is 19.245 / 19.208 seconds for baseline / candidate; that total difference is not attributed to the index. Source compilation takes 4.872 / 4.912 seconds and is also outside proving time. Peak process RSS is 3,760,128 / 3,744,496 KiB; the index adds only 14,560 bytes plus a vector header, so this RSS difference is not claimed as a memory improvement.

The detailed 1× candidate spans identify the remaining work:

| Inclusive span | Median ms |
| --- | ---: |
| Active source projections | 1.920 |
| Active matrix assembly | 1.269 |
| Source-axis folds | 16.637 |
| Inactive matrix recovery | 89.792 |
| └ Graph validation | 1.045 |
| └ Graph reachability | 21.354 |
| └ Value allocation | 1.576 |
| └ Graph node evaluation | 60.692 |
| └ Outer matrix aggregation | 4.883 |

The graph subspans are inside inactive recovery; do not add them to it. Per-span medians need not sum to a median parent. These are actual universal-path spans, not the faster standalone graph-copy microbenchmark used during the initial assessment.

The unchanged key has 910 components, input/output bits 14/14, tuple width 56, protocol version 14 and log inverse rate 1. The backend has 24 workers; the Rayon environment is unchanged (default 48 hardware threads). Raw reports, proof hashes, parity and all-range/source-view checks are retained in:

- `IRs/data/prover-component-ranges-build.json` — exact builds and all-range/source-view validation;
- `IRs/data/prover-component-ranges-baseline-report.json` and `...-candidate-report.json` — all actual runs and spans;
- `IRs/data/prover-component-ranges-proof-summary.json` — independently audited ten-pair byte parity and attribution;
- `IRs/data/prover-component-ranges-summary.csv` — workload summary with LF line endings.

Proof bytes, large claims and generated binaries remain on HDD under `/home/codex/work/evm-message-proof-artifacts/workload-scaling-ranges-{baseline,candidate}/` and `component-ranges/`; they are not committed. The source and private-cache change do not alter the public acceptance boundary or imply any new EVM semantic-refinement result.
