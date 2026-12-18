# Word-chiplet benchmark comparisons

These are complete-prover arithmetic fixtures. They do not measure full EVM, signatures or transaction validation. Four native and four Rayon workers and the System allocator are used. Proving includes packing, commitment/OOD, local protocols, the matching entry receipt and final opening; witness generation and source/key setup are outside the timer.

## Homogeneous ADD

The latest pair uses one exact frozen combined runtime and 1,048,576 nonoverflowing u64 additions. Each backend has one warmup and three measured salts.

| Implementation | Chiplet secondary tiling | Prover median ms [min, max] | Verifier median ms |
|---|---|---:|---:|
| Old Boolean R1CS, Rs64 | No | 211.04 [203.74, 232.99] | 4.57 |
| Current word direct | Yes | 205.57 [192.93, 238.86] | 4.52 |

[Current homogeneous comparison](https://github.com/morgana-gpt/zoltraak/blob/3ce60868212190f28a579c9abc7b0043219e8c87/benchmarks/word-chiplets/results/2026-12-18-combined-preallocation/README.md#L3-L18). Ranges overlap. The combined word path reaches comparable performance on this fixture after packed-primary images, factored cubic weights, row-grain folding and written-stack preallocation. Exact proof streams and independent arithmetic/Mask controls pass.

## Matched ADD/AND with varying source fragmentation

All three conditions have 262,144 ADD and 262,144 AND invocations, a fixed inventory of 128 source components per family, identical canonical inputs and identical dense chiplet populations. Only public per-component visit counts change.

| Source distribution | Old RCS/Rs64 prover ms | Current direct word prover ms | Old / word verifier ms |
|---|---:|---:|---:|
| Few large | 126.35 | 127.89 | 4.88 / 4.86 |
| Many small | 156.62 | 171.62 | 5.08 / 8.09 |
| Skewed | 182.37 | 421.20 | 5.87 / 11.89 |

[Matched fragmentation report and controls](https://github.com/morgana-gpt/zoltraak/blob/f45ce272646b2cedf82ed28c82796b6faf419cc0/benchmarks/word-chiplets/results/2026-12-18-mixed-add-and/README.md#L3-L57). The skewed direct opening has 1,560 additive maps and selects an identity basis. Dense weight generation/adjoint work and final opening grow substantially even though dense chiplet occupancy stays fixed. The architecture's load-balancing objective is not achieved by the direct path on this fixture.

## Explicit staged opening on the same skewed fixture

A separate exact-runtime pair compares current direct composition with the existing keyed staged-native-bypass mode. Both retain the same logical inputs/receipt and all proof stages.

| Word opening mode | Prover median ms | Verifier median ms |
|---|---:|---:|
| Direct composed | 424.67 | 12.32 |
| Explicit staged/native bypass | 218.59 | 8.17 |

[Staged/composed report](https://github.com/morgana-gpt/zoltraak/blob/623141c128405953ca2c55425e9e1c872ea20022/benchmarks/word-chiplets/results/2026-12-18-mixed-add-and-staged/README.md#L3-L17). This is a 48.5% word-prover reduction in that pair. The older 182.37 ms old-RCS number belongs to the preceding experiment; no old backend was rerun in this pair. The staged path has a 52.40 ms extra frontier, 27.80 ms T2 rounds and 46.02 ms final opening. It retains public-plan traversal and closes with two ordinary PCS terms instead of the per-source additive-map expansion. There is no witness-sized verifier hint and no auto-selection/default change. Frontier cost and source fragmentation remain active work.

## Earlier attribution reports

The [first current-runtime ADD attribution](https://github.com/morgana-gpt/zoltraak/blob/5046ed0ec278ef3bb0e98a5327a20e4a14fe6331/benchmarks/word-chiplets/results/2026-12-18-add-attribution/README.md#L3-L58) measured 207.34 versus 268.65 ms before the recent optimizations. Separate experiments measured [packed image generation](https://github.com/morgana-gpt/zoltraak/blob/6cb0a134b04f3ced8aad97ae08eafbccfd19798d/benchmarks/word-chiplets/results/2026-12-18-packed-images/README.md#L3-L22), [factored cubic arithmetic](https://github.com/morgana-gpt/zoltraak/blob/74f5586b0920fe2aa89df9b4671fc1969ac4659c/benchmarks/word-chiplets/results/2026-12-18-factored-cubic/README.md#L40-L68), [both changes together](https://github.com/morgana-gpt/zoltraak/blob/afb8dbd0eb881f2b315b46f633c88dd1d5c9562c/benchmarks/word-chiplets/results/2026-12-18-combined-images-cubic/README.md#L3-L20), and [the row-grain/resize diagnostic](https://github.com/morgana-gpt/zoltraak/blob/1331e82a8501ef18e174d2f7ce2c71efe419d44f/benchmarks/word-chiplets/results/2026-12-18-row-grain-fold/README.md#L15-L42). These are separate runs; their gains must not be added.
