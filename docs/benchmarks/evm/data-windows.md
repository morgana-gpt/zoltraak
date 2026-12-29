# Data loads and copies on 12 cores

[Matched signed blocks](data-windows.csv) · [Controls](data-window-controls.csv) ·
[Mainnet blocks](data-window-mainnet.csv) · [Area estimates](data-window-area.csv) ·
[Run the workloads](README.md#matched-data-loads-and-copies)

The [15 mainnet blocks](inputs.csv) used 445,399,117 gas in total.
Time from witness generation through proof completion fell by **1.11%**,
from 95.18 to 94.12 s. Throughput rose from **4.680 to 4.732 MGas/s**.
Thirteen blocks ran faster. The other two took 0.25% and 0.66% longer.
Verification took more time on all 15 blocks, averaging 168.9 → 174.4 ms.
The average proof payload changed from 404,112 to 403,994 bytes.

The time saving was 0.93% when the baseline ran first and 1.29% when
the candidate ran first. Leaving out any one block gives a saving between
0.97% and 1.20%. Prover time fell from 81.99 to 81.03 s. Witness time
fell from 11.15 to 11.05 s. These results describe this sample on one host.

The timings below compare the [baseline](https://github.com/morgana-gpt/zoltraak/commit/cdf15e63bead1bc3b4ad85cd68d6d9f03b33d01f)
and the [measured revision](https://github.com/morgana-gpt/zoltraak/commit/93eb8066991ec668119ca376a4aef696e9a81445).
[Later changes](#circuit-area-after-the-timed-run) have circuit counts only.

## Change from baseline

All 108 signed calldata and returndata cases ran faster in both run
orders. Each case has equal weight, including empty copies. Time saved
compares the medians for the same input on the two builds. The last three
columns count cases. The two NOT controls are in the CSV.

| Operation | Cases | Median time saved | Faster | Faster in both orders | Smaller domain |
| --- | ---: | ---: | ---: | ---: | ---: |
| CALLDATALOAD | 30 | +29.6% | 30 | 30 | 24 |
| CALLDATACOPY | 43 | +37.9% | 43 | 43 | 35 |
| RETURNDATACOPY | 35 | +33.9% | 35 | 35 | 28 |
| MLOAD | 23 | +1.5% | 17 | 16 | 0 |
| MCOPY | 35 | +14.9% | 35 | 35 | 17 |

Even at a fixed domain size, the six CALLDATALOAD cases saved 25.5%,
the eight CALLDATACOPY cases saved 15.3% and the seven RETURNDATACOPY
cases saved 22.5% at the median. These comparisons all use the same
opcode and input on both builds. The largest slowdown among the 168
cases was 1.0% for MLOAD at offset 630 in a 12,001,577-gas block.

## Matched loads

Medians in ns per whole-block gas. Each row compares two signed blocks
of 12,001,577 gas with 1,487,872 loads in a child frame. Both execute
against prepaid memory. The MLOAD column uses the measured revision.

| CALLDATALOAD case | Baseline | Candidate | MLOAD | Gap to MLOAD |
| --- | ---: | ---: | ---: | ---: |
| Aligned, byte 352 | 494.8 | 348.0 | 278.9 | +24.8% |
| Unaligned, byte 356 | 671.8 | 414.8 | 403.0 | +2.9% |
| 31 bytes plus one zero, byte 630 | 674.3 | 422.1 | 413.2 | +2.1% |

The aligned case packed 136,062,782 words for CALLDATALOAD and 127,135,550
for MLOAD. Only the first exceeded 134,217,728 words. The commitment
domain doubles at this boundary. With 196,608 loads and 1,615,981 gas,
both fit in the same domain and the gap was 4.1%.

The two operations read the same byte offset. CALLDATALOAD guarantees
zeroes past the logical input end. MLOAD reads a complete memory word.
A zero word after the input cannot remove bytes already present between
the logical end and the next word boundary.

## Matched copies

Candidate medians in ns per whole-block gas. Each block executes 196,608
copies with prepaid memory and disjoint source and destination ranges.
The source starts at byte 352 plus its lane. The destination starts at
the indicated lane. Each block calls the identity precompile once to set
up returndata. The three blocks in a row use the same amount of gas.

| Bytes | Source lane | Destination lane | Gas | CALLDATACOPY | RETURNDATACOPY | MCOPY |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 0 | 0 | 2,992,429 | 338.9 | 339.7 | 325.9 |
| 32 | 2 | 1 | 2,992,429 | 478.1 | 500.4 | 460.7 |
| 35 | 31 | 30 | 3,582,253 | 607.6 | 616.5 | 511.6 |
| 64 | 2 | 1 | 3,582,253 | 609.7 | 610.4 | 511.2 |
| 128 | 2 | 1 | 4,761,901 | 569.7 | 572.6 | 547.1 |
| 256 | 2 | 1 | 7,121,197 | 478.7 | 479.5 | 464.8 |

At 35 and 64 bytes in this table, the two data copies pack 69.77 and 69.57
million words, while MCOPY packs 66.03 million. This puts them on opposite
sides of the 67,108,864-word boundary. With the same 64-byte copy repeated
in blocks of 11,998,071 gas, all three fit in the same domain.
The rates were 486.5, 484.5 and 461.6 ns/gas respectively.

### Effect of packing on the comparison

Each cell gives the number of matched cases and the median time gap to
MLOAD or MCOPY on the measured revision. Positive means the data operation
took longer. The table excludes zero-length copies and cases without a
matched reference. Each case gets equal weight regardless of gas.

| Operation | Same domain | Larger domain | Smaller domain | Largest gap in the same domain |
| --- | ---: | ---: | ---: | ---: |
| CALLDATALOAD | 20 at +3.0% | 1 at +24.8% | 2 at -19.1% | +9.5% (`tail-cd-640`) |
| CALLDATACOPY | 32 at +3.8% | 2 at +19.0% | — | +8.4% (`cc-2-131`) |
| RETURNDATACOPY | 32 at +3.3% | 2 at +20.0% | — | +9.0% (`rt-64-11`) |

## Controls and fixed costs

These 12 signed workloads use the original transaction loops and input
distribution. Each rate is a median in ns per whole-block gas. Positive
savings mean less time. The matched cases above isolate alignment and
length more closely than these controls.

| Control | Gas | Baseline | Candidate | Time saved |
| --- | ---: | ---: | ---: | ---: |
| `caller-pop` | 11,998,800 | 433.7 | 442.7 | -2.1% |
| `call-empty` | 11,988,120 | 211.3 | 211.8 | -0.2% |
| `callcode-empty` | 11,988,120 | 208.8 | 209.0 | -0.1% |
| `transfer-type2` | 11,991,000 | 371.9 | 371.7 | +0.1% |
| `delegatecall-empty` | 11,997,000 | 203.7 | 202.6 | +0.5% |
| `sload` | 12,054,000 | 104.6 | 103.5 | +1.0% |
| `push1-pop` | 11,998,200 | 297.2 | 292.3 | +1.6% |
| `staticcall-empty` | 11,997,000 | 205.7 | 201.8 | +1.9% |
| `mload` | 11,997,360 | 390.6 | 379.8 | +2.8% |
| `returndatasize-pop` | 11,998,800 | 435.7 | 405.7 | +6.9% |
| `calldataload` | 11,999,040 | 544.0 | 441.9 | +18.8% |
| `calldatacopy` | 11,993,040 | 545.8 | 425.0 | +22.1% |

9 of the 12 controls ran faster. The largest slowdown was 2.1%
for `caller-pop`. The controls for CALLDATALOAD and MLOAD use different
address distributions. Of the 1,167,720 calldata loads, 84.40% crossed
a word boundary, 181,642 read one live byte and 524 started at the end.
Of the 1,182,660 MLOADs, 91.56% were aligned. The matched cases above
hold offsets fixed. The two control loops are defined in
[examples/evm_block/examples/opcode_cases.rs:216–248](https://github.com/morgana-gpt/zoltraak/blob/93eb8066991ec668119ca376a4aef696e9a81445/examples/evm_block/examples/opcode_cases.rs#L216-L248).

No mainnet block changed commitment domain. Across those 15 blocks,
Boolean targets fell by 0.59% and packed words by 0.73%. The static
description grew from 1,185 to 1,401 circuit paths and from 15.72 to
16.91 MB of V-SPARK tables. Each proof still uses the block verification
key even when most of these paths are idle.

## Worst successful copy by circuit size

These are Boolean targets per opcode gas. Counts include the opcode and
its workers. They exclude instruction fetch, operand pushes, loop control
and frame setup. CALLDATACOPY uses a nested frame with input in parent RAM.
Wall time also depends on packing and thread scheduling.

| Operation | Baseline peak | Candidate peak | Candidate targets at 32 bytes, worst alignment | At 64 bytes |
| --- | ---: | ---: | ---: | ---: |
| CALLDATACOPY | 2,624.17 | 1,433.89 | 7,244 | 12,905 |
| RETURNDATACOPY | 2,602.67 | 1,429.33 | 7,203 | 12,864 |
| MCOPY | 2,503.00 | 1,345.89 | 6,989 | 12,113 |

We enumerated all 32 × 32 lane pairs and all possible live calldata
prefixes for each length through 64 bytes. The baseline reaches its peak at
3 bytes with lanes 31 and 30 and 32 bytes with lanes 2 and 1. The candidate reaches
its peak at 35 bytes with lanes 31 and 30, and at 64 bytes with lanes 2
and 1. Those two copies each cost 9 gas with prepaid memory. A zero-length
copy costs 3 gas and calls no worker.

To bound longer copies, let g = ceil(length / 32). Each step handles a
partial destination word, one whole word or four whole words. Count H
for setup and completion, F for the most expensive partial word and W
for the maximum per whole word across both batch sizes.

| Operation | Baseline H, F, W | Candidate H, F, W |
| --- | ---: | ---: |
| CALLDATACOPY | 2543, 6979, 4422 | 2086, 4158, 3401 |
| RETURNDATACOPY | 2657, 6817, 4260 | 2045, 4158, 3113 |
| MCOPY | 2718, 6407, 3467 | 2309, 3711, 2984 |

With a partial word, there are at most two such words and at most g − 1
whole words. With only whole words, 2F ≥ W gives the same upper bound.
Thus the ratio is at most (H + 2F + (g − 1)W) / (3 + 3g). For each row it
decreases for g ≥ 3 and starts below the reported peak. Expanding by 1–4
words adds 358 targets for at least 3 gas. Larger expansions add 2,086
targets for at least 15 gas. Both marginal rates are below every peak.

## Circuit area after the timed run

The [follow-up revision](https://github.com/morgana-gpt/zoltraak/commit/9a37fbed6a817a374c7f65e3c98c30f51f9e2041) has **no new block timings**.
The [area estimates](data-window-area.csv) apply the new path widths to
the same calls as the timed revision. For the area command and column
definitions see [component-libraries/evm/README.md:84–108](https://github.com/morgana-gpt/zoltraak/blob/9a37fbed6a817a374c7f65e3c98c30f51f9e2041/component-libraries/evm/README.md#L84-L108). Each frame word is 64 bits.

| Case | Gas | Boolean bits per op | Frame words per op | Measured packed words | Projected packed words |
| --- | ---: | ---: | ---: | ---: | ---: |
| Aligned CALLDATALOAD | 12,001,577 | 1,499 → 1,322 | 44 → 33 | 136,062,782 | 119,696,137 |
| Aligned MLOAD | 12,001,577 | 1,272 → 1,126 | 38 → 27 | 127,135,550 | 110,768,905 |
| Unaligned CALLDATALOAD | 12,001,577 | 3,150 → 2,973 | 75 → 64 | 182,186,814 | 165,820,169 |
| Unaligned MLOAD | 12,001,577 | 2,899 → 2,753 | 69 → 58 | 173,259,582 | 156,892,937 |
| 35 or 64 B CALLDATACOPY | 3,582,253 | 12,905 → 12,058 | 289 → 269 | 69,769,151 | 65,836,923 |
| 35 or 64 B RETURNDATACOPY | 3,582,253 | 12,864 → 12,016 | 288 → 264 | 69,572,543 | 64,853,883 |
| 35 or 64 B MCOPY | 3,582,253 | 12,113 → 11,822 | 270 → 258 | 66,033,599 | 63,674,235 |

The projection puts 89 of the 91 nonempty pairs in matching domains.
That includes all five cases where the measured data operation needed
a larger domain than its memory reference.
In the two remaining pairs at 1,615,981 gas, CALLDATALOAD has the larger
domain at offset 640 (21 live bytes). MLOAD has the larger domain at
offset 661 (no live calldata).
A change in block size or input mix can move a case across the cutoff.

The changes address several costs that occur on a single load or copy.

* MLOAD and CALLDATALOAD update the same stack slot in one access. Across
  all 36 successful load paths, this alone saves 145 Boolean targets, 464
  witness bits and two 360-bit permutation tuples per load.
  See [component-libraries/evm/src/memory.rs:100–127](https://github.com/morgana-gpt/zoltraak/blob/9a37fbed6a817a374c7f65e3c98c30f51f9e2041/component-libraries/evm/src/memory.rs#L100-L127).
* A successful memory range check constrains the discarded bits directly.
  Even a full-width offset is legal for an empty range.
  See [component-libraries/evm/src/opcodes/gas.rs:163–201](https://github.com/morgana-gpt/zoltraak/blob/9a37fbed6a817a374c7f65e3c98c30f51f9e2041/component-libraries/evm/src/opcodes/gas.rs#L163-L201).
* A successful expansion implies a nonempty range. Reusing this fact
  removes 12 impossible paths. For MCOPY, the checked larger offset
  lets the circuit test equality on the low 26 bits of both addresses.
  See [component-libraries/evm/src/bytes/copy.rs:22–55](https://github.com/morgana-gpt/zoltraak/blob/9a37fbed6a817a374c7f65e3c98c30f51f9e2041/component-libraries/evm/src/bytes/copy.rs#L22-L55).
* The write mask suffices for a fully backed fragment. A short source
  still needs a mask to zero missing bytes. For a partial word whose
  first byte is in lanes 16–31, the shift can discard 16 bytes early
  if the masked prefix fits in the requested width.
  See [component-libraries/evm/src/bytes/copy.rs:248–279](https://github.com/morgana-gpt/zoltraak/blob/9a37fbed6a817a374c7f65e3c98c30f51f9e2041/component-libraries/evm/src/bytes/copy.rs#L248-L279) and
  [component-libraries/evm/src/bytes/read.rs:118–152](https://github.com/morgana-gpt/zoltraak/blob/9a37fbed6a817a374c7f65e3c98c30f51f9e2041/component-libraries/evm/src/bytes/read.rs#L118-L152).

We compared all 1,384 paths with their counterparts in the timed
revision, including both sides of each new fragment choice. 478 used
fewer Boolean bits, witness bits or frame words. None grew on any of
these measures. The Osaka block now omits the generic
return worker because it always reads child memory. V-SPARK tables occupy
16.56 MB. In a separate, local test runner both witness passes
covered 188 non-entry paths over 1,093,305 cases. All 2,293,384 generated
rows met their local constraints. Full-block proofs used the earlier
revision.

For the 15 mainnet blocks this projects to a further 0.365–0.367%
reduction in packed words with no change of domain. The load changes
remove 1,165,448 tuples (419,561,280 bits across both sides of the permutation).
Across the 168 signed cases, packed words fall by 5.90% in aggregate
and 22 cases drop at least one domain level. These counts do not
predict an equivalent change in runtime.

### Worst loads and copies after the follow-up

For loads, we enumerated all 32 source lanes. Calldata tests included every
live prefix from zero to 32 bytes. Each entry is the maximum per successful
load, including the opcode and its workers, with memory already paid for.
The first row uses the parent's RAM and the second uses the signed
transaction's ROM.

| Operation | Boolean targets (baseline → timed → follow-up) | Frame words (baseline → timed → follow-up) |
| --- | ---: | ---: |
| CALLDATALOAD, nested | 4,463 → 3,438 → 3,261 | 163 → 80 → 68 |
| CALLDATALOAD, root | 3,951 → 2,845 → 2,700 | 128 → 72 → 61 |
| MLOAD | 3,274 → 2,899 → 2,753 | 74 → 69 → 58 |

For copies, we used the same charging model as above.
We checked every length through 96 bytes where needed. The longer-copy
bound is below each peak from g = 4 onwards.

| Operation | Peak targets per gas | Bytes | Live bytes | Source lane | Destination lane | H, F, W |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| CALLDATACOPY | 1,372.56 | 36 | 35 | 31 | 30 | 1987, 4095, 3369 |
| RETURNDATACOPY | 1,335.11 | 35 | 35 | 31 | 30 | 1945, 3800, 3081 |
| MCOPY | 1,313.56 | 35 | 35 | 31 | 30 | 2018, 3711, 2984 |

The estimates use the opcode and worker paths from the signed inputs.
When an old path splits and the source length is unknown, the minimum
and maximum columns use the cheaper and more expensive choices respectively.
The area CSV includes allocated padding. The timing CSV for the signed cases
reports live widths from the verification key. For example, the completion worker occupies
two frame words and uses 104 of those 128 witness bits. Both measurements
round to two words for packing. Tuple counts and tuple bits sum both sides
of the permutation. Columns ending in `_per_op` cover the opcode and its
workers. Columns ending in `_saved` cover the whole block.

## How to read the CSV files

* The baseline tree matches the merge into master. Generate inputs with
  the measured revision and reuse the same signed blocks for both builds.
  The case definitions are in
  [examples/evm_block/examples/support/data_windows.rs:31–165](https://github.com/morgana-gpt/zoltraak/blob/93eb8066991ec668119ca376a4aef696e9a81445/examples/evm_block/examples/support/data_windows.rs#L31-L165).
* Both builds used the locked release profile with timings enabled and
  native CPU instructions on one AMD EPYC 7443P. Twelve witness workers
  shared twelve physical cores with the prover, one thread per core.
  For each group we ran the baseline then the candidate, reversed the
  inputs, and ran the candidate then the baseline. Each process built its
  key once, warmed up each block once, then timed two passes with fresh
  buffers. All 2,340 proofs verified. Within each revision, each block's
  proof matched its first one byte for byte. The comparison is in
  [examples/evm_block/examples/prove_cost.rs:178–207](https://github.com/morgana-gpt/zoltraak/blob/93eb8066991ec668119ca376a4aef696e9a81445/examples/evm_block/examples/prove_cost.rs#L178-L207).
  The memory guard stopped one reverse pass on the mainnet inputs.
  We excluded it, freed temporary build space and repeated the whole
  pass with the same settings.
* The 168 matched cases and 12 controls use medians of four timed runs per
  revision. The controls come from the default signed workloads and
  `--transfers`. All cases include system calls and transaction setup.
  The 15 mainnet rows use the arithmetic mean of four runs per block.
  Divide total gas by the sum of those means for sustained throughput.
* The timer in
  [examples/evm_block/src/lib.rs:279–330](https://github.com/morgana-gpt/zoltraak/blob/93eb8066991ec668119ca376a4aef696e9a81445/examples/evm_block/src/lib.rs#L279-L330)
  includes witness generation, statement setup, packing and proving.
  Input decoding, key construction, serialization and verification are
  outside it. Prover-only columns start after packing. Proof bytes exclude
  invocation counts, the packing header and JSON encoding.
* All ns/gas rates divide by header gas used. Divide 1,000 by ns/gas
  to get MGas/s. The µs/event columns divide the same elapsed time by
  the event count, including the cost of loop control and operand pushes.
  `vs_reference_pct` compares candidate time per event with its matched
  candidate MLOAD or MCOPY. Positive gaps mean slower. Positive
  `time_saved_pct` means faster than baseline. Each `range_pct` is
  100 × (longest − shortest) / median over the four timed runs. For the
  run-order check we compare the two timed samples per build in each
  direction using their mean.
* Per-operation counts sum the opcode and its workers, using the key's
  live widths and the signed workload's path choices. The varying offset
  cases average a 512-event cycle. Controls and mainnet rows give
  whole-block counts. Packed words come from the proof layout in
  [src/verifier/prover/pack.rs:289–298](https://github.com/morgana-gpt/zoltraak/blob/93eb8066991ec668119ca376a4aef696e9a81445/src/verifier/prover/pack.rs#L289-L298).
  `domain_log2_words` gives the exponent of the enclosing power of two.
