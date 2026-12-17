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

The existing full EVM off-cube oracle includes the same exact slice assertion. Its native full-key run and coordinated actual proof parity/timing remain pending at this handoff. No new proof has been generated for the index candidate. Do not infer a whole-proof improvement from the removed pass before those measurements.
