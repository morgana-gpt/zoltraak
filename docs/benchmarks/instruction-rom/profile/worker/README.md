# Worker time in the first packed Boolean round

[Component profile](../README.md) · [Family summary](families.csv) · [Families by block](families-by-block.csv) · [Components](components.csv) · [Selected opcodes](selected-opcodes.csv) · [Branch shifts](branch-steps.csv) · [Timing controls](timing.csv) · [Runs](runs.csv)

The same [15 mainnet blocks](../../data/inputs.csv) cover 445,399,117 gas. The table compares each family's share of live packs with its share of measured work in the first message and bind. Both denominators exclude the two EC families defined in the [component profile](../README.md). **Trie ranked first on all 15 blocks at both core counts.** Its share of non-EC worker time ranged from 22.5% to 40.4% at 12 cores and 22.3% to 40.1% at 24 cores.

| Family | Live packs outside EC | 12 cores | 24 cores |
| --- | ---: | ---: | ---: |
| Trie | 25.10% | 27.33% | 27.27% |
| Instruction ROM and jumps | 17.01% | 16.82% | 16.91% |
| MLOAD and stores | 10.05% | 10.58% | 10.38% |
| Binary arithmetic and logic | 8.47% | 8.23% | 8.22% |
| DUP and SWAP | 9.48% | 7.68% | 7.58% |
| Code loading and raw history | 7.87% | 7.28% | 7.52% |
| Keccak handling | 6.05% | 6.64% | 6.86% |
| Other opcodes | 6.65% | 6.18% | 5.98% |

The [ten busiest components on each block](leaders.csv) show a closer race between individual components. Branch assembly ranked first on 13 of 15 blocks at each core count. Fetch led on two. Only block 25,229,951 (57,944,048 gas) had fetch ahead at both settings. In every case where fetch led, the margin was under one percentage point of non-EC worker time.

## Inside the main families

The branch and fetch columns use all non-EC worker time. Each of the other columns uses a narrower denominator. The masked shifts use branch assembly alone, aligned memory uses MLOAD and MSTORE together, and binary shifts use the binary arithmetic and logic family. SHL, SHR and SAR count as binary shifts.

| Cores | Trie branch | Masked shifts within branch | Fetch | Aligned memory share | Shifts within binary arithmetic |
| --- | ---: | ---: | ---: | ---: | ---: |
| 12 | 16.50% | 57.02% | 13.37% | 79.14% | 32.33% |
| 24 | 16.36% | 56.69% | 13.44% | 79.21% | 32.75% |

The residual shifts alone took **9.41% of non-EC worker time at 12 cores and 9.27% at 24**. They accounted for 5.28% and 5.18%, respectively, when EC is included. These shares describe the measured jobs. Removing the shifts would also change packing, scheduling and memory access.

The [branch analysis](../branch/README.md) identifies complete 64-bit groups used for residual shifts. The shift file gives the number of children in each half of a merge. Half size zero groups the remaining branch jobs, including shared words.

In branch assembly, 50.56% of operand words were in varying columns with no earlier duplicate in the same message job. For fetch the corresponding figure was 98.62%. Across all non-EC components 76,208,330 packs (12.10%) had one stored factor with both the other factor and output absent. Such a pack can still contribute in later rounds when different components meet.

## Measured interval

Each replay kept all of a block’s live Boolean operands in the same workload. We timed the body of each first message job (up to 2,048 packed instances) and first bind job (up to 4,096 output triples). Summing the intervals by component gives **worker time**. Multiple workers can contribute at once. This captures memory stalls and interruptions inside a job. It omits scheduling, allocation outside the job, reductions between jobs and the remaining proof stages.

The table below gives elapsed seconds per 15-block pass with per-job timing disabled. The last column shows the relative change in first-round elapsed time with per-job timing enabled. The replay covers initialization, all three Boolean axes, evaluation and release. Full witness and proof throughput is reported [separately](../../current-performance.csv).

| Cores | First message | First bind | All axes including release | First round share of replay | Effect of timers on first round |
| --- | ---: | ---: | ---: | ---: | ---: |
| 12 | 2.207 s | 2.230 s | 8.113 s | 54.70% | -0.23% |
| 24 | 1.121 s | 1.592 s | 5.985 s | 45.32% | +1.14% |

Doubling the cores sped up the first message by 1.97× and the first bind by 1.40×. Binding represented 50.3% of first-round time at 12 cores and 58.7% at 24. These timings do not isolate the cause of the scaling difference.

## How the replay was checked

- A local diagnostic extracted packed operands from the compact ROM's WG2 images. The diagnostic and timer instrumentation are unpublished. The replays used the same packed operands, fixed synthetic field challenges, eleven bits for the component axis and eleven for the row axis. The longest live row set the instance width. We checked every round message and terminal value against a separate reference replay. The reference proofs for these inputs were verified in the [paired benchmark](../../README.md).
- Each configuration ran one warm-up and four measured replays per process. The second pass reversed block order and executable order. This gives 480 measured replays and 120 excluded warm-ups for the stock and timed builds combined. Each uses one hardware thread per physical core on the AMD EPYC 7443P. Operand extraction precedes the replay. We reran one 12-core process after a major page fault in input extraction for block 24,628,611 (58,862,996 gas). All retained processes reported zero major page faults.
- Times use the arithmetic mean of eight measurements per block. Counts refer to one pass. Pooled percentages divide totals across the 15 blocks. Per-block shares in the summary use the whole block as denominator. The non-EC rankings omit the excluded families. Empty percentages indicate an excluded family or a zero denominator.
- Operand composition uses the message job boundaries in the measured source. For each of three logical operands, a job is classified as all zero, constant nonzero, equal to an earlier varying operand or other varying. An absent column counts as zero. Each category is weighted by the number of packed instances covered. The single-factor counts use actual column presence.
- Every measured job count and output size matched the separate WG2 measurements. Each branch shift count matched the independently extracted layout. The data cover components with at least one live Boolean pack. Dedicated Keccak and Mul256 port costs lie outside these jobs.

| Operation | Measured source |
| --- | --- |
| Construct packed rows | [src/verifier/prover/layer.rs:80-100](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/layer.rs#L80-L100) |
| First message | [src/verifier/prover/cubic/boolean.rs:53-99](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/cubic/boolean.rs#L53-L99) |
| First projection and bind | [src/verifier/prover/rs64.rs:440-492](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/rs64.rs#L440-L492) |
