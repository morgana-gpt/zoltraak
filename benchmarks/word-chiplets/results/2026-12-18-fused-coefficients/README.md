# Homogeneous fused-coefficient attribution

The exact million-ADD fused anchor spends most coefficient work constructing equality prefixes and applying the scaled additive maps. Map/nibble preparation is small. The current row-level dispatch also leaves a second wave containing only one large row. This is a bounded diagnostic, not another warmed benchmark or an adopted optimization.

The unchanged reference and instrumented producer each execute a warmup, the retained salt-1 complete proof, and a newly generated false-sum proof. Both valid streams match the prior frozen anchor exactly; both false-sum streams also match each other and reject. Trailing proofs reject. Commit/OOD, the arithmetic IOP, actual entry receipt permutation, fused T2, M/T1 and WHIR remain present. Inputs are the same 1,048,576 nonoverflowing u64 additions plus entry [0,1,nonce]. Four native workers, four Rayon workers and System allocator are used.

The single reference diagnostic has 370.06 ms complete proving and 91.26 ms coefficient materialization; the instrumented diagnostic has 378.91 and 94.96 ms. Instrumentation and run variation affect these figures. They do not replace the four-salt medians in the [matched matrix](../2026-12-18-fused-matrix/README.md).

| Measured scope | Elapsed ms | Meaning |
|---|---:|---|
| Map/nibble preparation | 0.49 | Sequential wall time |
| Parallel rows dispatch | 94.46 | Whole dispatch wall time |
| Row allocation and zeroing | 41.04 | Sum of overlapping worker elapsed scopes |
| Low equality prefix construction | 87.69 | Sum of overlapping worker elapsed scopes |
| High selector setup | 0.001 | Sum of overlapping worker elapsed scopes |
| High scaling, additive map and output accumulation | 138.38 | Sum of overlapping worker elapsed scopes |
| All row scopes | 267.23 | Sum of overlapping worker elapsed scopes |

Worker sums are not a decomposition of the 94.46 ms wall span. The five million-word rows take 51.17, 55.41, 58.81, 58.61 and 43.27 ms individually; two receipt rows contain one word each. Five large tasks on four workers produce a second wave, visible in this [actual dispatch and loop](https://github.com/morgana-gpt/zoltraak/blob/478dac6d944b28a40d90ba7cb750e2362dbf904c/src/word_chiplets/fused_coefficients.rs#L333-L397). Per-word timers were not added and data flow/arithmetic were not rewritten for profiling.

The intended exact-prefix reuse counters were not emitted: their guard used event-style `enabled!`, while the diagnostic subscriber accepts spans. The wall/worker scopes above were emitted correctly. A separate source fix checks the actual span's enabled state, but has not yet been included in a native build; no runtime group-count claim is made here. Independently, the [ADD claim construction](https://github.com/morgana-gpt/zoltraak/blob/927737472bef8ffd87de896646561da688e4606c/src/word_chiplets/add64.rs#L58-L79) copies the same record point into all five raw-port functionals. Their maps, input scales and outer scales remain independent.

The first proposed kernel change is exact low-point/length sharing under a prover-only scratch budget, plus flat disjoint weight-block dispatch instead of five giant row tasks. A full cache must fall back to the original computation, never reject a valid statement or alter its key/transcript. The pinned pool [rejects nested dispatch](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/parallel/src/lib.rs#L290-L297), so simply adding an inner parallel loop is invalid. High address factors must remain inside each independent additive map, output scales outside, and all contributions must accumulate into the same globally folded canonical row. This proposal retains the first E128 image/weight expansion initially so its effect remains reviewable; avoiding that expansion is a later independent candidate.

[manifest.json](manifest.json), [reference.json](reference.json), [profile.json](profile.json) and [summary.json](summary.json) retain exact source/dependency/proof hashes, per-row metadata, full phase profiles and every diagnostic span. The producer was compiled from `478dac6`; the runner from `449a647`. Metadata-only guard/false-stream checks were subsequently corrected at `af485d3`. Actual binaries/proofs and Cargo records remain at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/fused-coefficient-profile-v1`, with a 24 GiB external cap. No formal Lean proof, security change, automatic mode selection or optimized-runtime claim is made.
