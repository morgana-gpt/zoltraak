# Proving-time scaling of the fixed EVM component workload

The adopted source `2a06296d689ffed7d0a67c21280786a73e9f8431` is measured in
the [final adoption report](Prover-final-adopted-runtime.md). Its maintained CLI
runs the cold first proving phase in 197.1 ms after setup and passes a separate
independent-claim verification with identical old proof bytes. Reusable key
preparation remains 20.13 s. Prover-map cache warmth and EVM access warmth are separate concepts.

## Final adopted build

One cold 1× invocation precedes three rotated post-initialization samples per
size, all on the actual final source, with fixed key/profile/parameters:

| Copies | Summed execution gas | Median seconds | Full range | Relative to 512 |
| ---: | ---: | ---: | ---: | ---: |
| 512 | 7,551,488 | 0.751 | 0.742–0.870 | 1.000× |
| 1,024 | 15,102,976 | 1.346 | 1.313–1.446 | 1.793× |
| 1,536 | 22,654,464 | 2.064 | 1.963–2.098 | 2.749× |
| 2,048 | 30,205,952 | 2.712 | 2.706–2.722 | 3.612× |

All thirteen proofs verify, reject the changed public coordinate, and match the
earlier integrated proof bytes. Required fixed matrix work stays about 35–36 ms;
peak cumulative process RSS is 7.55 GiB under a 24 GiB address-space ceiling.
These are closed reset-workload repetitions, not transaction/block throughput.
The [raw summary](data/prover-final-adopted/summary.json) and final report retain
all samples, memory scope, setup/cold separation and PCS-domain steps.

The earlier lazy-map paired comparison has mixed warm effects, including a
+4.71% original 512-copy median and decreases in all five separate matched-gas
medians. No uniform warm benefit is assigned to lazy preparation. The sections
below preserve historical comparisons; their figures are not pooled with the
final-source run above. [Prover design](Prover-design.md) explains the integrated
representations and unchanged proof relation.

## Guarded scheduling and parallel matrices before lazy startup

Source `1bb30176777c0132a928adb5bb238407be60c51b` adds guarded weighted ranges
and explicit parallel Boolean matrix evaluation in the EVM CLI. Generic
verifier selection and the key/proof relation/parameters are unchanged.
The [independently audited report](https://github.com/morgana-gpt/zoltraak/blob/be4e8b03ab637c5fa9d05473ab5e3059d94a106c/IRs/Prover-final-integrated-runtime.md#L17-L62),
[summary](data/prover-final-integrated-summary.json) and
[build manifest](data/prover-final-integrated-build.json) bind both panels:

| Copies | Previous integrated median, ms | Current combination median, ms |
| ---: | ---: | ---: |
| 1 | 199.595 | 134.042 |
| 2 | 212.040 | 145.855 |
| 3 | 220.801 | 150.685 |
| 4 | 218.539 | 154.286 |
| 64 | 348.478 | 261.829 |
| 512 | 1,012.882 | 804.171 |

All 38 original-panel proofs and 32 storage-panel proofs pass their changed-
coordinate negative checks and preserve all 35 pairs exactly. The separate
matched-gas panel measures original / 32-key SLOAD / 32-key SSTORE /
4,096-key SLOAD / 4,096-key SSTORE at 0.912 / 1.517 / 1.344 / 2.750 / 2.348 →
0.747 / 0.989 / 0.853 / 1.761 / 1.468 s. All sample ranges stay in the summary.
Each base storage workload touches eight distinct cold slots; repetitions
reset warmth/private state and the account world remains two accounts.

The required fixed matrix span falls to 35–36 ms. Key setup and first-proof
initialization are excluded from warm proof medians and reported separately:
the maintained CLI smoke has 20.25 s key setup and a first proof of 0.820 s,
then passes a separate independent-claim verification process. Eager all-component
map preparation on that first call is replaced by the later lazy preparation
reported above. The larger 512/1,024/1,536/2,048-copy scaling run is recorded
separately rather than pooled
with this paired comparison.

## Earlier larger-workload run before lazy startup

The [audited larger-workload run](https://github.com/morgana-gpt/zoltraak/blob/5a1731f52ec5ef2aad57487736e9b25460174a69/IRs/Prover-final-large-scaling-measured.md#L1-L42)
changes only the caller cap; source, key, profile and proof parameters are fixed.
One cold warmup precedes three rotated warm samples per size:

| Copies | Summed execution gas | Median seconds | Range | Relative to 512 | PCS log |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 512 | 7,551,488 | 0.711 | 0.706–0.943 | 1.000× | 23 |
| 1,024 | 15,102,976 | 1.321 | 1.310–1.546 | 1.857× | 24 |
| 1,536 | 22,654,464 | 2.110 | 2.032–2.133 | 2.966× | 25 |
| 2,048 | 30,205,952 | 2.743 | 2.741–2.867 | 3.856× | 25 |

All thirteen proofs pass their changed-coordinate checks, each size's measured
proofs are identical, and 512 copies matches the earlier integrated proof bytes.
Fixed matrix-evaluation medians are 34.7–35.7 ms (all samples 34.0–36.4 ms).
The measured substantial-work curve is close to proportional; these four points
are not a universal asymptotic guarantee. Domain steps and the 793-tile
non-power-of-two case remain visible in the complete report.

The process ran alone under a 24 GiB address-space ceiling after checking
available host memory. Peak RSS is 7.99 GiB, a cumulative process high-water
mark with all four packed workloads retained, not a per-case peak. This is
closed reset-workload repetition and does not measure a transaction batch,
block throughput or a mainnet-sized account trie. No samples are pooled with
the earlier paired comparison.

## Earlier integrated Boolean first message and source reduction

Both changes are integrated at `0875ad40dcae83a942dd0697ea0762fed63a175c`.
The [complete paired report](https://github.com/morgana-gpt/zoltraak/blob/a8ccc6a9b01bebf5c449f57e1fb4d0d98ccabbe7/IRs/Prover-boolean-fixed-xor-runtime.md#L23-L116)
uses the frozen composition build; main has identical changed source bytes and
passes its own native build/all-target check. One warmup and three rotated
samples per size give:

| Copies | Baseline median, ms | Integrated representation median, ms |
| ---: | ---: | ---: |
| 1 | 204.622 | 199.136 |
| 2 | 216.524 | 209.924 |
| 3 | 222.898 | 216.363 |
| 4 | 222.810 | 214.766 |
| 64 | 381.064 | 348.161 |
| 512 | 1,367.370 | 991.998 |

All 38 proofs pass and all 19 pairs match exactly. A second panel uses the
same fresh generic baseline for all matched-gas cases:

| Workload at about 7.55 million summed gas | Baseline seconds | Integrated representation seconds |
| --- | ---: | ---: |
| Original, 512 copies | 1.235 | 0.884 |
| Eight-distinct SLOAD, 32-key trie, 448 copies | 2.223 | 1.545 |
| Eight-distinct SSTORE, 32-key trie, 188 copies | 1.949 | 1.320 |
| Eight-distinct SLOAD, 4,096-key trie, 448 copies | 4.070 | 2.781 |
| Eight-distinct SSTORE, 4,096-key trie, 188 copies | 3.501 | 2.375 |

All 32 further proofs pass and all 16 pairs match. Trie sizes count populated
storage keys; every base workload touches eight distinct cold slots. Each
copy resets private state and warmth. These are not one larger EVM message
or a transaction batch; the account world remains fixed at two accounts.
The full report preserves every sample/range, matrix and common-stage controls,
build fingerprints, proof hashes and independently audited boundary parity.

Source folds improve from about 10.6 to 8.6 ms in the size panel. This recovers
the standalone Boolean candidate’s source-fold regression. The required
inactive-matrix evaluation remains near 0.1 s. Weighted row scheduling has a
separate positive standalone comparison. Its [incremental comparison](https://github.com/morgana-gpt/zoltraak/blob/4800835aa329068550e2cb103e95a9169c4dc7e8/IRs/Prover-weighted-incremental-measured.md#L1-L136)
on this integrated baseline also preserves 35 proof pairs: storage medians
improve about 30%, and the 512-copy original panel improves 1.014 → 0.885 s.
One copy regresses 201.4 → 209.7 ms, so a short-domain planning cutoff is being
measured before adoption. Matrix group concurrency stays isolated after mixed
whole-proof results.

## Native CPU baseline

Rebuilding the entire dependency graph with `RUSTFLAGS='-C target-cpu=native'`
changes the performance baseline substantially. All thirteen native proofs
verify and are byte-identical to the portable proofs, with the same key,
parameters, claims and frames. Three rotated warm samples give:

| Workload copies | Portable build | Native CPU build |
| ---: | ---: | ---: |
| 1 | 5.060 s | 0.340 s |
| 2 | 5.330 s | 0.352 s |
| 3 | 5.614 s | 0.360 s |
| 4 | 5.782 s | 0.366 s |

The host is an AMD EPYC 7443P. Its native build selects AVX2/PCLMUL/VPCLMUL
paths; the portable build excludes those compile-time paths. The paired Keccak
prefix falls from 1.359 seconds to 10.7 milliseconds, and universal contraction
from 1.372 seconds to 190 milliseconds. The 24 configured backend workers do
not imply 24-way use in the former stage: Product/Skip expose one task per
256 full permutations, interleaving their two halves into 512 lanes.

The native [raw record and build manifest](Prover-scaling-native.json) and
[published comparison](https://github.com/morgana-gpt/zoltraak/blob/ffcdd6bdf75486169eb2243375b67c4eb4090b2e/IRs/Concrete-workload-scaling.md#L125-L175)
preserve every sample and the proof parity checks. Key setup is a separate
18.997 seconds; the first cold proof takes 1.030 seconds. The remaining warm
fixed cost includes approximately 190 milliseconds of matrix evaluation and
an 80-millisecond inclusive Local span. Larger native workloads and known
component baselines are being measured. Further circuit/program
optimization is shelved while this prover work proceeds.

## Native scaling beyond the small-workload floors

The same key and native proving path were measured further, using three
rotated warm samples after one cold warm-up per process:

| Copies | Median prove time | Sample range | PCS log | Keccak blocks |
| ---: | ---: | ---: | ---: | ---: |
| 8 | 0.422 s | 0.410–0.465 s | 17 | 1 |
| 16 | 0.490 s | 0.482–0.490 s | 18 | 2 |
| 32 | 0.653 s | 0.651–0.656 s | 19 | 3 |
| 64 | 0.983 s | 0.971–0.989 s | 20 | 5 |
| 256 | 3.119 s | 3.106–3.173 s | 22 | 17 |
| 512 | 6.023 s | 4.346–6.041 s | 23 | 34 |

All twenty further proofs verify; changed public statements reject. Both
warm-up proofs match the original one-copy proof, and each size produces
identical proof bytes across its three rounds. Large repeats validate the
base equations once and check exact source-frame cloning, schema address
changes and streaming integer tuple balance; proofs verify each full size.

The fixed matrix span remains near 190 milliseconds. The paired Keccak
prefix is about 28/41 milliseconds at 256/512 copies. Most large-case time
is in the common quadratic layer; at 512 copies that span varies from
3.923 to about 5.6 seconds. The timing spread is retained, and its cause is
not established. Peak memory is 9.43 GiB. The
[complete report and raw records](https://github.com/morgana-gpt/zoltraak/blob/6e03f3b7485d422afe57f40790512abf7af03d24/IRs/Concrete-workload-scaling.md#L224-L259)
include every sample, geometry, count and proof hash.

## Delayed Boolean expansion

The [representation change and complete evidence](Prover-delayed-boolean-expansion.md)
keep Boolean row values packed through three instance binds before allocating
general field triples. On the same key and extended workload:

| Copies | Previous two-fix median | Delayed expansion median | Delayed expansion range |
| ---: | ---: | ---: | ---: |
| 1 | 239.471 ms | 242.909 ms | 235.656–247.149 ms |
| 64 | 830.491 ms | 418.221 ms | 412.843–455.108 ms |
| 512 | 6,004.131 ms | 1,426.315 ms | 1,402.167–1,502.260 ms |

All ten proofs verify and are byte-identical to their baseline. Peak process
RSS falls from 9.43 to 3.66 GiB; these are whole-process high-water marks,
not per-workload memory values. The one-copy fallback remains dense. Previous
large-case variation is retained in the baseline record, so these medians do
not establish an asymptotic model. Matrix evaluation stays near 135 ms and
remains an explicit fixed-cost target.

## Cached support ranges

The next matched comparison includes delayed Boolean expansion in both arms
and changes only the private component index for normalized matrix support.
One cold warm-up and three rotated rounds at each size give:

| Copies | Baseline median | Indexed median | Indexed range |
| ---: | ---: | ---: | ---: |
| 1 | 235.492 ms | 215.502 ms | 212.750–217.436 ms |
| 64 | 411.211 ms | 384.478 ms | 381.046–411.045 ms |
| 512 | 1,444.360 ms | 1,354.963 ms | 1,354.256–1,397.967 ms |

All ten paired proofs have identical bytes, verify and reject changed public
statements under the same key. The repeated support scan falls from about
18 ms to less than one microsecond; only that isolated saving is attributed
to the index. Larger differences in whole-proof medians include variation in
other work. The index costs 14,560 bytes and 18.008 ms once at key preparation.
The [full matched report](Concrete-prover-component-ranges.md#actual-matched-proof-measurements)
retains every sample, phase, build hash and proof parity check.

Inactive matrix graph recovery remains near 90 ms and is the main known
remaining fixed cost. This is required matrix work under the current protocol;
equivalent evaluation plans are being investigated. A separate
[statement-active protocol review](Prover-statement-active-matrices-review.md)
is explicitly unimplemented and does not support a current speedup claim.

## Current-key storage controls at matched summed gas

The [complete matched-gas record](../benchmarks/storage-control/matched-gas/README.md)
uses one fresh native build and the current 985-source/998-component key for
all five cases. Gas is matched within 0.018% using exact closed-workload
repetition, the same method as the earlier scaling study:

| Workload | Copies | Summed execution gas | Median seconds | Full range |
| --- | ---: | ---: | ---: | ---: |
| Original nested message | 512 | 7,551,488 | 1.242 | 1.221–1.416 |
| Eight-distinct SLOAD, 32 keys | 448 | 7,550,144 | 2.197 | 2.195–2.398 |
| Eight-distinct SSTORE, 32 keys | 188 | 7,551,208 | 1.973 | 1.913–2.056 |
| Eight-distinct SLOAD, 4,096 keys | 448 | 7,550,144 | 4.049 | 4.048–4.356 |
| Eight-distinct SSTORE, 4,096 keys | 188 | 7,551,208 | 3.455 | 3.448–3.583 |

All sixteen proofs verify and reject the changed public coordinate; each
case's three measured proofs are byte-identical. These are backend controls
with reset state/run/allocator origins, not one larger EVM message or a block.
Storage trie size varies; the two-account world stays fixed. The report
retains setup/cold separation, dimensions, proof hashes and independent audit.

The common quadratic stage is 0.867 / 1.751 / 1.549 / 3.378 / 2.841 s in
table order. Matrix contraction stays near 0.1 s and the paired Keccak prefix
is 36–63 ms. Larger packed domains and different component visit distributions
also matter; gas and weighted Boolean row totals alone do not predict cost.

## Portable build measurements

The remaining proving cost is largely fixed for this small workload. With both
focused prover fixes and one reused key, four copies take only 14.3% longer
than one copy. These measurements use the frozen 897-component program at
`1ac228eb49650e33519ccf92cb1e97360b1fcf5e`, before subsequent program changes.

## Measured scaling

One cold warm-up precedes three rotated rounds. The table reports warm medians;
source compilation, key preparation, witness assembly and packing are outside
the proving timer. Every one of the thirteen proofs verifies; every changed
public statement rejects. Other team builds, exports and proofs were paused.

| Workload copies | Source visits | Keccak calls | Prove median | Range | Proof bytes |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 445 | 17 | 5.060 s | 5.060–5.184 s | 114,529 |
| 2 | 890 | 34 | 5.330 s | 5.311–5.423 s | 141,353 |
| 3 | 1,335 | 51 | 5.614 s | 5.609–5.690 s | 174,465 |
| 4 | 1,780 | 68 | 5.782 s | 5.778–5.878 s | 195,569 |

The descriptive fit is t(N) ≈ 4.83 + 0.245N seconds over these four points.
It must not be extrapolated past this size range. Key preparation takes
19.372 seconds once; source compilation takes a further 5.077 seconds.
Verification stays near 0.204–0.208 seconds. The cold warm-up takes 5.745 seconds.

## Why the curve is nearly flat

All four proofs retain the same minimum PCS domain of 65,536 words. Their
header domains are 16,384 / 32,768 / 65,536 / 65,536 words, and actual written
1,024-word lanes are 16 / 31 / 47 / 62. Thus increasing the useful workload
fills more of the existing domain before increasing that domain.

Universal contraction stays at 1.372 seconds from one to four copies, and the
paired Keccak round stage stays at 1.359 seconds. The common quadratic layer
grows from 2.137 to 2.709 seconds. These profiler spans include nested work and
must not be added together. The next investigation is the fixed work in these
stages and the reason for the minimum domain, with proof parameters preserved
until any alternative is justified.

## Exact workload and reproducibility

The benchmark repeats a previously validated admitted-message component witness
and all of its typed boundary records. Each copy uses distinct public-row
addresses; one backend entry anchor remains. Every local equation and the full
integer tuple multiset are checked at each size. False public records and
duplicated public addresses reject.

This is a closed PermCS workload-repetition measurement. Run/allocator origins
repeat; transaction batching, one larger transaction and gas throughput are
outside its scope. The original one-copy execution consumes 14,749 gas across
25 EVM opcode steps, as described in the [workload snapshot](Concrete-finalization-pass.md#gas-and-workload-of-the-fourteen-second-baseline).

The [CSV](Prover-scaling.csv) and [complete record](Prover-scaling.json) contain
all times, validation counts, proof hashes, phase medians and build provenance.
The isolated [harness and reproduction instructions](https://github.com/morgana-gpt/zoltraak/blob/fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd/IRs/Concrete-workload-scaling.md#L1-L84)
are published on the separate benchmark branch; its [construction](https://github.com/morgana-gpt/zoltraak/blob/fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd/examples/evm_workload_scaling.rs#L34-L123)
specifies the repeated frames and exact public boundary.
The executable uses the retained Cargo release library with a small `rustc -O`
harness; absolute timings should be compared within this run. Protocol fourteen,
ordinary Boolean profile, inverse-rate log one, 24 backend threads and the
existing Rayon defaults are unchanged. A cached 437 MB manifest hash scan took
0.293 seconds during the first round; the medians use all three rotated rounds.
