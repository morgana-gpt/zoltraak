# Direct native claims: small matched staged comparison

The keyed native-bypass mode removes the extra frontier for ordinary local claims. On the bounded matched run, complete prover medians move from **39.13 to 33.20 ms** for native-only FieldMul, **130.19 to 124.76 ms** for the equal mixed fixture, and **132.74 to 113.77 ms** for the field-dominant mixed fixture. All 24 sampled complete proofs verify; all six generated complete false proofs reject. This is an incremental staged comparison, not a new old-RCS or full-EVM comparison.

| Fixture | Existing staged prover ms, median [min, max] | Native bypass ms, median [min, max] | Existing / bypass verifier ms | Peak RSS MiB, existing / bypass |
|---|---:|---:|---:|---:|
| 65,536 native-only FieldMul calls | 39.13 [32.35, 45.04] | 33.20 [32.67, 35.56] | 3.95 / 3.96 | 25.04 / 24.32 |
| 65,536 each FieldMul/And/Add, many source components | 130.19 [128.74, 130.78] | 124.76 [120.09, 127.29] | 7.98 / 7.84 | 62.20 / 59.47 |
| Ragged field-dominant, many source components | 132.74 [124.65, 133.19] | 113.77 [112.93, 125.43] | 10.00 / 9.90 | 59.12 / 61.16 |

The native-only and field-dominant ranges overlap. These are three measured salts after one warmup, not confidence intervals. Both modes use the same frozen library, matching salted logical records, nonunit field coefficients, affine constants, public counts and dense occupancy. They use four native and four Rayon workers, System allocation, the same 24 GiB address-space cap, and the same pinned 125-bit round-by-round target/grinding. Outer prover time includes packing and return cleanup; source/key preparation and witness generation are separate. None of these three arithmetic fixtures has a bus plan in either mode. The complete controls separately exercise actual paired-E permutation obligations.

| Directly affected stage | Native-only, existing / bypass | Equal mixed, existing / bypass | Field-dominant mixed, existing / bypass |
|---|---:|---:|---:|
| Local frontier, ms | 2.870 / 0.001 | 18.127 / 15.905 | 14.271 / 7.787 |
| Frontier port count | 3 / 0 | 11 / 8 | 11 / 8 |
| Native terms entering T2 directly | 0 / 3 | 0 / 3 | 0 / 3 |
| Frontier prefix allocation, bytes | 3,145,728 / 0 | 11,534,336 / 8,388,608 | 9,830,400 / 1,572,864 |
| T2 sumcheck, ms | 2.612 / 3.073 | 35.328 / 32.734 | 32.202 / 33.206 |
| Final opening, ms | 22.322 / 19.320 | 26.774 / 27.202 | 32.767 / 30.536 |

The native-only extra frontier is gone, as confirmed by zero ports and zero frontier prefix allocation. T2 remains necessary. Its measured span increases in two fixtures. Actual field-dominant peak RSS increases despite a smaller frontier buffer; the maximum covers the entire process, including all salts and false-proof generation. Payload counters are not a peak-memory bound.

The new schedule intentionally changes the key and Fiat–Shamir transcript, so proof bytes and grinding work differ. The final PCS code is unchanged; its timing moves in both directions. The outer differences must not all be attributed to eliminated frontier work, and phase medians must not be summed to reconstruct an outer median. The retained old staged mode remains byte-identical to its earlier proof streams.

Native-only geometry is 196,608 primary/live image words and 196,629 padded images. The equal fixture has 655,360 primary, 720,896 live and 720,909 padded image words. The field-dominant fixture has 172,032 FieldMul plus 12,288 each And/Add calls, 602,112 primary, 614,400 live and 917,517 padded image words. These dimensions are identical across the two modes; the runner checks them for every measured salt.

Implementation and authentication limits are in the [complete-proof report](https://github.com/morgana-gpt/zoltraak/blob/1067dd4d1e3a53f71c119ee4f156bc0662f4f721/benchmarks/word-chiplets/results/2026-12-18-native-bypass-checks/README.md#L3-L21). Whole claims bypass only when all their terms are ordinary. A mixed local claim retains its entire target/list in the packed frontier. Fresh native/frontier transport weights are sampled after the frontier terminal values are fixed. Both paired K permutation lanes, original high selectors, affine constants and old-mode compatibility are retained.

This adds no proof hint and no logarithmic-verifier guarantee for arbitrary public plans. It does not share native operation rounds with the ring-switch frontier. Ring-only million-addition benchmarking is intentionally not repeated: this mechanism cannot remove its additive frontier.

`manifest.json` records exact frozen library hashes, the compiler/process commands, actual per-process RSS and all 24 proof hashes. The six raw JSON reports retain every sample and phase; `summary.json` contains medians. Frozen runtime source is `2ecf1a33607ddd32c3a458eabe40a9e8b7556832`; benchmark source is `960d1dfac8a700c6cb83b8c71247bedd5c302ff3`. Artifacts: `/home/codex/work/evm-message-proof-artifacts/word-chiplets/native-bypass-comparison-v1`.

```sh
python3 benchmarks/word-chiplets/native_bypass_bench_run.py \
  /home/codex/work/evm-message-proof-artifacts/word-chiplets/native-bypass-v1/runtime-manifest.json OUTPUT
```
