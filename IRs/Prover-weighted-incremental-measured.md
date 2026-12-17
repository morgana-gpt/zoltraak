# Incremental weighted scheduler measurements

Adding weighted row scheduling to the current Boolean+fixed-XOR baseline
reduces warm median time by 7.6…31.5% in the matched-gas panel and 12.7% at
512 copies in the original scaling panel. The original single-copy median
regresses by 4.1%. All 70 actual proofs verified in the retained harnesses;
all 35 paired proof files are byte-identical. Every sample and regression is
retained below and in the raw data.

These are two separate matched panels. Their observations are not pooled, and
the earlier isolated scheduler result is not used as this comparison's baseline.
No timing result here predicts a future short-domain cutoff or another combined
optimization.

## Fixed comparison

Baseline source is published current main
`0875ad40dcae83a942dd0697ea0762fed63a175c` with Boolean first-message and fixed-XOR
optimizations. Candidate source is
`e2e6400b92182ba04b5747b76905e917df036ecb`, adding only weighted common-instance
scheduling. Arithmetic bodies, the first Boolean method, fixed-XOR kernel,
sparse regrouping and other axes remain unchanged. No matrix or topology
candidate is included. The [candidate scope and byte checks](https://github.com/morgana-gpt/zoltraak/blob/4b83520def6a4037d3d9b84e443249ca2442fa22/IRs/Prover-boolean-xor-weighted-candidate.md#L1-L41)
describe the exact delta.

Both arms use the same source program/key: 985 source components plus 13 fixed
boundary components, Ordinary profile, protocol 14 and inverse-rate log 1.
Statements, headers and all visit/row/term/port/Keccak counts match across arms.
The source program and independent claims are unchanged. Native CPU flags,
profile/features/target and all four non-RCS library hashes match. The retained
Cargo differences are local path/dependency fingerprints.

The original harness reports 24 backend threads; `RAYON_NUM_THREADS=48` is
recorded separately and does not describe that custom pool's participation.
Heavy work was paused, and all arms ran sequentially, not interleaved. Each
panel has one cold warm-up and three rotated measured rounds. Three samples
per case support descriptive ranges, not a statistical or cross-machine claim.

The unchanged original harness still emits the historical constant
`baseline_commit: 1ac228...`. The raw field is preserved; it is not the actual
build provenance. Frozen manifests bind the actual 0875ad4/e2e6400 sources and
library/executable hashes. Exact unchanged harness source snapshots accompany
the data.

## Original scaling panel

This repeats the closed admitted nested-message workload while retaining one
entry anchor and fresh public-row addresses. Run/allocator origins repeat:
it is not one larger EVM message, a transaction batch or a block. One copy
uses 14,749 runtime gas, 445 source visits, 293,098 Boolean row visits and
17 native Keccak calls. Signed transaction admission and intrinsic fees are
outside this boundary.

Times are milliseconds: median [full three-sample range]. The last column is
the observed common-layer median, baseline → scheduler.

| Copies | Baseline ms [range] | Scheduler ms [range] | Common layer ms |
| ---: | ---: | ---: | ---: |
| 1 | 201.434 [196.381–204.470] | 209.734 [204.803–212.126] | 31.595 → 35.772 |
| 2 | 219.902 [218.724–221.244] | 215.060 [215.001–229.669] | 38.510 → 42.160 |
| 3 | 219.960 [215.254–220.531] | 214.661 [212.506–225.309] | 43.929 → 47.897 |
| 4 | 226.786 [214.421–232.401] | 220.275 [218.414–240.434] | 47.932 → 51.787 |
| 64 | 340.623 [339.600–364.268] | 320.041 [313.264–335.399] | 140.557 → 125.116 |
| 512 | 1,013.708 [1,003.191–1,085.447] | 884.554 [880.277–937.599] | 616.999 → 488.125 |

At 1…4 copies the common layer regresses by 3.65…4.18 ms, even where whole-time
medians decrease because other spans vary. The single-copy total is 8.30 ms
slower. Source-fold medians remain about 8.5…8.7 ms in this panel. These records
do not isolate the cause of the small-case overhead. O(R) planning is a concrete
source cost worth testing, not an established explanation of every timing change.

The first four instance domains are 64, 128, 256 and 256 positions. PCS domains
remain at the log-16 floor there, then grow to log 20 and log 23 at 64 and 512
copies. Constant floors and actual opened work should be retained when
interpreting the scaling curve.

## Matched-gas storage panel

Each case has about 7.55 million summed runtime gas. The storage controls use
eight distinct cold slots per copy: SLOAD repeats 448 times, SSTORE 188 times.
Their secure storage tries genuinely contain 32 or 4,096 populated keys, while
the account world has two fixed accounts. This measures storage subtree growth,
not global account-tree depth. The original nested workload repeats 512 times.
The prior [matched-gas fixture scope](https://github.com/morgana-gpt/zoltraak/blob/f36739541cc0dbe85218d4b05eea969fe4c3eaa9/benchmarks/storage-control/matched-gas/README.md#L1-L136)
remains applicable.

| Case | Baseline ms [range] | Scheduler ms [range] | Common layer ms |
| --- | ---: | ---: | ---: |
| Original ×512 | 881.247 [875.376–952.183] | 814.671 [799.416–870.117] | 503.962 → 417.939 |
| 32-key SLOAD ×448 | 1,531.145 [1,517.882–1,638.921] | 1,076.632 [1,044.450–1,146.958] | 1,075.619 → 581.033 |
| 32-key SSTORE ×188 | 1,341.288 [1,338.166–1,370.704] | 941.033 [892.184–945.294] | 916.090 → 501.829 |
| 4,096-key SLOAD ×448 | 2,627.857 [2,591.860–2,929.180] | 1,831.190 [1,820.383–1,863.870] | 1,948.516 → 1,133.649 |
| 4,096-key SSTORE ×188 | 2,276.697 [2,261.233–2,289.315] | 1,558.435 [1,548.688–1,567.271] | 1,643.988 → 891.764 |

The common-layer reduction is observed in every gas case. Source-fold medians
stay around 7.9…8.8 ms across the two arms; the older isolated scheduler build's
source-fold regression is not reproduced by this pair. This does not establish
a unique compiler/cache/scheduling cause. All phase samples and process CPU,
fault and context-switch counters are retained; nested spans must not be added.

The same original ×512 statement/header/proof occurs in both panels, yet the
timings differ. They are separate harness/process contexts, and are intentionally
not pooled or selected to form a single best median.

## Setup, audit and retained evidence

Source compilation/key setup are excluded. Original baseline/candidate setup
was 5.240/5.221 s compilation and 19.829/20.091 s key preparation; gas setup was
5.250/5.271 s and 19.401/19.451 s. Cold warm-ups were 890.732/893.258 ms in the
original panel and 2,145.657/1,951.525 ms in the gas panel. They are not included
in warm medians. Validation, packing, packed-buffer cloning and verification
are outside proving time.

Process high-water RSS was 3,954,764/3,998,996 KiB for original arms and
6,678,536/6,686,600 KiB for gas arms. These cumulative marks include setup and
earlier cases; they are not per-case allocation measurements.

The read-only audit checks every actual proof-file size/hash, all 70 retained
acceptance/negative flags, 35 identical pairs and every repeated per-case hash.
It independently reconstructs all eleven case statements from separate typed
claims and base frame counts, checks equal headers, and reconciles source and
adapter visits, rows, terms, port words, Keccak calls and public-row counts.
All recorded build files still match their frozen sizes/hashes.

No key, prover or verifier is invoked by this audit. Acceptance is retained
harness evidence; header equality is checked without reconstructing the compiled
key. The negative flips the first public packet tag 89→88, not a separately
mutated semantic root or output. No worker-claim/cache trace or unique causal
attribution is claimed.

All four raw reports, both parity records, complete build provenance, unchanged
harness snapshots, audit source/results, 70 proof hashes/sizes and every phase
sample are under `benchmarks/storage-control/weighted-incremental-measured/`.
Actual proofs and public endpoints remain on HDD at
`/home/codex/work/evm-message-proof-artifacts/weighted-boolean-xor-incremental/`.
The frozen e2 source and all historical executables/libraries remain unchanged.
