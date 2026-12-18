# Word-chiplet benchmark comparisons

These are complete-prover arithmetic fixtures. They do not measure full EVM, signatures or transaction validation. Four native and four Rayon workers and the System allocator are used. Proving includes packing, commitment/OOD, local protocols, the matching entry receipt and final opening; witness generation and source/key setup are outside the timer.

## Homogeneous ADD

The latest pair uses one exact frozen combined runtime and 1,048,576 nonoverflowing u64 additions. Each backend has one warmup and three measured salts.

| Implementation | Chiplet secondary tiling | Prover median ms [min, max] | Verifier median ms |
|---|---|---:|---:|
| Old Boolean R1CS, Rs64 | No | 211.04 [203.74, 232.99] | 4.57 |
| Current word direct | Yes | 205.57 [192.93, 238.86] | 4.52 |

[Current homogeneous comparison](https://github.com/morgana-gpt/zoltraak/blob/3ce60868212190f28a579c9abc7b0043219e8c87/benchmarks/word-chiplets/results/2026-12-18-combined-preallocation/README.md#L3-L18). Ranges overlap. The combined word path reaches comparable performance on this fixture after packed-primary images, factored cubic weights, row-grain folding and written-stack preallocation. Exact proof streams and independent arithmetic/Mask controls pass.

## Current matched ADD/AND matrix

The fresh nine-cell experiment uses one exact frozen frontier-kernel runtime for old RCS/Rs64, direct word and staged word. Every layout has 262,144 ADD and 262,144 AND invocations, the same 128 declared source components per family, identical canonical inputs and the same entry receipt. Only public visit counts change. Backend order cycles across the three measured salts.

| Source distribution | Old RCS/Rs64 prover ms | Direct word prover ms | Staged word prover ms |
|---|---:|---:|---:|
| Few large | 118.35 | 124.76 | 162.36 |
| Many small | 151.17 | 167.98 | 177.20 |
| Skewed | 171.63 | 406.79 | 196.89 |

[All nine matched cells, verification costs and exact controls](https://github.com/morgana-gpt/zoltraak/blob/5f3544b3e39e97126cd5f2361eaca6ec6f51302a/benchmarks/word-chiplets/results/2026-12-18-mixed-matrix/README.md#L3-L74). All 36 sampled complete proofs verify, nine diagnostics preserve bytes and 27 generated false proofs reject. Direct is the faster word path for few/many; staged is faster for skewed. Staged skewed remains 14.7% slower than its matched old control. Skewed verification is 5.89 / 11.86 / 8.20 ms for old / direct / staged.

Dense chiplet occupancy is identical across layouts. The skewed direct path still has 1,560 additive maps and an identity closure; staging avoids that per-source PCS expansion. There is no automatic mode/default change or witness-sized verifier hint. Public-plan work remains explicit. Any future keyed planner must use symbolic query roles, fixed selectors, public counts and lane geometry before commitment. These data do not establish that load balancing is solved.

## Frontier optimization and earlier stage comparison

The [proof-neutral kernel report](https://github.com/morgana-gpt/zoltraak/blob/a1f5811c353a23558f2386f992eb012974ae81c1/benchmarks/word-chiplets/results/2026-12-18-frontier-kernel/README.md#L3-L41) measures frontier median 52.85 to 28.29 ms. It shares only exact repeated equality prefixes and parallelizes disjoint weight-map blocks. Maps/scales stay independent; cache overflow falls back without changing acceptance, keys or proof bytes. The larger 228.62 to 167.46 ms whole-process difference in that experiment also includes unrelated phase movement and is not an old-RCS parity result. Use the fresh matched matrix above for the current architecture comparison.

The earlier [direct/staged pair](https://github.com/morgana-gpt/zoltraak/blob/623141c128405953ca2c55425e9e1c872ea20022/benchmarks/word-chiplets/results/2026-12-18-mixed-add-and-staged/README.md#L3-L17) measured 424.67 versus 218.59 ms before the frontier optimization; the [original mixed study](https://github.com/morgana-gpt/zoltraak/blob/f45ce272646b2cedf82ed28c82796b6faf419cc0/benchmarks/word-chiplets/results/2026-12-18-mixed-add-and/README.md#L3-L57) established the direct skew regression. Those runs are historical, not additional cells of the current matrix.

## Earlier attribution reports

The [first current-runtime ADD attribution](https://github.com/morgana-gpt/zoltraak/blob/5046ed0ec278ef3bb0e98a5327a20e4a14fe6331/benchmarks/word-chiplets/results/2026-12-18-add-attribution/README.md#L3-L58) measured 207.34 versus 268.65 ms before the recent optimizations. Separate experiments measured [packed image generation](https://github.com/morgana-gpt/zoltraak/blob/6cb0a134b04f3ced8aad97ae08eafbccfd19798d/benchmarks/word-chiplets/results/2026-12-18-packed-images/README.md#L3-L22), [factored cubic arithmetic](https://github.com/morgana-gpt/zoltraak/blob/74f5586b0920fe2aa89df9b4671fc1969ac4659c/benchmarks/word-chiplets/results/2026-12-18-factored-cubic/README.md#L40-L68), [both changes together](https://github.com/morgana-gpt/zoltraak/blob/afb8dbd0eb881f2b315b46f633c88dd1d5c9562c/benchmarks/word-chiplets/results/2026-12-18-combined-images-cubic/README.md#L3-L20), and [the row-grain/resize diagnostic](https://github.com/morgana-gpt/zoltraak/blob/1331e82a8501ef18e174d2f7ce2c71efe419d44f/benchmarks/word-chiplets/results/2026-12-18-row-grain-fold/README.md#L15-L42). These are separate runs; their gains must not be added.
