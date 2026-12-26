# Parallel witness generation and block proving

Over [15 ZisK mainnet blocks](rcs-workload.md) with 4,532 transactions
and 445,399,117 execution gas, the updated 12-core build took
**107.70 s to proof (4.136 Mgas/s)**.
The original serial discovery path took 136.44 s
(3.264 Mgas/s) on the same cores. Witness time fell from
37.13 to 11.54 s (68.9% less). Including packing
and proving, throughput rose by 26.7%.

The [first transaction-parallel build](prover-witness.md) used
113.56 s (3.922 Mgas/s) in the same comparison.
Compared with that build, the updated default saves
5.2% of time to proof and increases throughput by 5.4%.
Including local verification and cleanup, the updated rate was 4.044 Mgas/s. All builds produced
identical proof bytes for every input.

## Cost of WG1 and WG2

On 12 cores WG1 used **6.03 s (5.6%)** and
WG2 used **4.78 s (4.4%)** per pass.
All witness work including setup and release accounted for
**10.7%** of time to proof. WG0 is inside WG1.
Signer work is inside WG0. Replay runs alongside ordered execution
and final state processing. Adding the nested rows would double count work.

The WG0 timer covers 4.94 s, equivalent to 90.2 Mgas/s
for the trace alone. Of this, signer preparation used 0.33 s.
The coordinator still executes the transactions to get their effects,
but skips collecting rows. The replay workers collect them concurrently.
The largest change within WG1 since the first parallel build was the
final state walk, from 3.42 to 1.03 s per pass.

Time to proof sums witness, packing and proving. The complete call
also includes statement setup, local verification and cleanup.
The table gives mean seconds per pass over two measured runs of each
build. The two right columns count wins against the first parallel
build across 30 matched block pairs. Each half of the run order supplies
one pair per block.

| Seconds per pass | Serial WG1 | First parallel | Updated | With WG2 reuse | Updated faster | Reuse faster |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| WG0 within WG1 | — | 4.918 | 4.940 | 4.931 | 11/30 | 13/30 |
| Signer precomputation within WG0 | — | 0.338 | 0.329 | 0.333 | 15/30 | 17/30 |
| State postlude within WG1 | — | 3.425 | 1.033 | 0.962 | 30/30 | 30/30 |
| WG1 including WG0 | 25.878 | 8.347 | 6.030 | 5.927 | 30/30 | 30/30 |
| WG2 allocation and writing | 6.295 | 4.935 | 4.782 | 3.328 | 24/30 | 30/30 |
| Releasing records | 3.007 | 0.296 | 0.381 | 0.347 | 7/30 | 8/30 |
| Witness total | 37.133 | 13.929 | 11.540 | 9.951 | 30/30 | 30/30 |
| Packing | 3.322 | 3.382 | 2.686 | 2.441 | 27/30 | 29/30 |
| Proving | 95.982 | 96.247 | 93.475 | 94.816 | 25/30 | 23/30 |
| Time to proof | 136.438 | 113.558 | 107.701 | 107.208 | 30/30 | 29/30 |
| Verification | 2.453 | 2.467 | 2.427 | 2.442 | 30/30 | 25/30 |
| Complete call | 139.305 | 116.442 | 110.130 | 109.652 | 30/30 | 29/30 |

The original build used serial WG1 and parallel WG2. All four modes
use fresh prover scratch. The fourth column of timings
enables a separate 12 GiB limit on WG2 storage between calls. It held up
to 12,768,724,448 bytes and achieved 4.155 Mgas/s to proof. Peak
resident memory was 40.01 GiB on the first parallel build,
35.56 GiB on the updated build and 39.20 GiB with WG2 reuse.
See [individual timings](prover-wg0-pipeline.csv),
[per-block rates](prover-wg0-pipeline-blocks.csv) and
[run totals](prover-wg0-pipeline-runs.csv).

Compared with fresh buffers on the updated build, reuse saved
1.45 s in WG2 (28/30 pairs) and 1.59 s in total witness time.
Proving took 1.34 s longer. The net saving was
0.49 s to proof (20/30 pairs) at an extra 3.64 GiB peak RSS.
Reusing WG2 buffers also changes which images the prover can release
early. The combined measurements include both effects. The size of the
time saving is small relative to the run-to-run variation.

### Variation by block

Relative to the original serial discovery build, the updated default
used less time to proof in 30/30 matched pairs. For individual
block means, time savings ranged from 18.4% to 23.9%.
Witness time savings ranged from 66.6% to 73.5%.
These are the largest and smallest mainnet inputs by gas. The time to
proof and rate use the updated default.

| Block | Transactions | Gas used | Serial WG1 build witness s | First parallel witness s | Updated witness s | To proof s | Mgas/s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 24,628,611 | 627 | 58,862,996 | 4.821 | 1.812 | 1.516 | 14.086 | 4.179 |
| 26,235,156 | 91 | 5,443,474 | 0.536 | 0.185 | 0.142 | 1.569 | 3.468 |

## Physical cores and worker counts

[Witness only](prover-wg0-workers.csv) uses consecutive CPU IDs from
zero. Each process ran a warm-up and one measured pass. The second series
reversed the order. The [averages](prover-wg0-workers-mean.csv) are
seconds per pass. Residual time is the part of WG1 outside the prelude,
WG0 and final processing. It includes any final wait for replay jobs.
The single-worker path runs serial discovery and a one-worker writer.
The 12-core original in the first table already has parallel WG2.

The standalone executable runs without a resident proving key. Its
timings are separate from the witness intervals in full proof runs.

| Workers | WG0 | Final processing | Residual | WG1 | WG2 | Releasing records | Witness | Mgas/s |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | — | — | — | 24.642 | 21.648 | 3.076 | 51.783 | 8.60 |
| 3 | 5.911 | 2.886 | 1.188 | 9.989 | 6.415 | 0.569 | 17.423 | 25.56 |
| 6 | 5.215 | 1.362 | 0.008 | 6.590 | 6.411 | 0.626 | 14.080 | 31.63 |
| 12 | 5.033 | 1.288 | 0.013 | 6.338 | 4.774 | 0.685 | 12.217 | 36.46 |
| 24 | 4.950 | 1.302 | 0.016 | 6.272 | 4.652 | 0.787 | 12.148 | 36.67 |

From 3 to 12 workers, witness generation sped up by
1.43×. Residual time fell from
1.19 s at three workers to 8.2 ms at six.
By twelve workers the ordered part of WG0 still took
4.69 s. Using twice as many workers then saved
69 ms in total witness time. The 12-worker row
uses two L3 caches and the 24-worker row uses four. The tests below
also compare worker counts on the same set of cores.

For the [full proof comparisons](prover-wg0-scaling.csv), the first
number below is the physical core count available to the prover and the
second is the witness pool size. The compact row reuses the main result.
The three additional configurations ran in table order and then in reverse.
All 240 additional proofs verified and matched the reference bytes.
See [per-block results](prover-wg0-scaling-blocks.csv) and
[run totals](prover-wg0-scaling-runs.csv).

| Cores / witness workers | Witness s | Pack s | Prove s | To proof s | Mgas/s | Full call s | Peak GiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 12 compact / 12 | 11.540 | 2.686 | 93.475 | 107.701 | 4.136 | 110.130 | 35.56 |
| 12 spread / 12 | 10.809 | 2.423 | 92.447 | 105.679 | 4.215 | 108.122 | 35.63 |
| 24 / 24 | 11.467 | 2.170 | 66.085 | 79.722 | 5.587 | 82.163 | 35.64 |
| 24 / 12 | 10.733 | 2.188 | 66.155 | 79.075 | 5.633 | 81.511 | 35.24 |

On this machine, 12 witness workers with 24 prover cores gave the best
throughput with fresh buffers. This configuration reached **5.633 Mgas/s**
to proof and 5.464 Mgas/s including local verification and cleanup.
Compared with 24 witness workers it saved 0.640 s in WG2 (30/30 pairs),
0.735 s in total witness generation (30/30) and 0.647 s to proof
(27/30). The prover phase by itself was 1.40× as fast as on the
spread 12-core placement. The speedup including witness generation and packing
was 1.34×. The same worker count may behave differently on other CPUs.

### Buffer reuse on 24 cores

A separate comparison held the witness pool at 12 workers on all 24
physical cores. It used the same 12 GiB retention limit and fresh
arithmetic scratch as the 12-core trial. The order was fresh, retain,
retain, fresh. Rate uses time to proof. The last rate includes local
verification and cleanup. All 160 proof calls verified and matched the
saved bytes.

| WG2 storage | WG2 s | Witness s | Pack s | Prove s | To proof s | Mgas/s | Full Mgas/s | Peak GiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Fresh | 4.059 | 10.888 | 2.268 | 66.434 | 79.590 | 5.596 | 5.431 | 34.97 |
| Retain WG2 | 3.065 | 9.788 | 2.140 | 67.129 | 79.058 | 5.634 | 5.467 | 39.50 |

Retaining the buffers reduced WG2 time by 0.994 s (29/30 pairs).
Mean time to proof fell by 0.532 s (18/30 pairs). Peak RSS
rose by 4.52 GiB. Using fresh buffers by default avoids that
memory cost. The difference between the fresh timings here and in the
scaling table is similar in size to the measured benefit of reuse.
See [individual timings](prover-wg0-mixed.csv),
[per-block means](prover-wg0-mixed-blocks.csv) and
[run totals](prover-wg0-mixed-runs.csv).

### Choosing worker counts

An earlier diagnostic varied the witness and BitZ prime-field worker
counts independently while all 24 physical cores remained available.
The following [run totals](prover-wg0-pools-runs.csv) average two passes
per setting in the displayed order and its reverse. Each run used two
passes through all 20 cases with the first as warm-up. All 320 proofs
were checked against the same references. Times are seconds per measured
mainnet pass. Mul256 is inside the prover.

| Witness workers | Prime workers | WG1 | WG2 | Witness | Mul256 | To proof | Mgas/s |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 24 | 12 | 6.171 | 4.636 | 11.655 | 18.653 | 82.253 | 5.415 |
| 12 | 12 | 6.104 | 4.054 | 10.859 | 18.755 | 81.270 | 5.480 |
| 12 | 24 | 6.146 | 4.026 | 10.894 | 18.214 | 80.589 | 5.527 |
| 24 | 24 | 6.187 | 4.637 | 11.637 | 18.332 | 82.177 | 5.420 |

At the same arithmetic pool size, 12 witness workers beat 24 in all
60 pairs for both WG2 and total witness time. They saved an average of
0.597 s in WG2 and 0.770 s in all witness work per pass. Allowing 24
prime-field workers instead of 12 saved 0.431 s in Mul256 (55 of 60
pairs). Of that saving, 0.419 s fell outside the nested GKR timer.

This temporary build had the updated transaction, trie, record and
packing changes. It still used the original prover allocation paths.
The independent prime-field override is unpublished. See the
[per-block measurements](prover-wg0-pools.csv). The pool sizes depend
on the machine. The public benchmark accepts a witness pool size and
defaults to the available parallelism.

## Where transaction parallelism helped

The coordinator executes each transaction in order and records its starting
state on first access. A WG1 worker replays the transaction from that state
and checks the next continuation. Jobs collect records by component.
WG2 can split a large component across workers even when it comes from a
single transaction. The same merge order is used at every worker count.
Empty and one-transaction blocks skip the extra execution. A one-worker
run still uses serial discovery.

The state root is a separate source of parallel work. After settlement,
the coordinator can hand the 16 children of a prepared fork to workers.
They share read-only final slots. Their results and records return in
nibble order, even when their runtimes differ. An ineligible fork uses the serial walk.
The parent checks the target and arguments for each child call.

The following [witness-only controls](prover-wg0-controls.csv) used the
same 15 blocks and 12 cores. Each process also ran the five Osaka cases.
Each mode ran twice, in reverse order the second time. Every run matched
the reference row counts and image sizes. Word-for-word checks ran
separately. The table uses the measured pass in each process and
reports mean seconds per 445.399 Mgas. The controls were temporary local
builds. Their switches are unavailable in the published program.

| Control | WG0 within WG1 | Postlude within WG1 | WG1 | WG2 | All witness work |
| --- | ---: | ---: | ---: | ---: | ---: |
| Published transaction replay (base) | 5.020 | 3.922 | 8.948 | 4.852 | 14.799 |
| Serial discovery with grouped rows and whole-word trie assembly (ordered) | — | — | 16.340 | 4.700 | 22.144 |
| Transaction replay with that assembly (parallel) | 5.021 | 2.802 | 7.827 | 4.853 | 13.705 |
| Also detach state-root children (fork) | 5.052 | 1.434 | 6.493 | 4.862 | 12.520 |
| Also group neighboring WG2 work (jobs) | 5.050 | 1.430 | 6.486 | 4.761 | 12.355 |

Whole-word assembly saved 1.09 s across the pass. Detaching the children
saved another 1.19 s. Both comparisons favored the change in all 30
paired block measurements. Grouping WG2 work saved 0.10 s in WG2 and
won 26 of 30 pairs there. The CSV also includes trials of typed rows
alone (typed) and together with grouped jobs (both).

In a diagnostic with timers for individual trie visits, assembling
the state root inputs took 0.519 s and executing the child batch took
0.566 s per pass. The sum of the slowest child times over the 15 blocks
was 0.556 s. Summing all children would count overlapping work.

### Retaining selected helper results

Four division and modular arithmetic helpers return values that discovery needs and
the writer otherwise recomputes. Their live results can travel in the
existing WG1 record. This adds no calls to the circuit. It increases
[temporary record payload](prover-wg0-frames.csv) from 16,200,171,360
to 16,592,581,888 bytes over all 15 blocks (+2.42%). The largest increase
on one block was 53,738,688 bytes. The nine final images did not change.
Intermediate frame sizes do change, so regenerate WG1 and WG2 together.

## Packing and scratch allocation

Both builds dispatch small tiles first. For a tall tile of whole words,
the original queue follows one column from top to bottom before moving
to the next. The updated queue groups the same 8,192 rows of neighboring
columns together. Those jobs read adjacent words from the same WG2
frames. Each job keeps its own output offset. The tile order in the
proof stays the same.

In a separate diagnostic, each generated witness was packed with both
schedules, checking every header and word for equality. Across
[60 pairs](prover-wg0-packing.csv) on mainnet witnesses, grouping
neighboring columns won all 60 and reduced mean time per pass from
3.319 to 2.352 s. Smaller groups of 2,048 rows saved another 0.021 s
but can quadruple the number of jobs for a tall tile. These repeated
packing measurements are excluded from the headline throughput.

### Fresh and reusable scratch

The scratch buffer used by the Mul256 reduction requests zeroed storage
when it grows. This lets the parallel kernels perform the first writes
on pages that the allocator can supply lazily. A retained buffer grows
only when the next proof needs more capacity.

For the [isolated arithmetic comparison](prover-wg0-mul256.csv), each
process first proved and verified one product, then used all 15 live
product counts in block order, 20,430,618 products in total. The
operands came from the default standalone generator. Both builds in this
comparison still used the 12-worker prime-field ceiling from
[bitz/src/mul.rs:56-66](https://github.com/morgana-gpt/zoltraak/blob/08b4d7661774f5d8c61ff394410f98e7fca7e158/bitz/src/mul.rs#L56-L66). This isolates the allocation change. Each comparison
used two runs per build in reverse order, keeping the same CPU set and
allocation mode. Times include proving and releasing fresh scratch.
Verification was separate. The table gives seconds per pass.
These standalone workloads have no execution gas.

| Physical cores | Scratch | Before | After | Time change |
| ---: | --- | ---: | ---: | ---: |
| 12 | Fresh | 21.352 | 20.417 | −4.38% |
| 12 | Retained | 19.886 | 19.905 | +0.09% |
| 24 | Fresh | 18.154 | 17.256 | −4.95% |
| 24 | Retained | 16.796 | 16.587 | −1.24% |

The fresh path was faster for every live count at both worker counts.
The cached comparison was less consistent. In a separate check on
three cores the proof, hints and returned query matched byte for byte
on eight sizes using each of the default, dense and zero inputs.

### Lifetimes of large allocations

By default a block hands its WG2 images to the prover, which can release
each family after its final read. With complete, disjoint whole-word
tiles the prover can read the packed words for the final contraction.
A layout that needs the original rows keeps them alive. Smaller changes
release unused Keccak checkpoints early and avoid constructing tables
for an empty native layer.

Sequential callers can instead set a byte limit for retaining the last
verified block's WG2 buffers. This is separate from arithmetic scratch.
The limit applies between calls and excludes allocator overhead.
It does not cap working memory. All rows are filled again on the next
proof. The buffers still contain witness data between proofs, so callers
should clear or drop the cache before crossing a trust boundary.

## When one transaction dominates

The [12 synthetic inputs](prover-wg0-skew-inputs.csv) hold the loop body
constant at 163,840 payload PUSH operations. Each of 320 repetitions
cycles through widths 1 to 32 sixteen times. Loop control is extra. Seven blocks divide
the work evenly among 1, 2, 4, 8, 16, 32 or 64 signed transactions.
In the other five a single transaction does the loop work and the rest
revert. The long transaction can appear first, in the middle or last.
The execution gas varies with transaction count, totaling 15,724,009 gas.
The same synthetic input always produced the same serialized proof
across the builds. These inputs are excluded from the mainnet rates.

A [transaction scheduling control](prover-wg0-balance.csv) tested having
the coordinator run the last transaction directly (tail). This helps
when the longest transaction happens to be last. It gives no comparable
benefit for an equally expensive first transaction, so the schedule does
not depend on that assumption.

### More frequent checkpoints

A separate [discovery-only experiment](prover-wg0-checkpoints.csv) suspended
at instruction fetches and recorded new replay starting points within a
transaction. The experiment limited each copy of local state to
512 KiB, including the first envelope copy, and allowed up to 64 successful
splits per block. First touches were recorded separately.
A declined split continued the same transaction.
The diagnostic checked every record against serial generation. It has no
published switch and does not measure WG2 or proving. Its transaction
control always runs the trace, including on a single transaction.
The grouped control discovers each block once with no trace.

| Schedule | Mainnet discovery s | Synthetic discovery s |
| --- | ---: | ---: |
| Grouped only | — | 1.480 |
| Between transactions | 8.048 | 1.711 |
| Also every 32,768 eligible fetches | 8.118 | 0.854 |
| Also every 8,192 eligible fetches | 8.190 | 0.793 |

In the transaction control, time outside the measured prelude, signer
work, trace, postlude and state release totaled 1.58 ms per mainnet pass.
That is an upper estimate of the wait for outstanding replay jobs.
On the synthetic set the corresponding residual was 993 ms. Checkpoints
reduced it to 42 ms at the shortest interval. The extra bookkeeping
increased total discovery time on the mainnet blocks, so the default
continues to split at transaction boundaries.

### Complete synthetic proofs

The [same blocks](prover-wg0-skew.csv) ran with serial WG1,
transaction replay and the updated build. Each cell is a sum
over one measured pass after a warm-up, in seconds. The input set is
small and has only one sample per build and block.

| Build | WG1 | WG2 | Witness | Prove | To proof |
| --- | ---: | ---: | ---: | ---: | ---: |
| serial | 2.338 | 0.806 | 3.488 | 9.576 | 13.351 |
| replay | 1.384 | 0.583 | 2.080 | 9.410 | 11.779 |
| updated | 1.289 | 0.558 | 1.943 | 9.279 | 11.462 |

Over their combined 15.724 Mgas, these cases ran at 1.178 Mgas/s
with serial discovery and 1.372 Mgas/s on the updated build.
The balanced 16-transaction case used 1,333,504 gas and took 113 ms
for the updated witness. Putting the full loop in one of the 16
transactions used 1,333,489 gas and raised witness time to 196–216 ms.
The position of that transaction varied. The two shapes have the same
number of payload instructions and almost the same gas. They expose
different amounts of independent work.

## Reproduction and validation

The [20 input cases](prover-witness.md) include five standalone Osaka
vectors. Each standard proof run processed them alongside the 15
mainnet blocks. Their times and gas are excluded from the mainnet sums.
Each process used a resident key. Trial zero warmed up the process on
all 20 inputs. Trial one supplied the timing on those same inputs.
The main order was serial WG1, first parallel, updated, WG2 reuse,
then the reverse. All 320 proof calls verified against the expected block and parent.
Each serialized proof matched the original reference for its input.
The [published manifest](prover-witness-workload.csv) matched all 22
block and witness file hashes. Every captured proof in the main and
scaling runs matched the corresponding manifest digest. The serialized
program statistics were also identical.

Use a clean checkout of each revision and the native release commands
in [the first comparison](prover-witness.md). The original build used
[examples/evm_block/src/lib.rs:269-301](https://github.com/morgana-gpt/zoltraak/blob/70df9825aab26cd0db11fef9b13e7f05ff6706c2/examples/evm_block/src/lib.rs#L269-L301). The first parallel build used
[examples/evm_block/src/transactions.rs:137-195](https://github.com/morgana-gpt/zoltraak/blob/001b0054e606839ebde446ec283b792902ebd246/examples/evm_block/src/transactions.rs#L137-L195). The updated build used [examples/evm_block/src/lib.rs:265-329](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/examples/evm_block/src/lib.rs#L265-L329).
Regenerate the program before building the examples. A second generation
from the released source reproduced the affine kernels, both witness
sources, the matrix and V-SPARK sources and the extraction terms exactly.
Only the two generated witness sources changed from the first parallel
build. The other four artifacts remained byte-identical.

The CPU was an AMD EPYC 7443P. Compact placement used 0–11, spread
placement used 0–2, 6–8, 12–14 and 18–20, and 24 cores used 0–23.
No run used two hardware threads on the same core. Set the Rayon count
to the number of selected physical cores. The updated prime-field pool
has its own ceiling, shown in [bitz/src/mul.rs:56-66](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/bitz/src/mul.rs#L56-L66).
All three builds used rustc 1.102.0-nightly (3839a756d) with native CPU
features, `CARGO_PROFILE_RELEASE_LTO=false`, 16 application codegen units
and 256 per generated witness crate. File reads, input decoding, key setup, reference checks and
serialization are outside the timed call.

Pass one measured trial and fresh prover scratch for the main comparison.
The optional flags follow the scratch argument and precede the block
groups. Use `--witness-workers 12` to reproduce the 24 / 12 split.
Use `--image-cache-bytes 12884901888` for WG2 reuse.
See [examples/evm_block/examples/prove_cost.rs:60-84](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/examples/evm_block/examples/prove_cost.rs#L60-L84) and [examples/evm_block/examples/prove_cost.rs:132-173](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/examples/evm_block/examples/prove_cost.rs#L132-L173).
A separate serial comparison checked each component range and all nine
images on the 20 regular cases, 12 alignment cases, 12 transaction
distributions and a two-transaction block with a reverted child call.
See [examples/evm_block/examples/witness_cost.rs:43-95](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/examples/evm_block/examples/witness_cost.rs#L43-L95). The last case also exercised three witness workers
on twelve cores with a 16 MiB cache. Two additional CLZ vectors ran with
the [fork-active timestamp described earlier](prover-witness.md).

## Implementation references

| Change | Published source |
| --- | --- |
| Discover transactions in order and replay from snapshots | [examples/evm_block/src/transactions.rs:139-205](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/examples/evm_block/src/transactions.rs#L139-L205) |
| Run WG1 and WG2 in the witness pool | [examples/evm_block/src/transactions.rs:207-236](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/examples/evm_block/src/transactions.rs#L207-L236) |
| Join state-root children in nibble order | [examples/evm_block/src/transactions/trie.rs:85-143](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/examples/evm_block/src/transactions/trie.rs#L85-L143) |
| Partition sparse rows into disjoint writes | [witness-runtime/src/allocation/grouped.rs:296-342](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/witness-runtime/src/allocation/grouped.rs#L296-L342) |
| Reuse selected helper results | [dsl-macros/src/lib.rs:203-207](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/dsl-macros/src/lib.rs#L203-L207) |
| Schedule neighboring word columns together | [src/verifier/prover/pack.rs:371-397](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/src/verifier/prover/pack.rs#L371-L397) |
| Read complete columns from the packed witness | [src/verifier/prover/generated.rs:208-267](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/src/verifier/prover/generated.rs#L208-L267) |
| Bound reusable WG2 output between proofs | [examples/evm_block/src/lib.rs:78-119](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/examples/evm_block/src/lib.rs#L78-L119) |
| Allocate fresh arithmetic scratch | [bitz/src/gkr.rs:46-65](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/bitz/src/gkr.rs#L46-L65) |
| Repeat the standalone arithmetic workloads | [bitz/examples/mul_cost.rs:28-77](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/bitz/examples/mul_cost.rs#L28-L77) |
