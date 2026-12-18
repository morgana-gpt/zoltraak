# Matched old/direct/staged/fused complete proofs

Fused transport improves the fragmented ADD/AND fixtures but regresses homogeneous workloads. The million-ADD direct word path remains 2.5% slower in median than old RCS/Rs64 in this run, with overlapping ranges. The fused prototype is not a universal replacement and no default or automatic schedule is selected.

Complete proving medians, milliseconds:

| Condition | Old RCS/Rs64 | Direct factored word | Staged native bypass | Fused frontier/T2 |
|---|---:|---:|---:|---:|
| few large | 129.95 | 139.44 | 178.51 | 235.26 |
| many small | 150.93 | 166.03 | 176.59 | 142.41 |
| skewed | 170.27 | 425.92 | 192.00 | 176.68 |
| million add | 208.69 | 213.84 | 335.09 | 362.08 |

Complete verification medians, milliseconds:

| Condition | Old RCS/Rs64 | Direct factored word | Staged native bypass | Fused frontier/T2 |
|---|---:|---:|---:|---:|
| few large | 4.91 | 4.87 | 6.75 | 5.31 |
| many small | 5.05 | 8.17 | 7.32 | 6.73 |
| skewed | 5.80 | 12.58 | 8.17 | 8.59 |
| million add | 4.58 | 4.56 | 5.73 | 4.66 |

[ranges.csv](ranges.csv) contains every cell's measured min/median/max and proof sizes. For example, many-small fused proving ranges from 127.78 to 181.17 ms while old ranges from 139.20 to 163.62 ms; skewed fused ranges from 166.07 to 218.28 ms while old ranges from 164.10 to 184.26 ms. These are four-sample descriptive results, not confidence intervals or a parity claim.

All modes run from the same frozen producer library, compiled from `81eaa7abc85080043eb1f1ec37a317918e8bba17`. The [driver](https://github.com/morgana-gpt/zoltraak/blob/770a388729e578f02bd3e18f1204a0754f872158/benchmarks/word-chiplets/fused_matrix.rs#L140-L169) uses one warmup and four fresh measured salts. Cyclic backend order places every backend in each measured position exactly once per condition. Four native workers, four Rayon workers, the System allocator, identical operand/result frames and identical entry receipt [0,1,nonce] are used. Source/witness generation and key preparation are outside proving timers and retained separately. Proving includes primary packing, commitment/OOD, arithmetic, actual receipt permutation, both tilings and matrix authentication, and the final WHIR opening. Old uses pack_frames then prove_owned; word modes use prove_profiled including packing. Outer time includes return-scope cleanup. No stage, grinding or security parameter is omitted; pinned inverse rate is 1, challenge field E128 and per-round target 125 bits.

There are 80 sampled accepted complete proofs, 16 byte-identical traced repeats and 44 freshly generated wrong ADD/AND/nonce proofs that all reject. The original 36 mixed old/direct/staged proof streams are also byte-identical to the retained `86caf204` matrix. The distinct keyed fused mode necessarily has a different transcript. The [full executable gate](../2026-12-18-fused-transport-full/README.md) also covers zero/odd prefixes, affine constants, both permutation lanes and rejection of a changed terminal image when its routed coefficient is zero. This benchmark measures arithmetic bags and a receipt, not EVM execution, resource lifetime or call termination.

All three mixed layouts contain 262,144 ADD and 262,144 AND invocations and 128 declared components per family, plus entry component 1. Few-large uses one active component per family; many-small uses 128 × 2,048; skewed uses 196,608 + 4 × 517 + 123 × 516 per family. Source components and row definitions remain constant across layouts. Each arithmetic frame has three source words. ADD is nonoverflowing u64 a+b=sum: the word image has literal outgoing carry zero and the full a XOR b XOR sum residual carrier. The old Boolean circuit checks the same relation with 65 rows, padded to 128; AND uses 64 rows. No FieldMul substitute or mismatched relation is used. The separate homogeneous anchor has 1,048,576 ADD frames plus the same receipt and two source components.

Public geometry:

| Condition | Primary words | Primary tiles | T2 visit pieces including receipt | Original composed additive maps | Fused routing pieces | Fused rounds: visit + row + component |
|---|---:|---:|---:|---:|---:|---|
| few large | 1,572,865 | 5 | 3 | 6 | 10 | 18 + 3 + 9 |
| many small | 1,572,865 | 513 | 257 | 768 | 1,026 | 11 + 3 + 9 |
| skewed | 1,572,865 | 1,041 | 521 | 1,560 | 2,082 | 18 + 3 + 9 |
| million ADD | 3,145,729 | 3 | 2 | 3 | 7 | 20 + 3 + 1 |

Mixed live/padded images are 2,097,154 / 2,097,172 in every layout; the homogeneous anchor has 5,242,882 / 5,242,903. Thus the severe composed skew regression is not explained by secondary zero padding. PCS written/domain sizes are 1,605,632 / 2,097,152 words for mixed cases and 3,211,264 / 4,194,304 for the anchor, matching old headers' word-domain logs 21 and 22. Do not confuse old bit-coordinate view axes with additional stored words.

Direct composed opening uses 258 / 4,098 / 32,769 / 130 scalar PCS basis columns in the four conditions; its A payload is 264,192 / 4,196,352 / 33,555,456 / 133,120 bytes. Skew chooses the public identity-basis fallback. Staged and fused reduce to one ordinary primary evaluation, plus OOD, and use two scalar columns with 2,048-byte A payload. Their verifier still traverses the public matrix/tiling descriptors; constant scalar handoffs do not imply logarithmic time for arbitrary public plans or add a witness-size hint.

The following phase medians are independently summarized from the complete word proofs. They are not added to reconstruct a median or attributed wholesale to one optimization. The fused column called coefficient construction includes actual E128 materialization; staged T2 uses implicit equality pieces and its local frontier is separate.

| Condition | Mode | Local frontier | Image gather | T2 coefficients | T2/fused rounds | Visit projection | Matrix rounds | T1 rounds |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| few large | staged | 33.44 | 0.03 | 0.01 | 8.41 | 5.65 | 0.11 | 5.45 |
| few large | fused | 0.00 | 5.89 | 56.20 | 18.47 | 4.08 | 0.11 | 5.91 |
| many small | staged | 27.08 | 0.16 | 0.17 | 35.66 | 8.61 | 0.11 | 5.46 |
| many small | fused | 0.00 | 1.51 | 18.51 | 8.69 | 8.41 | 0.12 | 5.03 |
| skewed | staged | 36.93 | 0.22 | 0.39 | 26.29 | 10.46 | 0.11 | 5.75 |
| skewed | fused | 0.00 | 4.19 | 37.34 | 15.14 | 9.73 | 0.11 | 5.73 |
| million add | staged | 85.32 | 0.00 | 0.00 | 30.66 | 20.28 | 0.01 | 10.90 |
| million add | fused | 0.00 | 4.65 | 81.52 | 33.55 | 22.84 | 0.01 | 11.41 |

[Word phase data](word-phases.csv) also record packing, production M+T2 gather, commitment/OOD, local families, permutation and the complete opening. At skew, direct public transpose/batching is 81.26 ms and its final opening 275.69 ms in median, versus fused's 74.53 ms transport and 44.40 ms opening. At million ADD, direct's local family check is 61.08 ms, commitment/OOD 51.19 ms and final opening 76.85 ms; fused's are 62.04, 50.39 and 66.92 ms, with another 155.07 ms in transport. These boundaries differ; a complete stage difference must not be called solely T2 cost.

[Old phase data](old-diagnostic-phases.csv) are the one salt-1 byte-identical trace, not warmed medians. All nested spans and public lengths are retained in the raw reports. For example, its million-ADD commitment is 50.03 ms, common quadratic layer 43.50 ms, initial tiling 18.21 ms, universal contraction 6.22 ms and PCS opening 89.49 ms. These nested scopes should not be indiscriminately summed.

Measured/recorded buffer capacities, MiB:

| Condition | Staged frontier prefixes | Staged T2 state after first bind | Fused initial E128 weights | Fused initial E128 image | Whole four-mode process peak RSS |
|---|---:|---:|---:|---:|---:|
| few large | 32.00 | 16.00 | 32.00 | 32.00 | 261.96 |
| many small | 32.00 | 16.36 | 32.00 | 32.00 | 265.23 |
| skewed | 32.00 | 16.36 | 32.00 | 32.00 | 398.41 |
| million add | 80.00 | 40.00 | 80.00 | 80.00 | 495.70 |

The phase payload capacities are not simultaneous whole-process peaks. RSS is measured per condition process containing all four modes, so it cannot be attributed to an individual mode. Fused currently materializes both E128 image and coefficient prefixes; it eliminates neither dense table, unlike the existing implicit staged T2 kernel. It avoids component × maximum-visits rectangles and per-source PCS additive-map expansion, but this first implementation pays substantial linear materialization cost.

The measured next target is the [coefficient producer](https://github.com/morgana-gpt/zoltraak/blob/927737472bef8ffd87de896646561da688e4606c/src/word_chiplets/fused_coefficients.rs#L299-L329): repeated exact low-prefix construction and per-word high scaling/additive-map application, plus the initial image/weight expansion. Its homogeneous coefficient medians are 56.20 ms for few-large and 81.52 ms for million ADD; quadratic rounds are 18.47 and 33.55 ms. The matrix is about 0.11 or 0.01 ms and is not the target. Further source/phase evidence should precede a bounded proof-neutral kernel rewrite. No automatic planner, packing-axis change, security change or wider performance claim is introduced.

[manifest.json](manifest.json), [summary.json](summary.json) and the four raw reports retain the exact source/dependency/executable/proof hashes, all samples, key metadata, public counts/tiles, profiles, diagnostic span trees and rejection results. The driver was compiled from `770a388`; the extraction script is separate. The frozen binary and proof files remain under `/home/codex/work/evm-message-proof-artifacts/word-chiplets/fused-transport-v1/comparison`, with an external 24 GiB process cap. No binary or generated build library is committed.
