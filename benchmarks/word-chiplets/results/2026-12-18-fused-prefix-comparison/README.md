# Balanced exact-prefix/flat-block candidate comparison

The candidate improves the few-large and million-ADD fused proofs, but materially regresses many-small. It is not ready for adoption. The many-small coefficient producer loses parallelism because each small row is processed before the next; its per-piece chunk dispatch has only one task. Sharing equality tensors succeeds, but that scheduling choice is a failure on the fragmented workload.

Complete proving medians, milliseconds:

| Condition | Old RCS/Rs64 | Reference fused | Candidate fused | Candidate versus reference |
|---|---:|---:|---:|---:|
| few large | 125.01 | 224.14 | 181.85 | -18.9% |
| many small | 155.64 | 165.47 | 214.90 | +29.9% |
| skewed | 171.45 | 186.88 | 183.04 | -2.1% |
| million add | 205.67 | 318.52 | 295.48 | -7.2% |

Complete verification medians, milliseconds:

| Condition | Old RCS/Rs64 | Reference fused | Candidate fused |
|---|---:|---:|---:|
| few large | 5.08 | 5.26 | 5.24 |
| many small | 4.98 | 6.57 | 6.58 |
| skewed | 5.80 | 8.54 | 8.52 |
| million add | 4.66 | 4.54 | 4.61 |

Every min/median/max and process peak is retained in [ranges.csv](ranges.csv). For example, many-small candidate ranges from 209.71 to 218.48 ms versus reference 159.49 to 171.53 ms. Million-ADD candidate ranges from 293.21 to 337.49 ms versus reference 311.09 to 370.09 ms and old 203.76 to 247.26 ms. These are three-sample descriptions, not confidence intervals. The best direct/staged architecture comparisons are separate in the [four-mode report](../2026-12-18-fused-matrix/README.md); this experiment isolates two fused producer implementations with old Rs64 as the control.

The controller cycles one active request among three persistent warmed child processes: old Rs64 and reference fused linked to frozen `81eaa7a`, candidate fused linked to frozen `5d5ec66`. It uses one warmup + three fresh measured salts, placing each backend in each measured order position once. Each child initializes its key/pools once and generates identical salted frames outside the timer. The [prover timer and complete verification](https://github.com/morgana-gpt/zoltraak/blob/defc5100914a3e9009ecd43dd02fc24a97683d1c/benchmarks/word-chiplets/fused_prefix_compare.rs#L168-L183) run inside the child; startup, IPC, witness generation, proof-file output and JSON serialization are excluded. Primary packing, commitment/OOD, arithmetic IOPs, actual entry receipt permutation, fused T2, M/T1 and final WHIR remain included. Outer timing includes producer return-scope cleanup. Four native and four Rayon workers per child, System allocator, inverse rate 1 and the pinned 125-bit per-round target are unchanged. Idle child pools are parked; no concurrent proof request is issued.

All 48 sampled complete proofs accept, all 12 traced repeats are byte-identical, all 33 generated wrong ADD/AND/nonce proofs reject, all 31 reference/candidate valid/diagnostic/false stream pairs match, and all 16 old proof anchors match the earlier frozen experiment. Mixed source inputs also match across all partitions. The same root receipt [0,1,nonce] and primary frames are used on all sides. This measures arithmetic bags with receipt authentication, not EVM execution or call termination.

The three mixed conditions each contain 262,144 ADD plus 262,144 AND visits, 128 declared components per family and entry index 1. Counts are one active component per family, 128 × 2,048, or 196,608 + 4 × 517 + 123 × 516. Each arithmetic frame is [a,b,result], with nonoverflowing u64 ADD and exact bitwise AND. The separate homogeneous anchor has 1,048,576 ADD visits and the same receipt. Mixed primary words are 1,572,865; live/padded images are 2,097,154 / 2,097,172. The anchor has 3,145,729 primary words and 5,242,882 / 5,242,903 images. Primary tiles are 5 / 513 / 1,041 / 3, and T2 visit pieces including the receipt are 3 / 257 / 521 / 2. The full geometry and keys are retained in the raw reports.

Coefficient materialization medians, milliseconds:

| Condition | Reference | Candidate |
|---|---:|---:|
| few large | 55.46 | 32.11 |
| many small | 18.12 | 60.46 |
| skewed | 40.65 | 35.90 |
| million add | 79.36 | 55.25 |

The many-small candidate's traced equality-prefix accesses/construction take only 0.14 ms, while scale/map/accumulation takes 56.65 ms and its complete coefficient stage 66.76 ms in that diagnostic. The [row loop](https://github.com/morgana-gpt/zoltraak/blob/5d5ec6616504c97c0e1e5e350851e9e0a53b45ac/src/word_chiplets/fused_coefficients.rs#L435-L486) has 1,026 mostly small rows; a ≤4,096-word piece yields one chunk and runs on the dispatcher, then the next row begins. The reference distributes those rows among workers. This identifies a concrete scheduling bottleneck; it does not attribute every full-proof difference to one scope. Individual phase medians are not added to reconstruct an outer median. Full packing, commitment/OOD, family, permutation, transport, M/T1 and opening profiles and all nested diagnostic spans are in [summary.json](summary.json) and the raw reports.

Peak process RSS, KiB:

| Condition | Old RCS/Rs64 | Reference fused | Candidate fused |
|---|---:|---:|---:|
| few large | 155660 | 201916 | 188308 |
| many small | 167132 | 185232 | 190608 |
| skewed | 186544 | 196368 | 211800 |
| million add | 282588 | 457608 | 473584 |

These are per-backend process peaks over key/witness preparation, warmup, samples, diagnostic and false proofs. They are not phase payloads. The isolated earlier homogeneous diagnostic's RSS reduction does not generalize: candidate peaks are higher on many-small, skewed and million-ADD here. Initial E128 image/weight tables remain materialized, and the cache bounds only retained scratch to 16 MiB. No broad memory improvement is claimed.

The next proposed scheduling boundary is one global flat list of disjoint mutable row blocks, with each block applying its row's intersecting pieces in their original order. That retains parallelism for both small and large rows and the single globally folded row per canonical address. Bounded uncached block-prefix construction must place every fixed-address selector inside the independent additive map; the cache must never become an acceptance limit. This is a follow-up proposal, not a silent change to the measured candidate, a public auto-planner or a default-mode selection.

The measured controller source is `defc510`. Its normal finally path closed and waited every attached child; all 12 child exits are zero and no child remains. Cleanup-only commit `20a1633` subsequently added explicit signal/exception termination, forced-kill fallback and wait/reap handling; it is not represented as measured protocol work or as an exercised cancellation test. The producer libraries and proof streams are unchanged by that runner patch.

[manifest.json](manifest.json), [summary.json](summary.json), [ranges.csv](ranges.csv) and the four raw reports retain exact source/library/executable/proof/header hashes, all measurements, controls, key metadata, counts, field capacities, diagnostic scopes and worker settings. Frozen binaries and proofs remain under `/home/codex/work/evm-message-proof-artifacts/word-chiplets/fused-prefix-v1/comparison`, with a 24 GiB external cap per child. No build library or executable is committed, no formal Lean proof is claimed, and the candidate remains isolated pending a globally parallel scheduling gate.
