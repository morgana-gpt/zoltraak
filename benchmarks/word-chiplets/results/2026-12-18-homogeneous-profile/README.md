# Warmed homogeneous Add and remaining direct-opening costs

For 1,048,576 identical nonoverflowing u64 additions, direct word opening remains 32.7% slower than the old complete Rs64 proof. It substantially improves the dense word baseline, but has not reached old-protocol parity.

| Complete prover, including primary packing | Median ms | Three fresh-salt samples, min–max ms |
|---|---:|---:|
| Old Boolean/Rs64 | 217.14 | 208.71–218.85 |
| Word, dense closing sumcheck | 601.09 | 593.52–601.69 |
| Word, grouped direct sparse opening | 288.17 | 282.14–334.27 |

Each mode uses the same three private words per addition, the same public entry receipt, and full commitment, arithmetic, permutation and WHIR stages. This is isolated arithmetic, not an EVM benchmark. Four native and four Rayon workers, System allocation, one warmup, three measured salts, the same pinned 125-bit round-by-round target and 128-bit challenge field were used. Source/key and witness generation are outside prover timers and recorded separately. Outer timings include return-scope cleanup. Twelve sampled complete proofs verify, three actual wrong-sum proofs reject, and four diagnostic proofs are byte-identical to retained streams. Maximum child RSS, including driver compilation, was 563.4 MiB under a 24 GiB address-space cap.

The [driver](https://github.com/morgana-gpt/zoltraak/blob/d10bc3b6dcc10a240cf4760f5e501b3005f7a0b8/benchmarks/word-chiplets/homogeneous_profile.rs#L20-L208) and [frozen-runtime runner](https://github.com/morgana-gpt/zoltraak/blob/d10bc3b6dcc10a240cf4760f5e501b3005f7a0b8/benchmarks/word-chiplets/homogeneous_run.py#L1-L86) retain exact scope and linkage. Raw [report](report.json), [samples](samples.json), [summary](summary.json), [proof hashes](proof-hashes.json) and [manifest](manifest.json) are supplied. Native artifacts remain at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/homogeneous-profile-v1`.

## Separately scoped local references

| Reference | Median ms | What it includes |
|---|---:|---|
| Standalone old Rs64, already evaluated ABC | 43.36 | RS64 message, fold, cubic reduction, normalization; no transcript, commitment or PCS |
| Standalone old Rs64, starting with source words | 58.30 | Above plus source scatter and Boolean linear maps |
| Conditional word Add local IOP | 75.98 | Arithmetic, transcript/grinding, normalization and ring-map claims; no commitment or PCS |
| Prepare the five Add input arrays | 19.95 | Standalone driver preparation, outside the local IOP timer |

The local IOP is read with the actual verifier and its terminal functional is checked against the known arrays outside its timer. This direct-data check is not a commitment protocol. Old standalone ABC and new local timings have different input and transcript boundaries; their ratio is not a complete-protocol speedup. The five word ports use the full initial residual a XOR b XOR sum, with only its low bit constrained zero.

## Homogeneous phase attribution

The following are per-phase medians from the three complete word proofs; independent medians need not add to the whole-proof median.

| Phase | Dense word ms | Direct word ms |
|---|---:|---:|
| Primary packing | 10.71 | 13.52 |
| Fused matrix and secondary gather | 20.51 | 20.76 |
| Commitment and OOD | 69.49 | 100.91 |
| Add local protocol | 74.67 | 76.89 |
| Terminal weights and primary adjoint | 181.97 | 0.057 |
| Closing field-table preparation | 78.35 | 0 |
| Closing full-primary sumcheck | 55.67 | 0 |
| WHIR opening | 81.80 | 82.69 |
| Opening-owned cleanup | 13.00 | 0.52 |
| Return-scope cleanup outside inner total | 4.80 | 0.011 |

Both modes have 3,145,729 logical primary words, 3,211,264 written PCS words and a 4,194,304-word PCS domain. Images contain 5,242,882 live and 5,242,903 padded words. Dense closing additionally constructs two full-domain F128 tables, 128 MiB. Direct sparse opening uses three additive maps sharing one kernel group, two point terms and a 130-column basis with 133,120 bytes of A payload. These are different algebraic opening representations of the same required functional.

A separate fixed-salt trace, byte-identical to each measured proof, records old outer 238.02 ms and direct outer 279.46 ms. Old local common reduction is 44.11 ms; new packed-operand preparation is 2.99 ms, Boolean arithmetic 63.66 ms and five raw-slice normalizations total 7.05 ms. The shared first-message kernels are 16.40/16.12 ms and folds 3.21/3.55 ms. New initial four-field table materialization is 14.60 ms. Cubic responses/binds are 18.63 ms old versus 22.06 ms new, including 3.61 versus 11.05 ms binds. This evidences extra new table construction and compaction work; the map constant is not the main large-batch cost. The local Phi grind is 0.11 ms and map construction 0.25 ms in this stream. These diagnostic spans are not warmed medians and do not establish a portable causal decomposition of the entire outer-time gap. The raw report retains nested paths to avoid double-counting child spans.

## Fragmented identity opening: diagnostic attribution

These two single fixed-salt diagnostic runs reproduce earlier complete proof bytes; they are not a new benchmark sweep or warmed medians.

| Phase, ms | Equal many-tiny | Field-dominant many-tiny |
|---|---:|---:|
| Whole proof | 151.75 | 247.00 |
| Factored descriptor construction | 17.71 | 38.02 |
| Public geometry/basis selection | 1.05 | 31.23 |
| Dense image weight tables | 13.42 | 11.77 |
| Primary adjoint | 2.45 | 6.82 |
| Opening claim preparation | 1.61 | 31.20 |
| Identity initial basis | 2.41 | 9.79 |
| Whole WHIR opening, including basis | 89.68 | 101.02 |
| WHIR projection child spans | 17.53 | 22.04 |
| WHIR fold rounds excluding projection children | 45.79 | 43.39 |
| Opening-owned cleanup | 0.34 | 0.32 |
| Return-scope cleanup outside inner total | 0.29 | 0.62 |

Public factor geometry is computed twice, and nearly all of field-dominant selection and claim preparation is this same geometry: 31.23 + 30.74 ms. Descriptor construction is also paid before discovering that identity basis will be used. Both identity openings use 16,384 coordinate columns plus OOD, a 16.001 MiB initial A payload. This narrows the next bounded change to constructing/caching public geometry once and replacing repeated linear group searches; no optimization is included in these measurements.

## Corrected map-only synthetic input

The earlier map-only experiment used an all-zero residual carrier, which was synthetic and not the canonical full a XOR b XOR sum port. Actual complete canonical proofs were unaffected. The corrected [map-only samples](ring-map-v2.json) retain the full synthetic affine carrier relation and only zero its low bit: map construction 0.2217 ms, target 0.0607 ms, five functionals 0.0221 ms, complete claim block excluding map 0.1021 ms. Preparation of the synthetic field slices and all transcript/grinding costs are excluded. The earlier sample is preserved under its original scope; neither microbenchmark replaces the complete-proof measurements above.
