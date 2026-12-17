# Combined prover runtime comparison

This branch combines two individually verified backend changes on the frozen
`fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd` baseline: equivalent fast-field
matrix evaluation (`7b125c4debe9aa1b7877a17f6c17b66266c436ce`) and sparse
original coordinates during component-axis reduction
(`43c0245fd46af5a81445cddb4f491d0ab0137763`). The source program, compiler,
profile, protocol and security parameters are unchanged.

All ten actual proofs verified and all ten changed statements rejected.
Every proof is byte-identical to the corresponding retained native baseline.
The same extended harness from
`6e03f3b7485d422afe57f40790512abf7af03d24` was linked against this native
backend; it asserts the exact baseline key identity. The scope remains closed
PermCS workload repetitions with repeated run/allocator origins, not a block
or an EVM transaction batch.

| Copies | Three warm samples | Median | Matrix span median | Local span median |
| --- | --- | ---: | ---: | ---: |
| 1 | 244.868 / 238.932 / 239.471 ms | 239.471 ms | 137.216 ms | 22.884 ms |
| 64 | 921.533 / 830.491 / 512.517 ms | 830.491 ms | 135.590 ms | 22.537 ms |
| 512 | 6116.527 / 6004.131 / 2244.935 ms | 6004.131 ms | 137.528 ms | 22.165 ms |

Every warm sample is retained. Large-case variation has not been attributed
by this comparison, so the low or median large-case result should not be
interpreted as a stable throughput estimate. Tracing spans can nest and must
not be added indiscriminately.

Source compilation took 4.900 s, key setup 19.128 s, and the separate one-copy
cold warm-up 0.897 s. These are excluded from the table. Peak reported process
RSS was 9,882,272 KiB; the single process prepares and runs all workload sizes,
so this is not a per-size memory measurement.

The [build and exact link manifest](data/combined-prover-runtime-build.json)
records the native whole-dependency flags, executable/library hashes, original
backend commits and extended-harness source hash. The
[complete raw report](data/combined-prover-runtime-report.json),
[parent parity record](data/combined-prover-runtime-baseline-parity.json), and
[summary with independently rechecked proof hashes](data/combined-prover-runtime-summary.json)
retain all counts, geometry, profiles, samples and exact proof comparisons.
No generated binary or witness/proof artifact is committed.
