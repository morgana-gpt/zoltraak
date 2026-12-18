# Native terminal weights and affine-constant contraction

The same complete mock proof matrix now proves about 2.9 times faster for the equal mix and 6.5 times faster for the FieldMul-dominant mix. Complete round-one proof files are byte-identical in all 22 fixtures. This validates an implementation optimization of the existing transcript; this pass does not add chiplet families, change the protocol schedule, or establish EVM throughput.

Baseline runtime: `4d8d203b93f6bf576067d5ad525e38edb05df262`. Optimized runtime: `af7f55c009d4a6ff4f2764c276b36406474ced9f`. The optimized source is contained in the published experimental branch, verified at remote head `5b15ed9da28d0d000fc2c6b7ec404c31f53370ac` when this report was prepared.

## What changed

The prover now expands dense [equality weights with native F128 arithmetic](https://github.com/morgana-gpt/zoltraak/blob/af7f55c009d4a6ff4f2764c276b36406474ced9f/src/word_chiplets/weight_table.rs#L1-L53), rather than evaluating an equality product over address bits separately at every index. FieldMul's [all_weights](https://github.com/morgana-gpt/zoltraak/blob/af7f55c009d4a6ff4f2764c276b36406474ced9f/src/word_chiplets/rs64_field.rs#L57-L68) expands a common equality table once and scales it for the three ports. Boolean ring functionals retain their original map; the implementation uses the accelerated equality expansion when constructing their dense weights.

The verifier obtains the known affine offset using [affine_constant](https://github.com/morgana-gpt/zoltraak/blob/af7f55c009d4a6ff4f2764c276b36406474ced9f/src/word_chiplets/functional.rs#L90-L119). The [caller](https://github.com/morgana-gpt/zoltraak/blob/af7f55c009d4a6ff4f2764c276b36406474ced9f/src/word_chiplets/protocol.rs#L479-L485) therefore avoids a full primary-matrix MLE contraction at a dummy zero point. The terminal matrix MLE is still evaluated correctly through the existing Frobenius rank-one expansion.

## Matched execution and byte equality

This repeats the [baseline matrix and methodology](../2026-12-18-load-tiling/README.md): 22 fixtures; 12,288 and 196,608 invocations; three primary words per invocation; the same FieldMul64, And64 and one-limb modular Add64 relations; the same matrix with a nonunit field coefficient; and the same declared source distributions and padding.

The unchanged driver source has SHA-256 `154443c7e4185fe1acd72777810a6e073488e71103f6a1aa6006fe93da81385a`, verified against the baseline driver commit. Each runtime has one warmup and three measured proofs per fixture, changing the deterministic witness salt each round. All 88 logical checksums, salts, public counts, layouts, image sizes and proof byte lengths match. All 22 retained first-measured proof files match byte for byte; their full SHA-256 hashes are recorded in [comparison.json](comparison.json). The baseline retained only round one, so byte-equality is not claimed for the other salts.

The optimized run accepted all 88 complete valid proofs and rejected three generated malformed-result proofs, one per family in the smaller first fixture. It used the System allocator, four observed native workers and four observed Rayon workers, with `RAYON_NUM_THREADS=4`, on the same EPYC 7443P. It ran without other agents' native builds or benchmarks, on 2026-12-18 00:34:32–00:34:53 UTC. The measured phase, including diagnostics, validation and file output, took 19.53 seconds. The earlier clean baseline measured phase took 37.25 seconds; these whole-process durations include verifier work and are not per-proof times.

## Complete prover and verifier comparison

All rows below have 196,608 invocations and 589,824 primary words. Times are medians of three full accepted proofs, in milliseconds. Outer prover time includes return-scope cleanup. The equal mix has 65,536 live/padded invocations per active family. In each dominant mix, that family has 172,032 / 262,144 live/padded invocations and the others 12,288 / 16,384. Distribution comparisons within a composition have identical dense counts and padding.

| Composition and source distribution | Baseline prover | Optimized prover | Speedup | Baseline verifier | Optimized verifier |
|---|---:|---:|---:|---:|---:|
| Equal, few big | 369.90 | 128.52 | 2.88× | 6.14 | 5.53 |
| Equal, balanced | 372.86 | 126.46 | 2.95× | 17.29 | 11.82 |
| Equal, many tiny | 372.38 | 130.08 | 2.86× | 290.40 | 164.89 |
| Equal, skewed | 364.08 | 116.34 | 3.13× | 173.83 | 100.07 |
| Equal, balanced + 3,072 unvisited | 376.58 | 138.94 | 2.71× | 17.79 | 12.18 |
| Field dominant, few big | 983.49 | 151.89 | 6.48× | 6.79 | 5.87 |
| And dominant, few big | 295.77 | 141.98 | 2.08× | 7.12 | 6.13 |
| And dominant, balanced | 299.98 | 149.15 | 2.01× | 42.34 | 25.90 |
| And dominant, many tiny | 302.67 | 152.27 | 1.99× | 843.04 | 481.59 |
| And dominant, skewed | 292.96 | 149.63 | 1.96× | 485.33 | 280.25 |
| Add dominant, few big | 324.75 | 154.81 | 2.10× | 7.21 | 6.16 |

The batch/transpose stage accounts for most of the prover improvement:

| Composition, few-big sources | Baseline batch/transpose | Optimized batch/transpose | Optimized final sumcheck + PCS |
|---|---:|---:|---:|
| Equal | 245.99 | 12.98 | 87.20 |
| Field dominant | 849.48 | 24.85 | 94.88 |
| And dominant | 161.91 | 23.86 | 82.64 |
| Add dominant | 197.07 | 31.28 | 74.27 |

For the optimized equal few-big case, median phases are layout 0.11, primary packing 1.51, fused matrix/gather 2.70, commitment/OOD 11.24, local chiplet checks 10.72 combined, batch/transpose 12.98, and final sumcheck/PCS 87.20 ms. Its outer median is 128.52 ms, with measured range 124.65–130.21 ms. Phase medians do not necessarily sum to the total median. Cleanup is 0.08 ms here and about 4.5 ms in the large Add-dominant case; both are included in the outer totals.

The sequential fused M/gather loop is unchanged. In the equal few-big proof it is now about 2.1% of prover time, because the dominant weight-generation cost was removed. Separate primary/secondary layout, M-only, gather-only and fused diagnostics were repeated unchanged and are retained in [tiling-samples.csv](tiling-samples.csv) and [summary.json](summary.json). No speedup is attributed to the unchanged tiling loop.

## Remaining interpretation

Dense chiplet checks still pool visits across source components. For the four equal source partitions, their combined medians are approximately 10.7 / 11.1 / 12.2 / 11.4 ms. Overall prover differences also include grinding and final-opening variation from distinct public layouts. With three samples, these numbers do not isolate a parallel worker load-balancing penalty or justify treating small differences as statistically significant.

The verifier improvement is substantial for fragmented public layouts, but its descriptor cost remains high: many-tiny equal is 164.89 ms and many-tiny And-dominant is 481.59 ms. Correct Frobenius-term evaluation still walks public tiles and matrix entries. The affine-only pass removes duplicate matrix work; it does not remove this remaining contraction. No direct Phi-at-a-non-Boolean-point shortcut was used.

The next dominant measured prover stage is the final primary word-opening sumcheck and PCS, rather than local FieldMul64 checks or secondary gathering. The two runtime changes were measured together, so this report does not independently attribute every millisecond between the native-weight and affine-constant changes.

## Reproduction and data

The runner now accepts an explicit frozen manifest and expected source. The command was:

```text
python3 benchmarks/word-chiplets/load_run.py <new-output-directory> --frozen-dir /home/codex/work/evm-message-proof-artifacts/word-chiplets/native-weights-whir --manifest native-weights-manifest.json --expected-source af7f55c009d4a6ff4f2764c276b36406474ced9f
```

It freezes exact Cargo-reported rlibs and proc-macro shared libraries before compiling the unchanged driver. [build-manifest.json](build-manifest.json) records hashes, worker settings, commands and execution intervals. The raw records, frozen executable/libraries and actual proof files remain under `/home/codex/work/evm-message-proof-artifacts/word-chiplets/load-tiling-native-weights-v1/`; [evidence.json](evidence.json) records hashes for the measured records and proof files.

Run [load_compare.py](../../load_compare.py) on the baseline `measured-clean` and optimized `measured` directories to recheck the public-input invariants, all 88 checksums/sizes and all 22 full retained proof files. [comparison.csv](comparison.csv) contains per-case baseline/optimized median/min/max phase values. [proof-runs.csv](proof-runs.csv), [occupancy.csv](occupancy.csv), [tiling-samples.csv](tiling-samples.csv) and [summary.json](summary.json) retain the optimized observations. The baseline data is unchanged in its sibling directory. No proof binaries, build products, peak-memory estimates or gas-throughput claims are published in this report.
