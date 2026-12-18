# Balanced checked-BE reference versus global coefficient blocks

The global list of disjoint coefficient blocks improves all four full-prover medians in this paired experiment and removes the earlier many-small scheduling failure. Several ranges overlap and some individual salts regress. This supports the global scheduler for the opt-in fused path, not an automatic transport-mode choice or parity with old Rs64.

Complete proving medians, milliseconds:

| Condition | BE reference fused | Global-block fused | Change |
|---|---:|---:|---:|
| few large | 220.21 | 189.81 | -13.8% |
| many small | 161.63 | 139.44 | -13.7% |
| skewed | 182.37 | 172.50 | -5.4% |
| million add | 326.37 | 298.84 | -8.4% |

Complete verification medians, milliseconds:

| Condition | BE reference | Global blocks |
|---|---:|---:|
| few large | 5.26 | 5.32 |
| many small | 6.61 | 6.62 |
| skewed | 8.57 | 8.61 |
| million add | 4.59 | 4.61 |

Every measured min/median/max is in [ranges.csv](ranges.csv). Many-small ranges are 121.47–166.15 ms reference and 127.33–157.21 ms candidate; skewed ranges are 165.75–186.18 and 164.78–185.23 ms. Million-ADD ranges are 312.92–386.10 and 287.08–340.24 ms. These are four-sample descriptions, not confidence intervals. In the separate [matched four-mode table](https://github.com/morgana-gpt/zoltraak/blob/66a445186a53bd22bc470901048afcd372346160/benchmarks/word-chiplets/results/2026-12-18-fused-matrix/README.md#L3-L26), old Rs64 is 208.69 ms and factored-direct word is 213.84 ms on million ADD. Factored-direct includes secondary tiling. The new 298.84 ms fused result does not supersede that fastest measured homogeneous word path; old/direct modes were not remeasured here.

The two libraries are the accepted BE runtime `ebb8aa61` and focused global-block runtime `7f0e07b`, whose core leaf is [1d06309](https://github.com/morgana-gpt/zoltraak/blob/1d06309c9d36be78abd61903761b5310822e1d4c/src/word_chiplets/fused_coefficients.rs#L427-L545). Both support BE and preserve its actual accepted fused controls, as recorded by the [combined gate](../2026-12-18-fused-global-blocks-be-gate/README.md). The production change is confined to coefficient scheduling/cache work; initial E128 image/weight arrays remain materialized. Field/security parameters, program keys, transcript and verifier are unchanged.

One controller alternates requests between two persistent warmed child processes, with exactly one proof request active at a time. Each child prepares its key/pool once and generates the same salted operand/result frames outside its prover timer. There is one warmup and four fresh measured salts, with each backend occupying each measured order position twice. Four native workers, four Rayon workers, System allocator, inverse rate 1 and the pinned 125-bit per-round target are fixed. IPC, key/witness generation and proof-file output are outside timers; primary packing, commitment/OOD, local IOPs, actual receipt permutation, fused functional/T2 reduction, M/T1, WHIR and producer return cleanup are included. All attached children exit zero and are reaped; cancellation cleanup is explicit.

All 40 sampled complete proofs accept, eight traced repeats are byte-identical, all 22 newly generated wrong ADD/AND/nonce proofs reject, all 35 reference/candidate valid/diagnostic/false stream pairs match, and all 20 retained reference proof anchors match the earlier frozen experiment. These are arithmetic bags plus an entry receipt, not a connected EVM trace or call-termination claim.

All three mixed conditions use 262,144 nonoverflowing u64 ADD and 262,144 bitwise AND invocations, 128 declared components per family and entry component 1. Partition counts are one active component per family; 128 × 2,048; or 196,608 + 4 × 517 + 123 × 516. Source inventory and canonical logical inputs stay fixed across partitions. Each arithmetic frame has three source words, and all modes bind the identical [0,1,nonce] entry. The homogeneous anchor has 1,048,576 ADD invocations plus the receipt.

Mixed primary/live-image/padded-image counts are 1,572,865 / 2,097,154 / 2,097,172, identical across partitions. The anchor has 3,145,729 / 5,242,882 / 5,242,903. Primary tile counts are 5 / 513 / 1,041 / 3, and T2 visit pieces including the receipt are 3 / 257 / 521 / 2. Public canonical address axes and verifier descriptor traversal remain unchanged. There is no witness-size hint, component × maximum-visits allocation or cache-based acceptance cap.

Coefficient materialization medians, milliseconds:

| Condition | BE reference | Global blocks |
|---|---:|---:|
| few large | 54.04 | 33.15 |
| many small | 18.21 | 16.99 |
| skewed | 39.01 | 26.35 |
| million add | 77.74 | 53.70 |

The coefficient medians improve on every condition. Many-small's whole-proof median improves 22.19 ms while its coefficient median improves only 1.22 ms, so the full difference must not all be attributed to this kernel. Other phase measurements vary; individual medians are not added into an outer median. [summary.json](summary.json) and the raw reports retain all packing, commitment/OOD, family, permutation, coefficient, sumcheck, M/T1 and opening times plus byte-identical diagnostic spans. The earlier per-row candidate's 60.46 ms many-small coefficient failure is recorded in a separate experiment, not substituted as this run's reference.

Peak process RSS, KiB:

| Condition | BE reference | Global blocks |
|---|---:|---:|
| few large | 222080 | 215852 |
| many small | 187256 | 191692 |
| skewed | 195300 | 192116 |
| million add | 473308 | 456860 |

RSS includes each child's key/witness preparation, warmup, samples, diagnostic and false proofs. Candidate peaks are lower on three conditions and higher on many-small; no uniform memory-reduction claim follows. The retained prefix-tensor budget is 16 MiB plus public metadata; uncached intersection tensors are at most 64 KiB per active worker. E128 image and coefficient payloads are still present.

[manifest.json](manifest.json), [summary.json](summary.json), [ranges.csv](ranges.csv) and all four raw reports retain exact source/library/executable/proof/header hashes, inputs, public counts/layouts, profiles and controls. Driver source is `7dca6b0`; runtime sources are `ebb8aa61` and `7f0e07b`. Binaries and proof files remain at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/fused-global-blocks-be-v1/comparison`, with a 24 GiB external cap per child. No executable/build library is committed and no transport default is changed by this report.
