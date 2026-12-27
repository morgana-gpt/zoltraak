# One offset rule for opcode fetch and all PUSH widths

Every fetch and every successful PUSH1 through PUSH32 immediate read
uses the same 16 offset groups. The rule fixes the upper four bits of
the byte offset. One selector bit remains inside each group. PUSH0 has
no immediate, so only its fetch changes. A failed PUSH that exits before the read
keeps its original path. Opcode frequency plays no role in the choice.

On 15 mainnet blocks with 445,399,117 gas, time to proof changed from
**108.13 to 105.40 seconds**
(−2.52%). Throughput changed from
**4.119 to 4.226 MGas/s** at 12 cores. The comparison uses
the same [transaction-parallel host](prover-wg0.md) on both sides.
This remains a separate circuit experiment. The [four-page PDF](rcs-uniform.pdf)
summarizes the results. The [summary CSV](rcs-uniform-summary.csv)
and [per-block CSV](rcs-uniform-comparison.csv) give both core counts.
In the data, layout
`000` is the baseline and `4432` is the uniform split.

I recommend keeping the uniform split on the experiment branch.
Throughput rose 2.59% at 12 cores and 2.60% at 24 cores. The
12-core verifier took 20.27 ms longer per block with the key in memory.
Witness-to-proof time fell on 12 of 15 blocks at 12 cores and 10
of 15 at 24 cores. Block 26,235,168 contributed about half of
the time saved at 12 cores and two fifths at 24. Removing this
block leaves a 1.38% and a 1.64% time reduction respectively.
Both empty and tiny stress cases took longer with the uniform split.

## What holds for every offset

For each affected call, every one of its 16 paths saves the same number
of Boolean targets, witness bits and committed words. The saving varies
by width. It ranges from 236 to 1,228 Boolean targets, 240 to 1,232
witness bits and 4 to 19 committed words. The minimum applies to fetch
and PUSH1. PUSH11 saves 556 targets and PUSH13 saves 620.

The [distribution-independent bounds](rcs-alignment-costs.md) for
the all16 layout still apply. Splitting can add at most 9,858 nominal
128-instance batches across these 33 families in one proof. At or above
319,617 total affected calls, the batch count cannot increase, whatever
their widths or offsets. That is a sufficient condition for one metric.
Tile counts, partial batches at other sizes and fixed linear-layer work
can still grow. There is no worst-case elapsed-time guarantee.

A small example shows why this distinction matters. Consider fifteen
PUSH1 instructions starting at PC 0 followed by STOP. The 16 fetches
start at offsets 0, 2, …, 30. The 15 immediate reads start at 1, 3,
…, 29. Counting only these two families, committed words fall from
941 to 817, while nominal batches rise from 26 to 277. The original
layout uses 11 + 15 groups. Splitting gives 16 × 7 + 15 × 11.
Tile descriptors rise from 15 to 123. Other calls in a real block can
share these batches. The [per-width table](rcs-align-bounds.csv)
and the [batching calculation](rcs-alignment-costs.md#exact-batching-bound-for-one-width)
give the inputs to this example.

## Throughput on twelve and twenty-four cores

Both configurations use 12 witness workers. In the second row the
proving pool and CPU affinity increase to 24 physical cores. The warm-up and measured inputs
were identical. On 24 cores the process order was uniform, baseline,
baseline, uniform. All 160 additional calls verified. For each layout
the 24-core proof bytes were identical to the 12-core results.

| Prover / witness | Base s | Uniform s | Base MGas/s | Uniform MGas/s | Rate change |
| --- | ---: | ---: | ---: | ---: | ---: |
| 12/12 | 108.130 | 105.400 | 4.119 | 4.226 | +2.59% |
| 24/12 | 79.450 | 77.436 | 5.606 | 5.752 | +2.60% |

Each time is the mean of two 15-block passes. The two adjacent pairs
changed time to proof by −2.07% and −2.98% at 12 cores,
and −2.54% and −2.53% at 24 cores. Each pair compares the same
blocks. The study measures this host and workload. It cannot resolve
small differences reliably across machines or workloads.

See [the eight passes](rcs-uniform-scale-passes.csv), [24-core
calls](rcs-uniform-scale-times.csv) and [run metadata](rcs-uniform-scale-runs.csv).

## Verification with the key in memory

These are milliseconds for the public block verification call, including
construction of its statement. Key setup, file reads and JSON decoding are
outside the interval. The local verification timer during proving reuses
the statement and runs immediately after proof construction.

| Cores | Base mean | Uniform mean | Mean change | Base median | Uniform median |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 193.87 | 213.71 | +10.23% | 196.90 | 212.11 |
| 12 | 169.18 | 189.45 | +11.98% | 172.29 | 188.62 |

Each layout used two processes per placement. Each process verified all 15
proofs once for warm-up, then six more times. The second process reversed
block order. We timed 180 verifications per cell, and all 840 calls,
including warm-ups, passed. See [calls](rcs-uniform-verify-calls.csv),
[processes](rcs-uniform-verify-runs.csv) and [summary](rcs-uniform-verify-summary.csv).

## Measured mainnet costs at 12 cores

Times are seconds per measured pass. Each layout ran twice, in the order
baseline, uniform, uniform, baseline. The last column counts faster
uniform proofs per phase in the first two and last two runs. Each pair
uses the same block and worker counts. Time to proof includes witness,
packing and proving. It sums those three intervals. The separate core-scaling
benchmark includes statement setup in its direct time-to-proof measurement.
The complete call here adds statement setup, local
verification and cleanup.

| Interval | Baseline | Uniform | Change | Faster pairs |
| --- | ---: | ---: | ---: | ---: |
| Witness | 11.474 | 11.327 | −1.28% | 18/30 |
| Packing | 2.551 | 2.337 | −8.38% | 30/30 |
| Prover | 94.105 | 91.735 | −2.52% | 20/30 |
| Time to proof | 108.130 | 105.400 | −2.52% | 23/30 |
| Local verification | 2.435 | 2.739 | +12.48% | 0/30 |
| Complete call | 110.567 | 108.141 | −2.19% | 22/30 |

The following are nested prover timers. Some overlap.

| Interval | Baseline | Uniform | Change | Faster pairs |
| --- | ---: | ---: | ---: | ---: |
| Commitment | 20.222 | 19.011 | −5.99% | 23/30 |
| Mul256 reduction | 21.063 | 20.935 | −0.61% | 19/30 |
| Common quadratic layer | 22.845 | 22.361 | −2.12% | 21/30 |
| Product preparation | 3.569 | 3.809 | +6.73% | 11/30 |
| RS64 projection | 3.140 | 3.010 | −4.11% | 30/30 |
| RS64 normalization | 1.653 | 1.544 | −6.58% | 29/30 |
| Universal contraction | 2.225 | 2.277 | +2.33% | 8/30 |
| Initial tiling | 5.579 | 5.521 | −1.04% | 12/30 |
| PCS opening | 17.845 | 17.390 | −2.55% | 13/30 |

Peak resident memory over the two runs was 34.95 and
33.59 GiB respectively. Key setup averaged 36.80 and
39.78 seconds. It was outside each block timer.
See [the raw timings](rcs-uniform-times.csv),
[block means and gas rates](rcs-uniform-blocks.csv)
and [run metadata](rcs-uniform-runs.csv). A negative time change means the uniform layout runs faster. A positive
throughput change means that it processes more gas per second. The
leave-one-out range repeats the elapsed-time comparison 15 times, omitting
each block in turn. It measures sensitivity to the sample.

## Dynamic work

The [nine witness output arrays](rcs-uniform-images.csv) were compared
word for word between serial and parallel execution within each layout.
These are logical lengths summed across inputs. They include constraint
and permutation images as well as committed witness words. Peak memory
also depends on their lifetimes, prover allocations and allocator behavior.

| Input group | Inputs | Gas | Base bytes | Uniform bytes | Change |
| --- | ---: | ---: | ---: | ---: | ---: |
| Mainnet | 15 | 445,399,117 | 90,139,520,976 | 86,565,134,936 | −3.97% |
| Osaka | 5 | 401,810 | 34,092,112 | 33,892,936 | −0.58% |
| Stress | 12 | 13,356,419 | 8,618,187,280 | 7,427,938,064 | −13.81% |

The [20 captures per layout](rcs-uniform-counts.csv) include five Osaka
vectors. Only the 15 mainnet blocks contribute to the following totals. The
maximum instance count required fewer address bits on 5 blocks.
The committed word address got shorter on 2. The packed word
count and the change in tile count match the predictions from the
[original offset counts](rcs-align-calls.csv) on all 15 inputs.

| Per-pass sum | Baseline | Uniform | Change |
| --- | ---: | ---: | ---: |
| Rows | 90,766,920 | 90,766,920 | +0.00% |
| Active components summed over blocks | 5,557 | 10,341 | +86.09% |
| Boolean targets | 91,170,500,721 | 84,434,684,209 | −7.39% |
| Groups of up to 64 targets | 1,466,260,505 | 1,355,148,872 | −7.58% |
| Witness bits | 214,880,849,468 | 208,038,151,684 | −3.18% |
| Packed words before global padding | 3,391,060,548 | 3,277,597,192 | −3.35% |
| Tiles | 79,549 | 132,791 | +66.93% |
| Send and receive slots | 405,848,451 | 405,848,451 | +0.00% |
| Sent bits | 124,541,791,443 | 124,541,791,443 | +0.00% |
| Raw proof bytes | 6,128,767 | 6,167,743 | +0.64% |
| Complete proof JSON bytes | 20,357,003 | 25,876,702 | +27.11% |

Raw proof bytes exclude counts and the tile header. Complete JSON
includes them as well as hexadecimal encoding. The latter is a file
size specific to this serializer.

The [word and lane counts](rcs-uniform-lanes.csv) explain why smaller
witnesses can coincide with larger proofs. Each block has fewer live words.
On blocks 26,235,168 and 25,229,957 the enclosing power of two also
falls. That halves the number of words in each lane. The count stored
in the proof rises from 33 to 63 on both blocks. The two raw proofs
grow by 39,808 and 40,864 bytes respectively. The other 13 shrink by
41,696 bytes combined. The net change is +38,976 bytes. The lane count
alone does not determine the exact byte length.

Saved JSON files grow by 5,519,699 bytes. The tile lists account for
5,421,403 of those bytes. The count arrays add 20,344, and hexadecimal
proof strings add 77,952. Re-encoding each file reproduced it byte for byte.

## Fixed linear-layer costs

The [compiled counts](rcs-uniform-compiled.csv) come from both
keys. The [matrix dimensions](rcs-uniform-linear.csv) also include the
tensor before compilation. Compiled nonzeros count copies, weighted
operations and the row count times the column count of each packed
group. Products exclude opening table setup.
V-SPARK operation counts include each shared dictionary definition once.
The total can shrink even while more tensor windows use those definitions.
At 16 bytes per field element, the additional 1,283,623 output columns
add 20,537,968 bytes to a dense transpose output.

| Metric | Baseline | Uniform | Change |
| --- | ---: | ---: | ---: |
| Components | 1,038 | 1,533 | +47.69% |
| Component index bits | 11 | 11 | +0.00% |
| Tensor index bits | 50 | 50 | +0.00% |
| Tensor entries before compilation | 68,807,972 | 73,836,032 | +7.31% |
| Affine entries | 1,973,521 | 2,217,637 | +12.37% |
| Boolean targets for one of each component | 5,129,399 | 5,745,430 | +12.01% |
| Witness bits for one of each component | 10,919,724 | 12,318,428 | +12.81% |
| V-SPARK operations | 703,274 | 702,594 | −0.10% |
| Dictionary bytes | 10,606,160 | 10,661,688 | +0.52% |
| Description bytes | 14,768,936 | 15,404,976 | +4.31% |
| Product rows | 264,938 | 264,938 | +0.00% |
| Product columns | 10,549,800 | 11,833,423 | +12.17% |
| Compiled nonzeros | 68,812,198 | 73,840,258 | +7.31% |
| Copies | 52,439,703 | 55,457,403 | +5.75% |
| Weighted operations | 343,684 | 351,984 | +2.42% |
| Packed groups | 272,081 | 308,900 | +13.53% |
| Columns in packed groups | 10,756,140 | 11,921,360 | +10.83% |
| Rows in packed groups | 422,432 | 480,760 | +13.81% |
| Ordinary opening products | 762,356 | 771,629 | +1.22% |
| Ordinary terms | 3,508,479 | 3,780,990 | +7.77% |
| Fresh opening products | 928,905 | 937,739 | +0.95% |
| Fresh terms | 5,053,974 | 5,326,485 | +5.39% |

A separate diagnostic timed the same compiled operations using
deterministic dense inputs. These are milliseconds per call on one or
twelve physical cores. Each layout had two runs per placement, reversing
order the second time. Each run skipped one warm-up and measured six
trials on one core or eight on twelve. The reported values are medians
of [all measured trials](rcs-uniform-linear-times.csv). The opening rows
use prepared inputs. The fresh expression also excludes the generation
of fresh weights. The worker count specifies the placement. The forward
and expression routines here are serial. The probe was
local and is unpublished. These intervals do not sum to a verifier or
block time.

| Operation | 1 base | 1 uniform | Change | 12 base | 12 uniform | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Ordinary opening | 59.85 | 61.35 | +2.50% | 65.78 | 61.44 | −6.60% |
| Fresh expression, prepared inputs | 74.87 | 76.38 | +2.02% | 76.16 | 80.10 | +5.17% |
| Forward | 105.70 | 111.76 | +5.73% | 106.36 | 112.74 | +6.00% |
| Transpose | 118.92 | 128.21 | +7.81% | 26.93 | 29.01 | +7.73% |
| Forward with equality weights | 169.15 | 179.31 | +6.01% | 169.15 | 178.99 | +5.82% |
| Transpose with equality weights | 198.79 | 218.24 | +9.78% | 39.55 | 40.73 | +2.99% |

See the [median table](rcs-uniform-linear-medians.csv).

## Concentrated and dispersed offsets

Each entry is the median time to proof in milliseconds over six
measurements after warm-up. Two separate processes per layout ran a
warm-up then three trials each. The 12 inputs cover empty and tiny
blocks, every offset for PUSH30, individual widths, a mix of all widths,
PUSH0 and fetch. These synthetic inputs are separate from the mainnet
throughput. The two PUSH30 cases both contain 163,840 successful reads.
One sends all to one group. The other puts 10,240 in each of the 16.
Both counts are multiples of 128. The programs also change the distribution
of opcode fetches. This pair tests a difference in concentration without
a partial PUSH30 batch.

The ten large synthetic cases each run 16 transactions with 20 loop
iterations per transaction. Each iteration executes 512 PUSH and POP
pairs plus 512 JUMPDESTs, 768 PUSH0 and POP pairs, or 3,072 JUMPDESTs.
The mixed case rotates through widths 1 to 32. The concentrated PUSH30
case puts JUMPDESTs at the end of the loop body. The dispersed case puts
one after each POP. The stress fixture generator is local and unpublished.
The [input manifest](rcs-uniform-images.csv) gives the parent, child and
SHA-256 digests of the RLP and witness JSON for each case.

| Case | Gas | Base tiles | Uniform tiles | Base ms | Uniform ms | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| empty | 0 | 324 | 343 | 101.47 | 109.25 | +7.66% |
| tiny | 21,379 | 731 | 753 | 140.41 | 149.60 | +6.54% |
| same30 | 1,333,504 | 994 | 1,151 | 995.47 | 862.65 | −13.34% |
| spread30 | 1,333,504 | 994 | 1,355 | 991.58 | 872.01 | −12.06% |
| push1 | 1,333,504 | 996 | 1,213 | 882.47 | 787.86 | −10.72% |
| push2 | 1,333,504 | 1,008 | 1,335 | 896.27 | 818.83 | −8.64% |
| push4 | 1,333,504 | 978 | 1,309 | 897.91 | 833.99 | −7.12% |
| push20 | 1,333,504 | 1,006 | 1,299 | 965.51 | 865.70 | −10.34% |
| push32 | 1,333,504 | 1,051 | 1,378 | 991.91 | 887.39 | −10.54% |
| mixed | 1,333,504 | 1,244 | 1,711 | 926.06 | 847.93 | −8.44% |
| zero | 1,333,504 | 1,008 | 1,247 | 795.09 | 763.11 | −4.02% |
| fetch | 1,333,504 | 962 | 1,201 | 1163.62 | 1020.68 | −12.28% |

See [the input counts](rcs-uniform-stress-counts.csv),
[all timings](rcs-uniform-stress-times.csv) and
[per-stage medians](rcs-uniform-stress-summary.csv).

## Reading the data

The two layout codes apply to every CSV. For the proof timers, trial 0
is the warm-up. Time values ending in `_ms` are milliseconds. Rates
divide the gas processed by elapsed time. Only the 15 mainnet cases
with a `z` prefix contribute to throughput, and input order matches the
[shared workload](prover-witness-workload.csv) by identifier.
The base and uniform columns give the two measurements in that order.
In the phase summary, rates for individual phases divide gas by that
phase alone. Only the `to_proof` row is witness-to-proof throughput.
The `pipeline` row includes local verification and cleanup.

## Checks

Each layout used a separately generated key. At 12 cores each layout completed 80
proof calls on the 20 standard inputs and 96 on the stress inputs.
An additional 15 inputs covering CLZ, size boundaries and a nested revert
passed 30 uniform proof calls. Those checks do not contribute to the rates.
All proofs were checked against the expected parent and block hashes.
Repeated proofs within each layout had identical bytes. The layouts
produce different proofs. Per-family and unaffected component counts,
gas, rows and channel slot counts matched across layouts.

The PUSH width and offset test ran 1,024 combinations. It also checked that
changing the crossing byte of a PUSH2 read invalidated the expected
result. Each layout's release tests and serial witness comparisons ran
before measuring proofs. The 32 inputs checked for the uniform layout
cover all 20 regular cases and all 12 stress cases.

Use the native build and allocation settings from the
[host comparison](prover-wg0.md) for both layouts. Select physical
cores 0–11 or 0–23, match the Rayon pool to that count, select 12
witness workers, and use
fresh scratch without retaining images. Each mainnet process ran its
20 inputs twice with the first pass as warm-up. File reads, decoding,
key setup, serialization and reference comparisons are outside the
complete call.

| Check | Published source |
| --- | --- |
| Shared host on the baseline branch | [examples/evm_block/src/transactions.rs:139-236](https://github.com/morgana-gpt/zoltraak/blob/2df656d8418f8b0b15bcbc209e37aae0ef7db9d5/examples/evm_block/src/transactions.rs#L139-L236) |
| Route opcode fetch | [component-libraries/evm/src/transaction/engine.rs:235-240](https://github.com/morgana-gpt/zoltraak/blob/aa4da0dbeba62b9a45f698c60d270a2926f2572d/component-libraries/evm/src/transaction/engine.rs#L235-L240) |
| Route PUSH1–32 | [component-libraries/evm/src/opcodes/mod.rs:253-259](https://github.com/morgana-gpt/zoltraak/blob/aa4da0dbeba62b9a45f698c60d270a2926f2572d/component-libraries/evm/src/opcodes/mod.rs#L253-L259) |
| Common offset rule for fetch and all immediates | [component-libraries/evm/src/code.rs:499-525](https://github.com/morgana-gpt/zoltraak/blob/aa4da0dbeba62b9a45f698c60d270a2926f2572d/component-libraries/evm/src/code.rs#L499-L525) |
| Fix high bits and select within each group | [component-libraries/evm/src/bytes/read.rs:54-85](https://github.com/morgana-gpt/zoltraak/blob/aa4da0dbeba62b9a45f698c60d270a2926f2572d/component-libraries/evm/src/bytes/read.rs#L54-L85) |
| Check every fetch branch against the chosen bits | [component-libraries/evm/tests/osaka.rs:73-101](https://github.com/morgana-gpt/zoltraak/blob/aa4da0dbeba62b9a45f698c60d270a2926f2572d/component-libraries/evm/tests/osaka.rs#L73-L101) |
| Exercise 32 widths at 32 offsets and a changed byte | [examples/evm_block/tests/block.rs:559-607](https://github.com/morgana-gpt/zoltraak/blob/aa4da0dbeba62b9a45f698c60d270a2926f2572d/examples/evm_block/tests/block.rs#L559-L607) |
| Separate the three timed phases and local verification | [examples/evm_block/src/lib.rs:279-326](https://github.com/morgana-gpt/zoltraak/blob/aa4da0dbeba62b9a45f698c60d270a2926f2572d/examples/evm_block/src/lib.rs#L279-L326) |
| Verify saved block proofs | [examples/evm_block/examples/verify_cost.rs:52-72](https://github.com/morgana-gpt/zoltraak/blob/aa4da0dbeba62b9a45f698c60d270a2926f2572d/examples/evm_block/examples/verify_cost.rs#L52-L72) |
| Compare all nine output arrays | [examples/evm_block/examples/witness_cost.rs:28-58](https://github.com/morgana-gpt/zoltraak/blob/aa4da0dbeba62b9a45f698c60d270a2926f2572d/examples/evm_block/examples/witness_cost.rs#L28-L58) |
| Count shared V-SPARK definitions | [src/verifier/stats.rs:63-114](https://github.com/morgana-gpt/zoltraak/blob/aa4da0dbeba62b9a45f698c60d270a2926f2572d/src/verifier/stats.rs#L63-L114) |
| Choose the enclosing word table | [src/verifier/prover/pack.rs:289-298](https://github.com/morgana-gpt/zoltraak/blob/aa4da0dbeba62b9a45f698c60d270a2926f2572d/src/verifier/prover/pack.rs#L289-L298) |
| Round the stack to lanes and write the lane count | [src/verifier/prover/mod.rs:224-234](https://github.com/morgana-gpt/zoltraak/blob/aa4da0dbeba62b9a45f698c60d270a2926f2572d/src/verifier/prover/mod.rs#L224-L234) |
| Rebuild the statement for a saved proof | [examples/evm_block/src/lib.rs:226-229](https://github.com/morgana-gpt/zoltraak/blob/aa4da0dbeba62b9a45f698c60d270a2926f2572d/examples/evm_block/src/lib.rs#L226-L229) |
| Measure the compiled matrix | [src/verifier/vspark/products.rs:34-61](https://github.com/morgana-gpt/zoltraak/blob/aa4da0dbeba62b9a45f698c60d270a2926f2572d/src/verifier/vspark/products.rs#L34-L61) |
