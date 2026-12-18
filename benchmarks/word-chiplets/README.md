# Word-chiplet benchmark comparisons

These are complete-prover arithmetic fixtures, not full EVM or transaction-validation benchmarks. Four native and four Rayon workers are used. Outer proving includes packing, commitment, local protocols, transport and final opening; witness generation and source/key setup are outside the timer. The ADD fixture also has the same actual entry receipt in each compared backend. Mixed fixtures have no bus plan.

## Old Rs64 versus secondary tiling on ADD

The fresh matched pair uses one frozen runtime, 1,048,576 nonoverflowing u64 additions, and identical actual entry receipts. One warmup and three measured salts are retained per backend.

| Implementation | Chiplet secondary tiling | Prover median ms [min, max] |
|---|---|---:|
| Old Boolean R1CS, Rs64 | No | 207.34 [200.60, 220.19] |
| Current word direct, deferred projection images | Yes | 268.65 [251.89, 321.00] |

[Fresh exact-runtime pair and phase attribution](https://github.com/morgana-gpt/zoltraak/blob/5046ed0ec278ef3bb0e98a5327a20e4a14fe6331/benchmarks/word-chiplets/results/2026-12-18-add-attribution/README.md#L3-L58).

The best measured word path is still about 1.30 times old Rs64 prover time in this run. The diagnostic pair identifies cubic materialization/weight-folding and fused matrix/T2 data generation as substantial differences; final opening times are comparable. Fused data generation is not an isolated T2 measurement. A nontrivial remainder inside commitment preparation remains unassigned.

Earlier measurements reported 208 versus 263 ms in a paired run; a later direct-only implementation comparison reported 258 versus 261 ms. Both columns of that direct-only comparison already have T1, M and T2; it isolates deferred projection images, not the architecture. The staged path measured 456 ms on the same ADD workload in a separate experiment. Native bypass cannot remove that ring-only additive frontier. These older reports are retained: [original pair](https://github.com/morgana-gpt/zoltraak/blob/fa0c27987fed7a46fbdc634f698c7cf941ce03a2/benchmarks/word-chiplets/results/2026-12-18-staged-transport/comparison/README.md#L5-L12), [direct implementation change](https://github.com/morgana-gpt/zoltraak/blob/1bd3c7266bedac12eb055bffe6abf3c2a1ae99ae/benchmarks/word-chiplets/results/2026-12-18-lazy-projections/README.md#L5-L16), [staged ADD](https://github.com/morgana-gpt/zoltraak/blob/80417b76a3d053ee75dc1ab2ad3b5ed202cba68f/benchmarks/word-chiplets/results/2026-12-18-packed-frontier-comparison/README.md#L3-L14).

## Fragmented mixed fixtures

The latest [matched native-bypass experiment](https://github.com/morgana-gpt/zoltraak/blob/48ffdb5346a5657dd1c7ef6d86fafca9fc2a08f7/benchmarks/word-chiplets/results/2026-12-18-native-bypass-comparison/README.md#L3-L24) compares two word staged schedules with secondary tiling. Equal FieldMul/AND/ADD (65,536 each) moves from 130.19 to 124.76 ms; the field-dominant ragged fixture moves from 132.74 to 113.77 ms. There is no matched old-RCS mixed-workload result in these reports.

Native-only FieldMul moves from 39.13 to 33.20 ms, with overlapping ranges. Whole-process field-dominant peak RSS increases from 59.12 to 61.16 MiB despite a smaller frontier buffer. Changed keyed schedules also change Fiat–Shamir/grinding work, so outer movement is not wholly attributed to one removed phase. See the report for exact populations, geometry and all valid/false-proof controls.
