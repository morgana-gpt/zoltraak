# Lazy component maps: actual cold and warm runtime

The lazy-map candidate reduced the retained first-proof samples from 851.817 to 209.616 ms at 1× and from 1,896.368 to 899.758 ms at 512×. Warm results were mixed: the original panel's 512× median increased 4.71%, while all five matched-gas medians decreased in their separate panel. Across both panels, all 52 actual proofs were accepted, all 52 changed-statement checks rejected, and all 26 paired proofs were byte-identical. No stable warm speedup or cause for the mixed warm results is assigned.

These timings compare frozen final baseline `1bb30176777c0132a928adb5bb238407be60c51b` with lazy core `f5a0db850380963e807107a6d73152caa1002ab4`. Actual maintained-CLI integration remains a parent decision/check; these are the exact frozen harness builds, not a future rebuilt main binary.

## Scope and correctness evidence

The candidate changes only static map materialization. Each private component OnceLock compiles the same row/channel/constant/ordered-term data from that component's exact cached normalized support interval. The [source design and validation](Prover-lazy-component-maps.md) explain cache authority, worker/reload safety and unchanged arithmetic. There is no new public configuration, source program, key, verifier equation, transcript, security parameter, or active-matrix protocol. Inactive matrix recovery remains unchanged.

The original and generic-gas probe sources/supports are byte-identical between the retained builds. Both use the current 985-source/998-component key, input axis 14, output axis 13, ordinary Boolean profile `(chunk_bits=8, x_max=24, y_max=24, z_max=16)`, protocol 14 and inverse-rate log 1. Both set `RCS_BOOLEAN_MATRIX_EVALUATION=parallel`, use 24 backend threads and `RAYON_NUM_THREADS=48`. The EVM CLI already defaults to parallel levels; the generic Verifier default remains selected roots. Source code, inputs and all previous frozen artifacts are preserved.

The parent ran the two arms serially in a quiet window with native-built dependencies (`-C target-cpu=native`) on the EPYC 7443P. Each panel has one first-proof warm-up record plus three rotated measured rounds. Here that first record is explicitly retained as the **cold first-proof sample** rather than hidden inside the warm medians. There is only one cold sample per arm/case. The tables show every measured median and full range; raw reports retain all individual samples, phases and resource counters.

## Cold first proof

| Case / first invocation | Baseline prove ms | Lazy prove ms | Baseline scatter/maps ms | Lazy scatter/maps ms |
| --- | ---: | ---: | ---: | ---: |
| Original panel, 1× | 851.817 | 209.616 | 710.001 | 69.470 |
| Generic-gas panel, original 512× | 1,896.368 | 899.758 | 987.019 | 117.485 |

The candidate records 120 component preparations in each first proof, taking 51.587 / 53.514 ms inside the respective scatter/map span. The static-map value oracle separately confirmed a directory starting empty, precisely 120 maps after the original statement, and all 998 after later requests. Nested spans must not be added, and the scatter difference must not be interpreted as a separately isolated compiler-only microbenchmark.

The cold 1× proof is byte-identical to its baseline with SHA256 `4606a26707ba7a4beb254a51d20c8aab56495fda5e3b6c4aeeabdc938e1261ad`; the cold 512× proof SHA256 is `b90bf6ddbf712211d8529b2c3f2c19d4da574762c90cf621f4a10be53853163d`. All later proofs also match their paired baseline bytes.

## Original post-initialization repetitions

One base admitted nested message has 445 source visits, 17 Keccak permutations and 35 public rows. The driver repeats closed PermCS workloads, gives public rows distinct addresses, and retains one entry anchor; allocator/run origins repeat. This is not a block, transaction batch, or one larger EVM message. Larger repetitions use checked base local equations plus exact clone invariants/full tuple balance rather than re-evaluating every repeated equation. Every retained invocation has actual proof verification and changed-statement rejection.

| Case | Baseline ms: median [min–max] | Lazy ms: median [min–max] | Median change |
| --- | ---: | ---: | ---: |
| 1× | 131.407 [130.469–139.596] | 132.451 [130.169–139.880] | +0.79% |
| 64× | 260.033 [248.903–283.447] | 265.375 [239.766–288.031] | +2.05% |
| 512× | 774.116 [764.697–829.856] | 810.548 [796.422–852.897] | +4.71% |

No component preparation occurs after this panel's first proof because all sizes repeat the same selected components. The 512× warm regression and overlapping sample ranges are retained, rather than reporting the cold gain as a universal warm improvement.

## Matched-gas storage controls

The storage states contain 32 or 4,096 logical keys; the code selects the same eight distinct slots (7–14), with the SSTORE case also reading its last written slot. The key-count label describes the state, not thousands of executed storage opcodes. Multipliers are 512 for the original, 448 for SLOAD and 188 for SSTORE, giving summed execution gas 7,551,488 / 7,550,144 / 7,551,208. Signed transaction admission is excluded.

| Case | Baseline ms: median [min–max] | Lazy ms: median [min–max] | Median change |
| --- | ---: | ---: | ---: |
| Original, 512× | 736.045 [730.674–777.985] | 697.248 [688.627–760.207] | -5.27% |
| 32 keys, SLOAD, 448× | 999.513 [990.316–1023.487] | 914.378 [849.138–1002.590] | -8.52% |
| 32 keys, SSTORE, 188× | 844.438 [835.702–853.355] | 799.166 [798.921–837.936] | -5.36% |
| 4,096 keys, SLOAD, 448× | 1662.377 [1656.980–1677.444] | 1580.677 [1563.055–1594.120] | -4.91% |
| 4,096 keys, SSTORE, 188× | 1405.156 [1364.940–1431.007] | 1324.941 [1323.514–1332.815] | -5.71% |

All five medians decrease in this cohort. The original 512× workload/proof is the same as in the original panel, but its warm change has the opposite sign; the panels are separate runs and must not be pooled into one paired sample or used to assign a stable cause.

These measured rounds are not all strictly map-cache-warm: the first round initializes 27 new component maps for 32-key SLOAD, 3 for 32-key SSTORE, and 3 for 4,096-key SLOAD, taking 12.023 / 2.440 / 1.442 ms respectively. Those costs remain in the samples. Later rounds have no new map preparation. This demonstrates that maps absent from the first workload remain available when the active component set changes.

## Recorded phase controls

The following medians are baseline → lazy, in milliseconds. These are nested wall spans and must not be added. All phase samples/ranges, including Keccak and other unchanged work, remain in the audits. Unchanged kernels still show timing variation; source/layout/fingerprint facts do not establish the cause of those changes.

| Case | Scatter/maps ms | Common quadratic ms | Source folds ms | Inactive matrices ms |
| --- | ---: | ---: | ---: | ---: |
| 1× | 12.353 → 9.408 | 29.811 → 30.629 | 8.636 → 9.594 | 35.983 → 36.917 |
| 64× | 11.776 → 10.916 | 122.581 → 129.433 | 8.571 → 9.759 | 36.229 → 36.208 |
| 512× | 15.161 → 14.525 | 465.181 → 476.973 | 8.744 → 9.918 | 34.985 → 35.487 |
| Original, 512× | 16.148 → 13.033 | 412.145 → 383.681 | 8.582 → 8.910 | 34.721 → 36.056 |
| 32 keys, SLOAD, 448× | 16.279 → 14.364 | 577.885 → 526.197 | 7.886 → 7.962 | 35.118 → 37.136 |
| 32 keys, SSTORE, 188× | 17.056 → 13.986 | 479.369 → 454.231 | 8.542 → 8.713 | 35.194 → 36.589 |
| 4,096 keys, SLOAD, 448× | 21.711 → 21.119 | 1029.777 → 955.235 | 7.953 → 8.297 | 36.107 → 37.527 |
| 4,096 keys, SSTORE, 188× | 21.203 → 19.894 | 825.753 → 741.573 | 8.718 → 8.571 | 35.862 → 38.313 |

## Layout, memory and excluded setup

Geometry, key, headers, statements and proof bytes are identical across every pair:

| Case | PCS log | Written lanes | Written words | Proof bytes |
| --- | ---: | ---: | ---: | ---: |
| 1× | 16 | 16 | 16,384 | 115,105 |
| 64× | 20 | 62 | 1,015,808 | 250,849 |
| 512× | 23 | 62 | 8,126,464 | 284,353 |
| Original, 512× | 23 | 62 | 8,126,464 | 284,353 |
| 32 keys, SLOAD, 448× | 24 | 43 | 11,272,192 | 276,161 |
| 32 keys, SSTORE, 188× | 24 | 37 | 9,699,328 | 264,577 |
| 4,096 keys, SLOAD, 448× | 25 | 40 | 20,971,520 | 281,409 |
| 4,096 keys, SSTORE, 188× | 25 | 35 | 18,350,080 | 272,481 |

Process high-water RSS across entire original arms is 3,906.7 MiB baseline / 3,649.6 MiB lazy; across generic-gas arms it is 6,547.1 / 5,810.0 MiB. These are cumulative process peaks, not independently measured per-case memory costs, and no individual allocation is assigned the difference.

Prove time excludes source compile, key preparation, witness validation, packing, packed cloning, verification and negative checks. The static-map first-use cost remains inside prove/scatter. Source/key setup was not eliminated:

| Arm | Source compile s | Key preparation s |
| --- | ---: | ---: |
| Original baseline | 5.278 | 20.279 |
| Original lazy | 5.278 | 20.226 |
| Generic-gas baseline | 5.257 | 19.713 |
| Generic-gas lazy | 5.276 | 19.665 |

## Build provenance and independent saved-result audit

Runtime fingerprints match in compiler, profile, features, target, native flags, configuration and compile kind. External arithmetic/PCS/verifier/parallel fingerprints match. The three local crate fingerprints (`zoltraak_dsl_macros`, `zoltraak_witness_runtime`, `zoltraak_bitz`) differ by worktree build. These are separately built binaries; unchanged-source code generation and machine state are not isolated by the benchmark. No assembly extraction, new build, oracle, prover or proof verifier was run by the reporting child for this audit.

The [root manifest](data/lazy-component-maps/runtime/root-manifest.json) records both builds, all executable/library/source hashes, parameters and commands. The [audit summary](data/lazy-component-maps/runtime/audit-summary.json) hashes every retained raw report/audit. The independent [original audit](data/lazy-component-maps/runtime/original-audit.json) checked 20 acceptance/negative flags, all 10 proof pairs and six header/statement pairs. The [generic audit](data/lazy-component-maps/runtime/gas-audit.json) checked 32 acceptance/negative flags, all 16 proof pairs and ten header/statement pairs. Semantic metadata and validation records match; generic comparisons exclude only recorded `packing_ms` and `validation_ms` fields.

Raw reports: [original baseline](data/lazy-component-maps/runtime/original-baseline.json), [original lazy](data/lazy-component-maps/runtime/original-candidate.json), [generic baseline](data/lazy-component-maps/runtime/gas-baseline.json), [generic lazy](data/lazy-component-maps/runtime/gas-candidate.json). Parent [original parity](data/lazy-component-maps/runtime/original-root-parity.json) and [generic parity](data/lazy-component-maps/runtime/gas-root-parity.json) agree with the independent file comparisons. The separate pinned [source review](data/lazy-component-maps/independent-source-review.md) found no correctness blocker and ran no build/oracle/proof. Binaries and generated source/witness data are not committed.

| Executable | SHA256 |
| --- | --- |
| Baseline original | `7cb305d523f5f0fa98766fa1d757e448c89e296180399629d29ee43ac324fcc0` |
| Lazy original | `f6c6a178b733d93d93edf822d4b213284c5f596e99a06a4fd39f148a3e57996f` |
| Baseline generic-gas | `d6552f9f748c2a39291db2806b153e579b0e2cb9c291eb52f0f1f55c5fabdb0c` |
| Lazy generic-gas | `3b756576a8e278db3715dcf25cec51c11ea90f79b9ff6c93a3432d76c2d30213` |

The evidence supports the cold first-proof improvement in these retained cases. It does not establish a uniformly faster warm prover or eliminate key-setup costs.
