# Ordered work ranges for the common instance axis

This isolated prover candidate changes scheduling of existing row arithmetic.
It starts at `ecb11f24ccb36fc489688fc2ec6dd53a151a58bd` and includes no Boolean
first-message, fixed-XOR or topology candidate. No circuit, key, parameter,
verifier, transcript, component ID or row coordinate changes. It is a candidate
for measurement, with no claimed proving speedup.

The target is the common quadratic layer's instance axis. Existing dense and
packed-Boolean messages retain one arithmetic body each. Dense bind retains
its existing in-place arithmetic. Sparse component regrouping, later axes,
Boolean lookup construction and materialization remain unchanged.

## Partition

For P backend threads and R ordered rows, retain the original schedule whenever
P ≤ 1 or R ≤ 16 × (4P). This uses the existing 16-row bind grain. It keeps the
small bus vectors on the existing path and avoids coarsening already short
claims. Otherwise form at most J = min(R, 4P) contiguous, nonempty ranges.

For current row length lᵢ, use integer work wᵢ = max(1, lᵢ). Packed-Boolean
length is the existing ceil(nᵢ / 2ᵈ) after d instance challenges. Dense length is
the existing vector length. Sum T = Σ wᵢ. Divide T = qJ + r and place cumulative
targets tⱼ = qj + min(j, r), for 1 ≤ j < J. Scan rows in order and close a range
after the first complete row crossing a target. If that row crosses several
targets, skip those targets; never create empty ranges or split the row.

Every original position occurs once in its original order. An indivisible
heavy row may reduce the range count below J. With integer weights, every
range has work at most ceil(T/J) + max(wᵢ) − 1. A single dominant row remains
an unavoidable serial job under this candidate's scope.

The total and targets use u128. On supported 32/64-bit targets there are at
most usize::MAX rows, each with weight at most usize::MAX; their product fits
u128. The quotient/remainder formula never forms T × J. Saturating budget
arithmetic handles oversized thread counts. Empty inputs retain the existing
neutral reduction, and zero-length rows have weight one for partition progress.

## Execution and invariance

Messages run the existing guided queue over the range indices and process the
unchanged row body sequentially within each range. Per-thread scratch remains
reusable across rows. Bind constructs disjoint mutable row slices with safe
`split_at_mut` calls, then runs the unchanged per-row fold within those slices.
There is no duplicate ABC payload and no inner-row split.

For a fixed challenge and existing weights, each row contributes the same four
coefficients. Addition in GF(2¹²⁸) is exact, associative and commutative, so
regrouping those additions preserves every coefficient, including nonzero
residuals and off-cube evaluations. Each bind writes only its original row's
prefix and truncates it as before. Row indices and all equality-weight bit
coordinates remain unchanged. The axis-weight fold runs after the dispatch
barrier as before. Thus this scheduling change introduces no new acceptance
condition or degree assumption.

## Simulation, not timing

The [matched-gas work-distribution inputs](https://github.com/morgana-gpt/zoltraak/blob/f36739541cc0dbe85218d4b05eea969fe4c3eaa9/benchmarks/storage-control/matched-gas/analysis/analysis.md#L1-L73)
contain actual rows and visits from five closed workloads. The retained scripts
model the dependency's [guided claim law](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/parallel/src/lib.rs#L232-L260):
clamp remaining jobs / (4P) to 1…4,096. The model uses 24 equal-speed workers,
fresh counter reads, no startup latency and service cost proportional to row
entries. It does not reconstruct actual worker claims, cache misses, allocator
behavior or wall time; the real queue permits stale reads and late arrivals.

| Workload | Modeled message makespan old/new | Modeled dense-bind makespan old/new | Largest range / target length work |
| --- | ---: | ---: | ---: |
| Original ×512 | 1.94 | 1.88 | 1.013 |
| 32-key SLOAD ×448 | 3.30 | 3.21 | 1.039 |
| 32-key SSTORE ×188 | 3.54 | 3.26 | 1.037 |
| 4,096-key SLOAD ×448 | 3.75 | 3.53 | 1.038 |
| 4,096-key SSTORE ×188 | 3.93 | 3.72 | 1.046 |

These ratios sum modeled work-unit makespans across instance rounds, not proof
times. Message service cost counts the next-even scratch length; bind counts
adjacent pairs and excludes the first three packed lookup binds. All five
Boolean vectors take the weighted path. Their 737 child-reference rows span
16…36 new ranges instead of 3…4 old guided claims in the fresh-counter model.

The large aggregate gains are dominated by early rounds. Later rounds can
regress: original round 12 reaches about 100% modeled utilization on the old
queue versus 90% with ranges. Length weights differ from next-even message or
pair work when vectors are short; the worst service-work job/mean ratio reaches
1.89 despite the much smaller length-work imbalance. No unfavorable round is
discarded. Small bus controls give old/new ratios about 0.92…1.04, supporting
the explicit small-vector fast path rather than applying coarsening everywhere.

The [existing scalar-pair message arithmetic](https://github.com/morgana-gpt/zoltraak/blob/5b5c024089685dec77f0997b1ee6d48bb8242184/src/verifier/prover/cubic.rs#L383-L397)
has no SIMD-eight remainder loop. The model therefore does not reinterpret
odd lengths as SIMD tail costs or claim an allocator diagnosis.

Partitioning costs two O(R) header scans per changed message/bind and O(P)
range metadata, without an R-sized weight array. At 24 workers the range vector
uses at most 1,536 payload bytes; bind adds at most 1,536 bytes for mutable slice
descriptors. For the original and 32-key SSTORE shapes, rebuilding every changed
message/bind plan adds approximately 4.3 million row-length reads over the full
instance axis. This overhead remains to be measured, particularly in late rounds.

## Validation and measurement boundary

The source retains the unweighted message path as an oracle. Independent test
polynomial convolution checks actual four-coefficient messages for arbitrary
field values and weights, not only satisfied constraints. The state oracle
compares every bind and subsequent axis transition, including component holes,
0/1 challenges, nonzero residuals, packed padding and odd/short extents.
Partition checks cover empty/zero/huge weights, exact position coverage,
nonempty ordered ranges, the indivisible-work bound and disjoint mutable slices.

Native all-target checking, the no-default library and prover-without-BitZ
feature checks pass. All six targeted Cubic checks pass: the two retained
Boolean/dense checks, two partition/mutable-coverage checks and two new
coefficient/state checks. These checks produce no proof and perform no key
setup. Exact commands and source hashes are in the retained validation record;
the matched native harness freeze follows separately.

Root will compare actual proofs and stage/resource measurements before deciding
whether to adopt it. The source program and independent public claims remain
those of the published matched-gas study. Model reproduction is simply
`python3 simulate.py` and `python3 secondary.py` in the scheduler-simulation
directory; both read the published sibling analysis table, not witness advice.

## Frozen native comparison arm

The executable was built from clean source commit
`07ccb449c2b67c5894cd87c797675828b1be97ee`. The
[range helper](https://github.com/morgana-gpt/zoltraak/blob/07ccb449c2b67c5894cd87c797675828b1be97ee/src/verifier/prover/cubic/ranges.rs#L1-L74),
[message paths](https://github.com/morgana-gpt/zoltraak/blob/07ccb449c2b67c5894cd87c797675828b1be97ee/src/verifier/prover/cubic.rs#L125-L214),
[dense bind](https://github.com/morgana-gpt/zoltraak/blob/07ccb449c2b67c5894cd87c797675828b1be97ee/src/verifier/prover/cubic.rs#L297-L324)
and [independent coefficient oracle](https://github.com/morgana-gpt/zoltraak/blob/07ccb449c2b67c5894cd87c797675828b1be97ee/src/verifier/prover/cubic/scheduling_tests.rs#L97-L139)
are fixed at that commit. Later provenance-only commits do not alter its binary.

The retained executable is
`/home/codex/work/evm-message-proof-artifacts/storage-weighted-range-simulation/storage-control-native`,
SHA256 `889d00289d3a41d2050704be5adeb4c980b81d4db5f3dfc09127e2b6b9b173b8`.
Its exact link command, library hashes, source hashes, empty tracked diff and
zero proof-run count are in `build-manifest.json` beside the simulation data.
The comparison record confirms that all three harness sources, native flags
and the four non-RCS libraries match the frozen matched-gas baseline.

Rebuild this arm using the unchanged storage-control build script from the
source commit, with a fresh HDD artifact directory. Root can run the existing
matched-gas cases under this arm, or link its other unchanged harness against
the recorded RCS library. No proof, key setup or performance measurement was
performed while preparing this candidate. Actual proof parity and performance
remain the next decision point.
