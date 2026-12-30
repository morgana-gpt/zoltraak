# Signed opcode workloads on 12 cores

[Paired results](opcode-blocks.csv) · [Fixed-gas shift experiment](shift-sweep.csv) ·
[Mainnet throughput](opcode-results.md) · [Reproduce a workload](README.md#signed-opcode-benchmarks)

Of 90 standard blocks at about 12 MGas, **89 ran faster on average**
and **88 improved in both run orders**. Median time fell by 10.5%.
For the 60 that kept the same witness table capacity, the median saving
was 8.0%. SSTORE took 0.74% longer in the first comparison.

All rates below are **ns per gas used by the whole signed block**. They
include witness generation, statement setup, packing and proving. The
named opcode runs alongside transaction processing, helpers and loop
control. A row measures the cost of that workload. It cannot assign the
entire duration to one EVM instruction. Lower rates are faster.

## Results by workload

| Group | Cases | Faster | Faster in both orders | Median time saved | Same capacity | Median at same capacity |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Standard blocks | 90 | 89 | 88 | +10.5% | 60 | +8.0% |
| Memory growth | 8 | 8 | 8 | +2.2% | 7 | +1.8% |
| Plain payments | 3 | 3 | 2 | +0.5% | 3 | +0.5% |
| PUSH and payments | 8 | 7 | 7 | +9.8% | 8 | +9.8% |
| Dense arithmetic | 4 | 4 | 4 | +14.9% | 2 | +10.9% |
| Matched loads and copies | 168 | 133 | 120 | +1.1% | 167 | +1.1% |

Of 281 workloads, 244 ran faster on average and 229 improved in both
orders. Of the 37 slower workloads, 35 were copy cases. Each case has
equal weight in the medians. The last two columns compare only cases
whose packed witness table stayed at the same power of two.
A row with log₂ capacity 28 → 27 used a table half as large.
The live word counts are in the CSV. These deliberately repetitive blocks
have a different mix from the 15 mainnet blocks.

## Selected signed workloads

| Signed workload | Gas | Before | After | Time saved | log₂ words of capacity |
| --- | ---: | ---: | ---: | ---: | ---: |
| SWAP1 | 11,999,340 | 453.3 | 299.7 | +33.9% | 28 → 27 |
| DUP2 + POP | 11,998,200 | 386.2 | 297.5 | +23.0% | 28 → 27 |
| PUSH1 + POP | 11,998,200 | 309.6 | 278.9 | +9.9% | 27 |
| ADD | 11,999,340 | 314.3 | 281.7 | +10.4% | 27 |
| SHL | 11,999,340 | 450.8 | 309.7 | +31.3% | 28 → 27 |
| SHR | 11,999,340 | 446.6 | 309.0 | +30.8% | 28 → 27 |
| SAR | 11,999,340 | 443.6 | 307.5 | +30.7% | 28 → 27 |
| IDENTITY, 96 bytes, no output copy | 11,998,080 | 218.6 | 206.9 | +5.3% | 27 |
| IDENTITY, 96 bytes copied back | 12,004,560 | 266.1 | 216.4 | +18.7% | 27 |
| CALLDATASIZE + POP | 11,999,040 | 490.8 | 410.2 | +16.4% | 28 |
| GASPRICE + POP | 11,998,800 | 447.1 | 409.1 | +8.5% | 28 |
| BLOBBASEFEE + POP | 11,998,800 | 449.0 | 404.3 | +9.9% | 28 |
| ADDRESS + POP | 11,998,800 | 456.3 | 391.4 | +14.2% | 28 |
| CODECOPY, 64 bytes at offset 0 | 11,995,620 | 375.0 | 362.5 | +3.3% | 28 |
| CODECOPY, 64 bytes at offset 4 | 11,995,620 | 413.2 | 403.8 | +2.3% | 28 |
| RETURNDATASIZE + POP | 11,998,800 | 432.0 | 390.1 | +9.7% | 28 |
| BASEFEE + POP | 11,998,800 | 452.2 | 399.9 | +11.5% | 28 |
| MSTORE8 | 11,999,040 | 376.2 | 308.4 | +18.0% | 28 → 27 |
| NUMBER + POP | 11,998,800 | 450.6 | 404.0 | +10.3% | 28 |
| CALLER + POP | 11,998,800 | 461.2 | 394.2 | +14.5% | 28 |
| CALLVALUE + POP | 11,998,800 | 452.9 | 397.5 | +12.2% | 28 |
| MLOAD | 11,997,360 | 331.9 | 313.4 | +5.6% | 27 |
| MSTORE | 11,999,040 | 315.1 | 302.1 | +4.1% | 27 |
| JUMPDEST | 11,999,820 | 576.6 | 552.3 | +4.2% | 28 |
| Type 2 payments | 11,991,000 | 374.7 | 374.1 | +0.2% | 27 |

The nine SWAP cases saved 32.5% at the median. The 14 DUP + POP
cases saved 22.8%. Every one of those blocks moved down one power of
two. Eight of the nine PUSH + POP workloads kept the same table size.

IDENTITY sends 96 bytes in both cases. Only the second requests a copy
of the result back into caller memory. The two blocks execute different
numbers of calls to stay near 12 MGas.

### Gas normalization

A separate series holds the block at 11,991,000 gas. With one transaction,
a PUSH1 + POP loop cost 210.9 ns/gas on the measured build. Replacing
half the iterations with 285 signed payments raised that to 319.2 ns/gas.
Each payment displaces six iterations. The 120-transaction standard block
in the table above has a different transaction mix and costs 278.9 ns/gas.

## Shift cost and table capacity

Each block uses **11,999,340 gas** and 1,577,040 operations drawn from
ADD and SHL. Only the operation mix varies. Percentages in the first column
are rounded. The all-ADD and all-SHL inputs and proofs match the corresponding
standard cases within each build. These measurements come from separate runs.

| SHL share | Before | After | Time saved | Before, million words | After, million words |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 0% | 318.2 | 282.0 | +11.4% | 131.840 | 116.047 |
| 4% | 331.1 | 287.3 | +13.2% | 134.111 | 116.201 |
| 5% | 383.4 | 287.4 | +25.1% | 134.679 | 116.240 |
| 25% | 395.8 | 293.3 | +25.9% | 146.033 | 117.012 |
| 50% | 415.4 | 308.2 | +25.8% | 160.227 | 117.976 |
| 75% | 445.1 | 312.3 | +29.8% | 174.420 | 118.941 |
| 100% | 455.9 | 313.8 | +31.2% | 188.613 | 119.905 |

Moving from 4% to 5% SHL took an extra 628 ms in the baseline. The
witness grew past 134,217,728 words, so capacity doubled. Commitment
and opening accounted for 595 ms of the difference. The measured program
stayed below that threshold even at 100% SHL. Its 4% and 5% runs differed
by 0.32 ms on average.

## Matched loads and copies

| Group | Cases | Faster | Faster in both orders | Median time saved | Same capacity | Median at same capacity |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| CALLDATALOAD | 30 | 30 | 29 | +3.4% | 29 | +3.3% |
| MLOAD | 23 | 23 | 22 | +4.2% | 23 | +4.2% |
| CALLDATACOPY | 43 | 31 | 28 | +1.0% | 43 | +1.0% |
| RETURNDATACOPY | 35 | 26 | 21 | +0.6% | 35 | +0.6% |
| MCOPY | 35 | 21 | 18 | +0.4% | 35 | +0.4% |
| NOT | 2 | 2 | 2 | +8.3% | 2 | +8.3% |

Each load case below used **12,001,577 gas** for a block with 1,487,872
loads in a child frame. Byte 352 is word-aligned. Byte 356 crosses a word
boundary. The 32-byte CALLDATALOAD at byte 630 includes one zero past the
logical end of the input. Entries show the baseline and candidate rates.

| Byte offset | CALLDATALOAD | MLOAD | CALLDATALOAD capacity, log₂ | MLOAD capacity, log₂ |
| ---: | ---: | ---: | ---: | ---: |
| 352 | 293.2 → 274.5 | 278.1 → 256.9 | 27 | 27 |
| 356 | 408.3 → 389.7 | 380.8 → 378.7 | 28 | 28 |
| 630 | 437.5 → 397.4 | 382.2 → 372.0 | 28 | 28 |

Within each row below, all three blocks used the same gas, source and
destination lanes and copy count. Lane numbers count bytes from the start
of a 32-byte word. The source and destination regions are disjoint.

| Bytes | Source lane | Destination lane | Gas | CALLDATACOPY | RETURNDATACOPY | MCOPY |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 0 | 0 | 12,003,769 | 291.8 → 282.9 | 285.0 → 272.7 | 275.3 → 267.5 |
| 32 | 2 | 1 | 12,003,769 | 433.8 → 411.2 | 403.7 → 398.7 | 391.7 → 391.8 |
| 64 | 2 | 1 | 11,998,071 | 493.9 → 492.5 | 489.7 → 485.8 | 482.3 → 477.2 |
| 128 | 0 | 0 | 12,000,181 | 258.1 → 256.7 | 252.9 → 250.2 | 243.8 → 247.0 |
| 128 | 2 | 1 | 12,000,181 | 531.3 → 510.1 | 513.0 → 509.9 | 501.9 → 492.9 |

One separate set of 24 cases fixed the copy count at 196,608 and varied
length from 32 to 256 bytes at lanes 0 → 0 and 2 → 1. Mean time changed
from 1,918.5 to 1,916.7 ms. Per block, Boolean proving saved 13.8 ms and
commitment saved 5.4 ms. Grand products added 11.0 ms and opening added
4.4 ms. The smaller number of Boolean targets produced little change in
overall time for these copies.

## Repeat measurements

The [repeat CSV](opcode-rechecks.csv) keeps the first-run result and all
eight additional times per build. On 12 cores we repeated every signed
case that took longer on average, plus six signed controls. We also reran
the four smallest mainnet blocks on 4, 12 and 24 cores with one witness
worker per core. The repeats used the same build order, with one warm-up
and four timed passes per process. All 1,100 additional proofs verified.
The tables above retain the original measurements.

Five of the 37 slower signed cases were slower again on average, each
by less than 1%. Two took longer in both repeat orders. The largest initial
slowdown, aligned 32-byte MCOPY, went from 2.56% slower to 1.99% faster.
SSTORE went from 0.74% slower to 0.67% slower. Selection by first-run
results biases this subset toward slowdowns.

On mainnet, block 25,229,957 took 0.94% longer on 12 cores in the repeat.
Block 26,235,156 took 0.82% longer on 24 cores. On four cores, the same
block went from 0.43% slower to 0.56% faster.

## Method and checks

Both builds used the [same host and revisions](opcode-results.md), with 12
physical cores and 12 witness workers. The signed inputs came from one
[workload generator](https://github.com/morgana-gpt/zoltraak/commit/0446f1b71d2c336a3fbbf0465554033771ec1438).
The primary comparison ran 281 workloads and seven ADD/SHL mixtures.
The two repeated endpoints give 286 distinct signed inputs. The payment-only
control shared by two generator modes appears just once.

Every batch ran baseline forward, candidate forward, candidate in reverse
and baseline in reverse. Each process ran one warm-up and two timed passes
over the batch with fresh buffers. All 3,456 signed proofs verified, including
warm-ups. For each input the encoded proof matched within each build.
The benchmark checks the supplied parent and child hashes. We also checked
gas against the manifest.

The 15 mainnet blocks and 286 distinct signed inputs exercised 787 of
1,491 registered paths. Grouping paths by component name, 82 of 288
groups changed their Boolean or field target counts, witness widths or
tuple widths. Mainnet exercised 72 of these groups. The signed workloads
covered the other ten as well. A visit to one path counts for its group,
so this does not guarantee coverage of each alternative or fault.

* `batch` and `position` give the process group and zero-based forward order.
  `suite` selects the generator mode. `events` counts the named operations,
  pairs or payments. `selected` is the count matching the workload criterion,
  such as taken branches, aligned loads, warm storage reads or SHL operations.
* The four `ms` columns per build give two measured times in each order.
  A rate divides their mean by the execution gas after conversion to ns.
  Positive time savings mean less elapsed time. Throughput gain compares the
  reciprocal rates. Verification has its own column and sits outside this timer.
* The prover column includes commitment, opening, the five protocol phases
  and other proof work. The 256-bit product column reports the reduction to
  binary. The proof length excludes header, counts and JSON encoding.

The generator describes event counts and controls in
[examples/evm_block/examples/opcode_cases.rs:1–40](https://github.com/morgana-gpt/zoltraak/blob/0446f1b71d2c336a3fbbf0465554033771ec1438/examples/evm_block/examples/opcode_cases.rs#L1-L40).
The fixed-gas operation selection is in
[examples/evm_block/examples/opcode_cases.rs:207–214](https://github.com/morgana-gpt/zoltraak/blob/0446f1b71d2c336a3fbbf0465554033771ec1438/examples/evm_block/examples/opcode_cases.rs#L207-L214).
See [examples/evm_block/src/lib.rs:302–353](https://github.com/morgana-gpt/zoltraak/blob/0cf5ba3251804806989d3b977fd49f58bcd800d7/examples/evm_block/src/lib.rs#L302-L353)
for the timing interval and verification, and
[examples/evm_block/examples/prove_cost.rs:183–218](https://github.com/morgana-gpt/zoltraak/blob/0cf5ba3251804806989d3b977fd49f58bcd800d7/examples/evm_block/examples/prove_cost.rs#L183-L218)
for the warm-up comparison.
