# Composed Boolean first message and fixed XOR: actual runtime

The composed candidate reduced median proving time in every measured original-repetition and matched-gas case. Across both panels, all 70 actual proofs were accepted, all 70 altered-statement checks rejected, and all 35 paired proofs were byte-identical. These two runtime cores are now [integrated on main](https://github.com/morgana-gpt/zoltraak/blob/0875ad40dcae83a942dd0697ea0762fed63a175c/src/verifier/prover/cubic.rs#L157-L251). The timings below belong to the frozen `a787a93144ee6c9e63f3708d10d7c472e5ebb2ae` build, not a new main build.

## What changed

The candidate combines the [initial Boolean cubic-message evaluator](https://github.com/morgana-gpt/zoltraak/blob/a787a93144ee6c9e63f3708d10d7c472e5ebb2ae/src/verifier/prover/cubic.rs#L157-L251), which projects packed bit planes against arbitrary field weights, with the [explicit eight-product XOR reduction](https://github.com/morgana-gpt/zoltraak/blob/a787a93144ee6c9e63f3708d10d7c472e5ebb2ae/src/kernels/sumcheck.rs#L5-L65) for adjacent source folds on AVX2/VPCLMUL. The Boolean fallback, later binds, field arithmetic, declared circuit program, verifier equations, transcript, security parameters and pinned dependencies are unchanged. No topology-plan, weighted-scheduler or matrix-group candidate is included.

The two production files exactly match the separately validated Boolean and kernel cores. Their independent algebra/oracle evidence and composed compilation checks are recorded in the [composition provenance](Prover-boolean-fixed-xor-composition.md). No new proof, verifier, oracle, or build was run by the reporting child; the parent executed the actual proofs. The child independently checked saved acceptance/negative flags and compared every paired proof/header/statement file byte for byte.

## Measurement scope

Both panels use the same 985-source/998-component program and key, with input axis 14 and output axis 13, and the same actual witness/public claim for each paired case. The program ID, full validations, public headers, statements, PCS geometry and proof bytes match across each pair. The source is the frozen `combined-circuits.json` with SHA256 `bcd0ab46feaa333f62962ca3bf78575cbbf52fd0719681e00e64e848d995801f`. No component/opcode layout changed.

The parent ran the arms sequentially in one quiet window. The original baseline was freshly run for a separate matrix scheduling comparison; the generic-gas baseline was freshly run for a separate weighted scheduling comparison. Only those **baseline** runs are reused here. Each arm has one excluded warm-up and three measured rounds in rotated workload order. Tables retain the measured median and full range; raw reports retain every sample, phase and resource counter. These are finite samples, not confidence intervals or an asymptotic model.

All dependencies and harnesses were built with `-C target-cpu=native` on an EPYC 7443P with AVX2/PCLMUL/VPCLMUL and without AVX512/GFNI. Backend threads are 24; `RAYON_NUM_THREADS=48`. Protocol 14, ordinary Boolean profile `(chunk_bits=8, x_max=24, y_max=24, z_max=16)` and inverse-rate log 1 are unchanged. The TOOL lock is `87aa6882442d4f6b84df1972aa49892587ff94b3d37b098463dc99775b0d5ef3`; root compile checks use a different lock, explicitly recorded in the build manifest.

The original runtime baseline is `e2801140530aeaf979251c57a074806ac17d1478`; the generic driver baseline is `e86e4cf173207cf165eb6d4d465f48829bcce10d`. Their production Rust/Cargo differences from candidate base `48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a` are only the public visibility/comment of the unchanged `extend_frames` body. The reports' `baseline_commit` field, when present, is a historical harness literal and must not be used as the runtime revision.

The two baseline native libraries still match their frozen SHA256 manifests. Their compiler/profile/features/target/config/native flags and external arithmetic/PCS/verifier/parallel fingerprints match the candidate. Local `zoltraak_dsl_macros`, `zoltraak_witness_runtime` and `zoltraak_bitz` fingerprints differ between worktree builds. These are separately built executables: unchanged functions can receive different code generation, and a whole-proof timing difference must not be attributed exclusively to one source loop.

## Original closed-workload repetitions

One base admitted nested message contains 445 source component visits, 17 Keccak permutations and 35 public rows. The driver repeats closed source/schema workloads, offsets public row addresses, and retains one entry anchor. Repeated allocator/run origins mean this is not a block, transaction batch, or one larger EVM message. Small sizes validate every actual frame; larger sizes reuse the base local-equation check plus exact clone-construction invariants, full integer tuple balance and unique public addresses. Every size still has actual proof verification and altered-statement rejection.

| Copies | Baseline ms: median [min–max] | Composed ms: median [min–max] | Median reduction |
| --- | ---: | ---: | ---: |
| 1× | 204.622 [196.335–207.315] | 199.136 [187.719–210.219] | 2.68% |
| 2× | 216.524 [194.693–227.756] | 209.924 [209.385–228.231] | 3.05% |
| 3× | 222.898 [215.373–224.676] | 216.363 [215.368–220.282] | 2.93% |
| 4× | 222.810 [222.538–229.545] | 214.766 [212.728–216.811] | 3.61% |
| 64× | 381.064 [365.231–416.907] | 348.161 [343.977–352.061] | 8.63% |
| 512× | 1367.370 [1352.283–1484.977] | 991.998 [976.799–1065.514] | 27.45% |

The small cases recover the unchanged source-fold control regression seen in the Boolean-only build: their source folds are now about 8.5 ms rather than about 10.6 ms in this baseline. At 512×, the common quadratic span falls from 967.223 to 602.518 ms. The new first-message span is absent at 1×–4× and present at 64×/512×, where its medians are 0.786/4.734 ms. The composed result addresses both small and larger workloads in this cohort; it does not establish that gains from the separate candidates add linearly.

## Matched-gas storage controls

The storage states contain either 32 or 4,096 logical keys. Each message selects the same eight distinct slots (7–14); the SSTORE code also reads its last written slot. The key-count label describes the underlying state, not thousands of executed SLOAD/SSTORE opcodes. Multipliers are 512 for the original message, 448 for SLOAD and 188 for SSTORE, yielding summed execution gas 7,551,488 / 7,550,144 / 7,551,208 respectively. These are admitted-message closed PermCS repetitions; signed transaction admission is excluded.

| State / operation / copies | Baseline ms: median [min–max] | Composed ms: median [min–max] | Median reduction |
| --- | ---: | ---: | ---: |
| Original, 512× | 1234.755 [1215.496–1332.580] | 883.977 [878.446–943.816] | 28.41% |
| 32 keys, SLOAD, 448× | 2223.158 [2196.736–2320.601] | 1545.328 [1505.748–1594.715] | 30.49% |
| 32 keys, SSTORE, 188× | 1949.008 [1927.287–1963.208] | 1320.408 [1277.552–1367.049] | 32.25% |
| 4,096 keys, SLOAD, 448× | 4069.705 [3946.725–4166.841] | 2781.267 [2780.337–2804.282] | 31.66% |
| 4,096 keys, SSTORE, 188× | 3500.778 [3471.038–3506.363] | 2375.407 [2344.665–2423.055] | 32.15% |

All five cases improve in this fresh cohort, including the changed trie shapes and row/instance distributions. The original 512× case is intentionally run again through the generic driver, with its own warm-up/round order. Its proof is the same, while its timing differs from the original-repetition panel. The panels must not be pooled into a single paired sample.

## Phase controls

These are phase medians; complete per-sample ranges are in the audits and raw reports. Spans nest and must not be added. The common quadratic change is consistent across the larger controls; source-fold medians are lower across every case. Other unchanged phases still vary, so these observations describe this composed build rather than a causal microbenchmark of each source edit.

| Workload | Source folds baseline → composed, ms | Common quadratic baseline → composed, ms |
| --- | ---: | ---: |
| 1× | 10.651 → 8.538 | 31.028 → 33.006 |
| 2× | 10.551 → 8.570 | 42.580 → 38.002 |
| 3× | 10.652 → 8.544 | 45.982 → 44.985 |
| 4× | 10.614 → 8.567 | 52.464 → 49.432 |
| 64× | 10.565 → 8.557 | 181.323 → 147.151 |
| 512× | 10.729 → 8.627 | 967.223 → 602.518 |
| original_x512 | 10.584 → 8.712 | 854.188 → 521.410 |
| storage_32_sload_x448 | 9.623 → 7.954 | 1747.234 → 1061.383 |
| storage_32_sstore_x188 | 10.652 → 8.613 | 1530.797 → 898.289 |
| storage_4096_sload_x448 | 10.007 → 8.198 | 3372.438 → 2075.122 |
| storage_4096_sstore_x188 | 10.678 → 8.818 | 2841.413 → 1713.938 |

## Geometry and memory

The following geometry and proof sizes are identical across each baseline/candidate pair. No PCS floor or Keccak block parameter changed.

| Workload | PCS log | Written lanes | Written words | Proof bytes |
| --- | ---: | ---: | ---: | ---: |
| 1× | 16 | 16 | 16,384 | 115,105 |
| 2× | 16 | 31 | 31,744 | 143,761 |
| 3× | 16 | 46 | 47,104 | 168,641 |
| 4× | 16 | 62 | 63,488 | 198,401 |
| 64× | 20 | 62 | 1,015,808 | 250,849 |
| 512× | 23 | 62 | 8,126,464 | 284,353 |
| original_x512 | 23 | 62 | 8,126,464 | 284,353 |
| storage_32_sload_x448 | 24 | 43 | 11,272,192 | 276,161 |
| storage_32_sstore_x188 | 24 | 37 | 9,699,328 | 264,577 |
| storage_4096_sload_x448 | 25 | 40 | 20,971,520 | 281,409 |
| storage_4096_sstore_x188 | 25 | 35 | 18,350,080 | 272,481 |

Process high-water RSS across the entire original arms is 3,878.2 MiB baseline / 3,868.2 MiB composed; across the generic-gas arms it is 6,521.4 / 6,524.2 MiB. RSS is cumulative per process and cannot be assigned independently to a rotated individual case. The reports retain per-run rusage counters; this sample does not show a meaningful memory reduction.

## Setup and excluded work

Reported proving time excludes source compile, key preparation, witness validation, packing, packed cloning, verification and altered-statement checks. These operations are retained in the raw reports rather than hidden in the timed sample.

| Arm | Source compile, s | Key preparation, s |
| --- | ---: | ---: |
| Original baseline | 5.243 | 20.167 |
| Original composed | 5.237 | 20.099 |
| Generic-gas baseline | 5.234 | 19.467 |
| Generic-gas composed | 5.266 | 19.490 |

## Evidence and reproduction

The [audit summary](data/boolean-fixed-xor/audit-summary.json) records all raw file SHA256 values. The [original audit](data/boolean-fixed-xor/original-audit.json) records 38 accepted-proof results with changed-statement rejection, 19 exact proof pairs and 12 exact header/statement pairs. The [generic audit](data/boolean-fixed-xor/gas-audit.json) records 32 accepted-proof results with changed-statement rejection, 16 exact proof pairs and 10 exact header/statement pairs. Generic validation comparisons exclude only the two recorded timing fields, `packing_ms` and `validation_ms`; all semantic/count/layout records match.

Raw reports: [original baseline](data/boolean-fixed-xor/original-baseline.json), [original composed](data/boolean-fixed-xor/original-candidate.json), [generic baseline](data/boolean-fixed-xor/gas-baseline.json), [generic composed](data/boolean-fixed-xor/gas-candidate.json). The parent [original parity](data/boolean-fixed-xor/original-root-parity.json) and [generic parity](data/boolean-fixed-xor/gas-root-parity.json) records agree with the independent file audit. Proof binaries and generated circuit/witness data are not committed.

The [candidate build manifest](data/boolean-fixed-xor-build.json), [baseline provenance](data/boolean-fixed-xor/baseline-provenance.json), [original baseline fingerprint](data/boolean-fixed-xor/baseline-fingerprint.json), [generic baseline fingerprint](data/boolean-fixed-xor/gas-baseline-fingerprint.json) and parent [run manifest](data/boolean-fixed-xor/root-manifest.json) preserve executable/library/source hashes and complete link commands. The extended harness keeps its exact current-key assertion; the generic driver is unchanged from the frozen e86 source. Existing local proof artifacts remain untouched.

| Executable | SHA256 |
| --- | --- |
| Original baseline | `8a4aecbed89f6c69c117494fb56d9e05de218fa92718c08e59f82b0e38cb3c94` |
| Original composed | `34d95a07fbf1dbd367979ee888e13037ca6b320007f1bf47d68c40e510754fe7` |
| Generic baseline | `a2cc3c5eacb6ab0ea39a05f4bf8639364c575c51ac8d6861b5452cb7a58b50f1` |
| Generic composed | `2e1e5b5eaa9c5957060636c8bcd950a9c01a3ffb42a6cea996769f156a86965e` |

The integration decision concerns only the two measured cores. Weighted scheduling, topology planning, and matrix-group scheduling remain separate experiments with their own evidence.
