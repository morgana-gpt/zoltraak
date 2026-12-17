# Measured ordered-row scheduling comparison

All 32 actual proofs in this pair verified in the maintained harness, and all
16 paired proof files are byte-identical. The isolated scheduler reduced warm
median proving time by 12.4% for the original workload and 37.8…41.8% for the
four storage controls in this run. The complete samples include a source-fold
regression; no phase or unfavorable sample is omitted.

This is an actual measurement, separate from the earlier work-unit simulation.
It measures only the weighted scheduler against its original baseline. It
includes neither the later Boolean first-message optimization nor the fixed-XOR
kernel or matrix/topology candidate. Incremental performance when combined with
other optimizations requires a separate matched comparison.

## Workload and source

The five cases are the published closed-workload controls at about 7.55 million
summed runtime gas. One source program/key contains 985 source components plus
13 fixed boundary components. The source payload, statements, headers, protocol
14, Ordinary profile and inverse-rate log 1 are identical across arms.

Repetition retains one entry anchor, clones source frames, repeats run/allocator
origins and gives public rows fresh addresses. This is backend workload scaling,
not one larger EVM message, a transaction batch or a block. Storage fixtures
commit genuinely populated 32-key or 4,096-key secure tries, but their account
world has two fixed accounts. They measure storage subtree work rather than
global account-tree depth. The existing [matched-gas report](https://github.com/morgana-gpt/zoltraak/blob/f36739541cc0dbe85218d4b05eea969fe4c3eaa9/benchmarks/storage-control/matched-gas/README.md#L1-L136)
records the complete fixture/admission/authentication scope.

| Case | Copies | Summed gas | Source visits | Boolean row visits | Native Keccak calls |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original nested message | 512 | 7,551,488 | 227,840 | 150,066,176 | 8,704 |
| 32-key SLOAD, eight distinct slots | 448 | 7,550,144 | 344,960 | 184,104,256 | 15,680 |
| 32-key SSTORE, eight distinct slots | 188 | 7,551,208 | 285,760 | 149,229,136 | 11,092 |
| 4,096-key SLOAD, eight distinct slots | 448 | 7,550,144 | 590,016 | 309,947,904 | 36,736 |
| 4,096-key SSTORE, eight distinct slots | 188 | 7,551,208 | 513,992 | 254,679,088 | 28,764 |

The baseline native executable is built from `e86e4cf173207cf165eb6d4d465f48829bcce10d`;
its SHA256 is `a2cc3c5eacb6ab0ea39a05f4bf8639364c575c51ac8d6861b5452cb7a58b50f1`.
The scheduler executable is built from clean
`07ccb449c2b67c5894cd87c797675828b1be97ee`; its SHA256 is
`889d00289d3a41d2050704be5adeb4c980b81d4db5f3dfc09127e2b6b9b173b8`.
The three harness source files and four non-RCS libraries match exactly.
Both arms compile dependencies with `-C target-cpu=native`. The recorded
environment has `RAYON_NUM_THREADS=48`; this does not itself report the custom
backend pool's actual per-dispatch participation.

The [source change](https://github.com/morgana-gpt/zoltraak/blob/07ccb449c2b67c5894cd87c797675828b1be97ee/src/verifier/prover/cubic/ranges.rs#L1-L74)
partitions large instance-axis row vectors into at most four ordered work ranges
per backend thread, with the original small-vector schedule retained. It
preserves row coordinates, arithmetic bodies and in-place folds. The source
commit includes coefficient/state oracles with arbitrary nonzero residuals;
actual full-proof parity below supplements those checks.

## Warm proving times

Each arm ran one cold warm-up and three rotated rounds over all five cases,
sequentially while other heavy work was paused. The arms are sequential rather
than interleaved. Values are milliseconds: median [full three-sample range].
All samples are retained; no statistical significance or cross-machine result
is claimed.

| Case | Baseline ms [range] | Scheduler ms [range] | Median time reduction |
| --- | ---: | ---: | ---: |
| Original ×512 | 1,234.755 [1,215.496–1,332.580] | 1,081.450 [1,076.820–1,114.281] | 12.4% |
| 32-key SLOAD ×448 | 2,223.158 [2,196.736–2,320.601] | 1,382.571 [1,379.792–1,458.000] | 37.8% |
| 32-key SSTORE ×188 | 1,949.008 [1,927.287–1,963.208] | 1,182.411 [1,169.132–1,208.456] | 39.3% |
| 4,096-key SLOAD ×448 | 4,069.705 [3,946.725–4,166.841] | 2,439.630 [2,430.893–2,485.953] | 40.1% |
| 4,096-key SSTORE ×188 | 3,500.778 [3,471.038–3,506.363] | 2,038.522 [2,032.298–2,044.189] | 41.8% |

Source compilation was 5.234 / 5.261 s and key setup 19.467 / 19.492 s for
baseline/scheduler. Those costs, fixture checks, packing, packed-buffer cloning,
verification and negative checks are outside the proving timer. Cold warm-ups
were 2,485.158 / 2,215.324 ms and are excluded from the table. Process peak RSS
was 6,677,884 / 6,687,996 KiB, a cumulative high-water mark including setup and
previous cases, not a per-case memory estimate.

## Retained phase changes and limits

| Case | Common layer median, baseline → scheduler ms | Source folds median, baseline → scheduler ms |
| --- | ---: | ---: |
| Original ×512 | 854.188 → 692.136 | 10.584 → 14.551 |
| 32-key SLOAD ×448 | 1,747.234 → 902.181 | 9.623 → 13.182 |
| 32-key SSTORE ×188 | 1,530.797 → 744.726 | 10.652 → 14.888 |
| 4,096-key SLOAD ×448 | 3,372.438 → 1,696.854 | 10.007 → 13.373 |
| 4,096-key SSTORE ×188 | 2,841.413 → 1,349.269 | 10.678 → 14.502 |

The common-layer reduction is observed. The source-fold regression is also
observed: candidate samples range up to 20.578 ms, including the first
32-key SSTORE sample. Its source is not directly edited by the scheduler patch;
these records do not isolate why that subspan regressed. Full phase samples and
user/system CPU, faults and context switches remain in the raw reports.
Spans nest and must not be added as disjoint costs.

The process CPU/wall ratios rise from about 8.2…12.5 to 15.7…16.3 across case
medians. That is compatible with more concurrent work, but is not a direct
measurement of useful worker utilization, cache behavior or actual queue claims.
The measurements do not establish a unique scheduling/cache/allocator cause.
They also do not turn the earlier simulated makespan ratios into proof-time
predictions. The candidate retains its O(R) planning scans and modeled late-round
regressions; adoption still depends on the next incremental comparison.

## Proof and artifact audit

The read-only audit checks every saved file's size and hash, all 32 retained
acceptance/negative flags, all 16 paired bytes, and the three identical measured
proofs per case. The warm-up matches its case. It independently reconstructs
all five complete statements from separate typed claims and base frame counts,
using the previously published literal packet constructor. It checks equal
headers and reconciles actual visits, rows, terms, ports and Keccak counts.
All recorded build files still match their frozen sizes/hashes.

This audit invokes no key setup, prover or verifier. Cryptographic acceptance is
the retained timed-harness result. Header equality is checked across arms, not
reconstructed from compiled-key metadata. The negative precisely flips
`read_once[0][1]`, the first packet tag 89→88; it is not a separately mutated
semantic root/output. The [unchanged proving/negative code](https://github.com/morgana-gpt/zoltraak/blob/07ccb449c2b67c5894cd87c797675828b1be97ee/benchmarks/storage-control/storage_control.rs#L374-L410)
defines that scope.

The published `benchmarks/storage-control/weighted-scheduler-measured/` directory
retains both raw reports, root manifests/parity evidence, source/library build
manifests, audit source/JSON, all 32 proof hashes/sizes, complete phase samples,
public endpoint hashes and the summary table. Actual proofs and statements stay
on HDD under
`/home/codex/work/evm-message-proof-artifacts/weighted-row-scheduler-paired/`.
The build manifest's zero-proof marker describes build preparation, before
these later 16 scheduler measurements. No proof was run by the artifact auditor.
