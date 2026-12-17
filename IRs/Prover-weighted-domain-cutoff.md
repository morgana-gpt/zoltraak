# Short-domain scheduling cutoff candidate

This separate branch starts from frozen three-way source
`e2e6400b92182ba04b5747b76905e917df036ecb`. It retains the Boolean first-message
and fixed-XOR optimizations plus weighted row scheduling, and adds one cheap
pre-scan scheduling gate. No historical source, executable or library is
overwritten. No performance result is claimed for this candidate.

## Current-domain bound

The production [header check](https://github.com/morgana-gpt/zoltraak/blob/e2e6400b92182ba04b5747b76905e917df036ecb/src/verifier/shape.rs#L371-L379)
requires each count nᵢ ≤ 2ʸ. The common-layer [weight construction](https://github.com/morgana-gpt/zoltraak/blob/e2e6400b92182ba04b5747b76905e917df036ecb/src/verifier/prover/layer.rs#L11-L13)
starts with full equality tables on the current axes. After d instance binds,
row length is ceil(nᵢ / 2ᵈ), at most D = 2ʸ⁻ᵈ, while the corresponding weight
table has length D. Each [bind folds that axis](https://github.com/morgana-gpt/zoltraak/blob/e2e6400b92182ba04b5747b76905e917df036ecb/src/verifier/prover/cubic.rs#L389-L391)
by two. The existing low-instance packed mode uses the analogous high-axis
bound after removing its low coordinates.

Therefore max(weight.axes[0].len()) is a cheap current-domain upper bound while
axis == 0. It shrinks with the actual state; the initial widths[0] does not.
The maximum is taken across all weights, and empty weights select the original
schedule. This is a scheduling heuristic only: neither a tight bound nor the
choice of schedule is a new verifier condition or soundness assumption.

## Change

Dense message, generic Boolean message and dense bind return to the original
schedule whenever the current weight domain is at most 256, before invoking
the range planner or reading any row cost. Larger domains retain the previous
row-count/thread fast path and at most 4P ordered ranges. The gate is O(number
of weights), normally one; it avoids both O(R) partition scans in short domains.

Arithmetic, the specialized first Boolean method, bit-mask helpers, range
partitioner, fixed-XOR kernel, sparse regrouping and other axes are unchanged.
The qualifying first Boolean method still returns before generic planning.
No row is dropped, split, reordered or renumbered. Program/key/profile,
transcript coefficients and protocol definitions are unchanged.

For the original 1/2/3/4-copy fixtures, initial domains are 64/128/256/256, so
this gate keeps their entire instance axis on the old schedule. Larger fixtures
can plan early rounds and stop planning when their domains shrink. This is
the intended code behavior, not a measured explanation of the prior timing
regression or a promise that all remaining fixed overhead disappears.

## Composition checks and measurement boundary

The coefficient/state oracle covers both small and large domains, arbitrary
field values/weights, nonzero residuals, component holes, dirty padding, odd
extents and 0/1 challenges. The large packed case runs long enough to exercise
actual planned generic Boolean rounds and planned materialized dense rounds;
later/small domains exercise the unweighted fallback. Coverage assertions guard
those execution paths in addition to independent coefficient convolution and
state comparisons. Separate checks ensure empty/short domains never evaluate
the row-cost closure.

All ten native Cubic checks and both kernel checks pass, as do native all-target,
no-default library and prover-without-BitZ checks. Correctness checks use a
separate validation target with native CPU flags, LTO off and 16 codegen units;
the benchmark binaries use the unchanged baseline native tool profile.

The frozen source is published at
`72af8491aadb73ab1395bf9c7b0c84b1041508bc`; the
[gate](https://github.com/morgana-gpt/zoltraak/blob/72af8491aadb73ab1395bf9c7b0c84b1041508bc/src/verifier/prover/cubic.rs#L125-L139)
precedes all three planner calls. Both exact harnesses are under
`/home/codex/work/evm-message-proof-artifacts/weighted-domain-cutoff/`:

- `candidate-native`, SHA256
  `6cfd028a41f6c61e405ad2078e2f4771b6943d298e1c505555e4bbb0c8957414`.
- `storage-candidate-native`, SHA256
  `290a9ff870209d9edcba48ab45aeef1eccb50d98462e1e7ab2793c26068ceb5d`.

The build manifest SHA256 is
`45fa063166c9076a8b1abd6bfe834c47c9e1de57f14c3d83e16d593298674da7`.
It records clean source, exact links, both baseline manifest hashes and the
runtime fingerprint. All four non-RCS library hashes and unchanged harness
sources match frozen e2 and the current-main Boolean+XOR baseline. Differences
in local Cargo path/dependency metadata are retained. Arithmetic, first Boolean
method, bit helpers, partitioner and fixed-XOR source bytes match e2 exactly.

Published source checks, validation commands and build provenance are retained
under `benchmarks/storage-control/weighted-domain-cutoff-candidate/`. Root will
compare actual full proofs and timings with the frozen current-main Boolean+XOR
baseline; e2 remains the source base and a separate historical comparison. The
zero-proof/key-setup markers describe this preparation, before any later
root-coordinated measurements. No frozen historical arm is overwritten.
