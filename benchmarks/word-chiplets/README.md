# Word-chiplet benchmark comparisons

These are complete-prover arithmetic fixtures, not full EVM or transaction-validation benchmarks. Four native and four Rayon workers are used. Outer proving includes packing, commitment, local protocols, transport and final opening; witness generation and source/key setup are outside the timer. The ADD fixture also has the same actual entry receipt in each compared backend. Mixed fixtures have no bus plan.

## Old Rs64 versus secondary tiling on ADD

The latest matched pair uses the combined packed-primary image evaluator and factored cubic reducer, one frozen runtime, 1,048,576 nonoverflowing u64 additions and identical actual entry receipts. One warmup and three measured salts are retained per backend.

| Implementation | Chiplet secondary tiling | Prover median ms [min, max] |
|---|---|---:|
| Old Boolean R1CS, Rs64 | No | 211.55 [200.48, 230.32] |
| Current word direct, both optimizations | Yes | 230.24 [215.37, 271.27] |

[Current matched comparison and exact proof controls](https://github.com/morgana-gpt/zoltraak/blob/afb8dbd0eb881f2b315b46f633c88dd1d5c9562c/benchmarks/word-chiplets/results/2026-12-18-combined-images-cubic/README.md#L3-L21).

The word median is about 8.8% above old Rs64; ranges overlap. Complete proof streams are unchanged. Fused matrix/secondary data generation takes 4.56 ms; this includes matrix evaluation, allocations and secondary scattering, rather than T2 alone. A row-grain RS64 fold follow-up and finer commitment spans remain pending.

The earlier [exact-runtime phase attribution](https://github.com/morgana-gpt/zoltraak/blob/5046ed0ec278ef3bb0e98a5327a20e4a14fe6331/benchmarks/word-chiplets/results/2026-12-18-add-attribution/README.md#L3-L58) measured 207.34 versus 268.65 ms. Independent experiments measured the [image-generation change](https://github.com/morgana-gpt/zoltraak/blob/6cb0a134b04f3ced8aad97ae08eafbccfd19798d/benchmarks/word-chiplets/results/2026-12-18-packed-images/README.md#L3-L22) at 260.32 to 244.96 ms complete word proving and the [arithmetic-only change](https://github.com/morgana-gpt/zoltraak/blob/74f5586b0920fe2aa89df9b4671fc1969ac4659c/benchmarks/word-chiplets/results/2026-12-18-factored-cubic/README.md#L40-L68) at 243.96 ms versus its 211.64 ms old control. These are separate experiments; their gains are not added. The current table measures both changes together.

Older reports remain available: [original pair](https://github.com/morgana-gpt/zoltraak/blob/fa0c27987fed7a46fbdc634f698c7cf941ce03a2/benchmarks/word-chiplets/results/2026-12-18-staged-transport/comparison/README.md#L5-L12), [direct implementation change](https://github.com/morgana-gpt/zoltraak/blob/1bd3c7266bedac12eb055bffe6abf3c2a1ae99ae/benchmarks/word-chiplets/results/2026-12-18-lazy-projections/README.md#L5-L16), [staged ADD](https://github.com/morgana-gpt/zoltraak/blob/80417b76a3d053ee75dc1ab2ad3b5ed202cba68f/benchmarks/word-chiplets/results/2026-12-18-packed-frontier-comparison/README.md#L3-L14). Both columns of the direct implementation comparison already have T1, M and T2. It isolates deferred projection images, not the architecture.

## Fragmented mixed fixtures

The latest [matched native-bypass experiment](https://github.com/morgana-gpt/zoltraak/blob/48ffdb5346a5657dd1c7ef6d86fafca9fc2a08f7/benchmarks/word-chiplets/results/2026-12-18-native-bypass-comparison/README.md#L3-L24) compares two word staged schedules with secondary tiling. Equal FieldMul/AND/ADD (65,536 each) moves from 130.19 to 124.76 ms; the field-dominant ragged fixture moves from 132.74 to 113.77 ms. There is no matched old-RCS mixed-workload result in these reports.

Native-only FieldMul moves from 39.13 to 33.20 ms, with overlapping ranges. Whole-process field-dominant peak RSS increases from 59.12 to 61.16 MiB despite a smaller frontier buffer. Changed keyed schedules also change Fiat–Shamir/grinding work, so outer movement is not wholly attributed to one removed phase. See the report for exact populations, geometry and all valid/false-proof controls.
