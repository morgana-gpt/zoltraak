# Sparse component-axis reduction

The common quadratic prover keeps the original component coordinates while
omitting exactly zero ABC triples during its component-axis reduction. This is
a prover implementation change. The source program, matrix graph, verifier
key, protocol parameters, messages and verifier remain unchanged.

## The fixed cost in the retained EVM workload

The frozen native workload has 120 active components, including its boundary
adapters. Zero-count components already allocate no channel rows in
[`scatter`](https://github.com/morgana-gpt/zoltraak/blob/fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd/src/verifier/prover/tables.rs#L388-L405).
The expansion happens after the instance coordinate has collapsed:
[`Cubic::next`](https://github.com/morgana-gpt/zoltraak/blob/fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd/src/verifier/prover/cubic.rs#L96-L109)
fills the gaps between original component IDs with zero triples.

The retained statement and component CSV give 80,382 distinct Boolean
component/row positions. After that regrouping, rows 0 through 1,665 have 889
component slots, rows 1,666 through 4,025 have 766, and rows 4,026 through 6,385
have 501. This is 4,471,194 slots, or 55.6 times the original positions. The
visited Boolean-row checksum is 293,541 per workload copy, matching the
independent workload report. Repetition changes the instance coordinate; after
it collapses, the component geometry is the same.

The native report's median inclusive Local span is 79.811 ms at one copy and
83.447 ms at four copies. This span is not an isolated Keccak kernel timing:
the [local-round callback](https://github.com/morgana-gpt/zoltraak/blob/fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd/src/verifier/prover/chi/mod.rs#L729-L751)
also executes unfinished common component reductions before the local row
rounds. The small Keccak loop has 1,600 positions and eleven rounds per layer;
its base-layer callback includes the ordinary R1CS and bus work.

## Representation and interpolation

On entering the component axis, each remaining row holds a sorted vector of
`(componentIndex, ABC)` entries. Only the already-bound low bits are removed
from an index. Each message visits pairs with at least one nonzero triple. It
evaluates both original sibling equality weights, including the weight of an
absent sibling. Their cubic polynomial is therefore the same at every field
point, including points outside the Boolean cube.

Binding a challenge r merges entries at their original parent index. Missing
children are zero; each resulting triple is ABC₀ + r(ABC₀ + ABC₁). An exactly
zero result can be omitted. Subsequent coordinates use the existing dense row
representation. A component axis with at least half of its stored positions
nonzero retains the dense path, avoiding indexed-vector overhead on small or
dense cases. Original IDs are never renumbered.

The sparse message reduction and bind still dispatch across rows using the
existing fixed worker pool. The Keccak local loop itself is sequential. A
configured worker count does not imply that every span exposes that many
independent tasks.

## Validation and limits

A machine-local harness includes the unchanged dense implementation from
commit `fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd` as an independent oracle.
It compares all four message coefficients and final values at independently
chosen 128-bit challenges, including challenges zero and one. Its 504 cases
cover empty and dense sets, high odd/even holes, missing siblings, exact zero
triples, cancellations, multiple weights, reordered inputs and duplicate
coordinates with the original last-assignment semantics. All 4,932 coefficient
comparisons pass; both sparse and dense paths are exercised. The complete
library passes `cargo check --locked --lib`.

The parent subsequently ran ten actual native proofs: one warm-up and three
rotated rounds at 1, 64 and 512 workload copies. Every proof verifies, every
changed public statement rejects, and every proof is byte-identical to its
retained native baseline. The measured source is commit
`43c0245fd46af5a81445cddb4f491d0ab0137763`, without the optional profiling
spans. Program identity, ordinary Boolean profile, protocol 14 and parameters
are unchanged; all dependencies use `target-cpu=native`.

| Copies | Median proving time | Full warm range | Median Local |
| --- | ---: | ---: | ---: |
| 1 | 300.141 ms | 299.578–301.984 ms | 23.473 ms |
| 64 | 973.325 ms | 936.676–1,215.115 ms | 22.020 ms |
| 512 | 6,133.155 ms | 6,126.168–6,158.811 ms | 22.682 ms |

The retained one-copy dense baseline median is 340.393 ms, with Local at
79.811 ms. The sparse component representation reduces the fixed Local cost
in this comparison. Large-workload timings vary substantially between runs;
the complete warm ranges above are retained, and no proportional-work speedup
is claimed for this change.

The [raw report](data/prover-sparse-component-report.json),
[proof parity](data/prover-sparse-component-parity.json),
[proof hashes](data/prover-sparse-component-proofs.json),
[native build manifest](data/prover-sparse-component-build.json),
[oracle evidence](data/prover-sparse-component-oracles.json) and
[geometry](data/prover-sparse-component-geometry.json) preserve the actual
samples and machine-local reproduction paths. The agent prepared the source,
oracles and executable; the parent performed the serialized proof runs.

The large-workload common-layer cost is separate. The current `gate_rows`
constructor expands each Boolean row/visit into three field elements before
instance reduction. At 512 copies this is 150,292,992 triples, or 7,214,063,616
bytes of ABC payload before allocation overhead. The retained common-layer
medians are 2.770 s at 256 copies and 5.597 s at 512, while Local remains about
70 ms. Sparse component coordinates target the fixed component-hole work;
they do not remove that initial expansion or its instance-axis passes.
