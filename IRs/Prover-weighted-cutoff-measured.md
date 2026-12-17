# Weighted scheduling with a short-domain cutoff: measured panels

All 70 actual proofs verified in the maintained harnesses, and all 35 paired
proof files are byte-identical. Against the frozen Boolean+fixed-XOR baseline,
the cutoff candidate is nearly neutral at 1…4 copies, improves the original
64/512-copy medians by 6.7/9.6%, and improves the matched-gas medians by
10.4…34.8%. The 4-copy median is 3.288 ms slower; that result and every sample
are retained.

The earlier single-copy increase is not observed in this fresh panel. This is
an observed net result, not proof that partition scans alone caused the earlier
regression. The original and gas panels are separate process contexts and are
not pooled. No node-level parallel matrix change is included in these arms.

## Fixed implementation and scope

Baseline source is `0875ad40dcae83a942dd0697ea0762fed63a175c`; candidate source is
`72af8491aadb73ab1395bf9c7b0c84b1041508bc`. The candidate includes the reviewed
weighted scheduler and the domain-at-most-256 pre-scan gate. It keeps the
arithmetic, first Boolean method, fixed-XOR kernel, partitioner, sparse
regrouping and other axes unchanged. The
[candidate and bound note](https://github.com/morgana-gpt/zoltraak/blob/e6526216d4ea62ab7009262cbaa2b1d8ac044ca3/IRs/Prover-weighted-domain-cutoff.md#L1-L85)
records its scope, coefficient/state checks and frozen executables.

Every arm uses the same program/key: 985 source components plus 13 fixed public
boundary components, Ordinary profile, protocol 14 and inverse-rate log 1.
Statements, headers and actual visit/row/term/port/Keccak counts match across
arms. Native CPU flags, profile/features/target, unchanged harness sources and
all four non-RCS library hashes match. Local Cargo path/dependency differences
remain recorded.

These workloads repeat complete admitted-message witnesses with one entry
anchor and fresh public-row addresses, retaining repeated run/allocator origins.
They are not one larger EVM message, a transaction batch or a block. Gas is
summed runtime opcode gas; signed admission, intrinsic fees and block integration
are outside the boundary. The storage fixtures commit 32 or 4,096 populated
secure-trie keys while keeping two fixed accounts. They measure storage subtree
growth, not account-tree depth. The published
[matched-gas fixture scope](https://github.com/morgana-gpt/zoltraak/blob/f36739541cc0dbe85218d4b05eea969fe4c3eaa9/benchmarks/storage-control/matched-gas/README.md#L1-L136)
continues to apply.

## Original scaling panel

Each arm ran one cold warm-up and three rotated measured rounds while other
heavy work was paused. Arms ran sequentially. Values are milliseconds: median
[full three-sample range]. The last column retains common-layer medians.

| Copies | Baseline ms [range] | Cutoff ms [range] | Common layer, baseline → cutoff ms |
| ---: | ---: | ---: | ---: |
| 1 | 202.940 [200.987–203.713] | 202.338 [197.171–206.253] | 32.747 → 31.039 |
| 2 | 218.350 [212.934–219.763] | 218.001 [216.454–223.836] | 37.610 → 40.588 |
| 3 | 218.690 [208.386–233.318] | 219.385 [218.971–221.233] | 43.525 → 44.677 |
| 4 | 221.114 [215.566–235.666] | 224.402 [214.280–230.065] | 48.491 → 46.581 |
| 64 | 342.979 [326.397–368.005] | 320.049 [317.668–337.389] | 141.902 → 121.176 |
| 512 | 936.567 [933.475–1,020.049] | 846.671 [844.752–905.304] | 563.319 → 474.554 |

At 1…4 copies, median changes range from −0.603 to +3.288 ms, with overlapping
sample ranges. The common stage is still mixed at 2/3 copies; it must not be
described as uniformly improved. Source-fold medians stay about 8.6…8.8 ms.
The first four instance domains are 64/128/256/256, so the new source skips
range planning throughout their instance axis. The measurement does not isolate
the effects of scans, wrapper/code generation, caches or scheduling separately.

One copy has 14,749 runtime gas, 445 source visits, 293,098 Boolean row visits
and 17 native Keccak calls. PCS remains at the log-16 floor through four copies,
then reaches log 20/23 at 64/512 copies. These floors and the three-sample scope
limit any asymptotic interpretation.

## Matched-gas panel

The five cases have about 7.55 million summed gas. Original repeats 512 times;
eight-distinct-slot SLOAD repeats 448 times and SSTORE 188 times at both storage
sizes. No source work or authentication is stubbed to equalize gas.

| Case | Baseline ms [range] | Cutoff ms [range] | Common layer, baseline → cutoff ms |
| --- | ---: | ---: | ---: |
| Original ×512 | 884.217 [866.510–907.058] | 792.081 [766.986–826.325] | 503.618 → 411.852 |
| 32-key SLOAD ×448 | 1,476.507 [1,448.083–1,561.494] | 1,041.918 [1,035.999–1,131.007] | 1,012.807 → 568.439 |
| 32-key SSTORE ×188 | 1,314.867 [1,291.035–1,323.155] | 909.557 [909.396–921.252] | 892.735 → 486.971 |
| 4,096-key SLOAD ×448 | 2,656.737 [2,655.832–2,714.391] | 1,804.025 [1,766.752–1,829.560] | 2,016.075 → 1,113.247 |
| 4,096-key SSTORE ×188 | 2,324.111 [2,288.618–2,341.155] | 1,514.811 [1,489.966–1,562.107] | 1,679.717 → 883.768 |

All five medians and common-layer medians improve in this panel. Source folds
remain about 8 ms. Complete phase samples, user/system CPU, faults and context
switches accompany the raw reports; nested spans are not disjoint costs.
The same original ×512 statement/header/proof occurs in both panels, with
different timings. Those process/harness contexts remain separate rather than
forming a selected or pooled median.

## Setup and independent artifact audit

Source compilation/key setup, fixture validation, packing, packed-buffer
cloning, verification and negative checks are outside the proving timer.
Original baseline/cutoff compilation was 5.293/5.286 s and key preparation
19.995/19.885 s; gas compilation was 5.272/5.232 s and key preparation
19.466/19.392 s. Cold warm-ups were 912.576/902.213 ms for original and
2,033.042/1,964.233 ms for gas, excluded from warm tables.

Process peak RSS was 4,003,872/4,016,544 KiB in the original arms and
6,682,012/6,682,528 KiB in the gas arms. These are cumulative high-water marks
including setup and prior cases, not per-case allocations. Original reports
record 24 backend threads and a separate `RAYON_NUM_THREADS=48` environment.

The read-only audit independently checks 70 proof file sizes/hashes, all retained
acceptance/negative flags, 35 identical pairs and repeated per-case proof hashes.
It reconstructs all eleven case statements from separate typed claims and base
frame counts, checks equal headers, and reconciles source/adapter visits, rows,
terms, ports, public rows and Keccak calls. Frozen executable/library/harness
files match their recorded hashes. Tracked source hashes match the immutable
published commits, with later live-checkout changes recorded separately while
root integrates the combined source.

This audit does not run a key, prover or verifier; acceptance is retained
harness evidence. It checks header equality without reconstructing compiled-key
metadata. The negative changes only the first public packet tag 89→88, not an
independently mutated semantic root/output. The original report's historical
`baseline_commit: 1ac228...` label is retained; actual build provenance is
0875ad4/72af849 in the manifests.

Both raw panels, root manifests/parity, audit source/results, all 70 proof hashes,
source snapshot checks and complete phase samples are retained under
`benchmarks/storage-control/weighted-cutoff-measured/`. Actual proofs and public
endpoints remain on HDD under
`/home/codex/work/evm-message-proof-artifacts/weighted-domain-cutoff-incremental/`.
No new candidate is built by this audit, and no historical frozen arm is changed.
