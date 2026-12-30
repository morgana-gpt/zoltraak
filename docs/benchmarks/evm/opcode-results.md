# Osaka performance after the opcode changes

[Paired mainnet results](opcode-mainnet.csv) · [Changes by component](opcode-components.csv) ·
[Current throughput](throughput.csv) · [Current trials](trials.csv) · [Signed opcode workloads](opcode-workloads.md)

The [same 15 mainnet blocks](inputs.csv) used **445,399,117 gas** across
4,532 transactions. The two builds ran on the same AMD EPYC 7443P.
The baseline is [98100de](https://github.com/morgana-gpt/zoltraak/commit/98100de1d90e6466cb11e81374ba63644a050a40) and the measured program is [0cf5ba3](https://github.com/morgana-gpt/zoltraak/commit/0cf5ba3251804806989d3b977fd49f58bcd800d7).
The EVM program changed. The prover, timing harness and inputs stayed fixed.

## Sustained witness and proof throughput

| Physical cores | Witness workers | Before, MGas/s | After, MGas/s | Throughput gain | Blocks faster on average |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 4 | 4 | 2.083 | 2.180 | +4.70% | 14/15 |
| 12 | 12 | 4.589 | 4.807 | +4.73% | 14/15 |
| 24 | 24 | 6.119 | 6.389 | +4.42% | 14/15 |
| 24 | 12 | 6.184 | 6.446 | +4.24% | 15/15 |

On 24 cores the prover took 57.08 seconds per pass at both worker counts.
With 12 witness workers, witness generation took 10.41 seconds, compared
with 11.03 seconds at 24 workers. The individual throughput ranges overlap.

## Where the time went on 12 cores

One pass took **97.05 → 92.66 seconds**. Time fell by 4.52%, from
217.9 to 208.0 ns/gas. The two run orders saved 4.83% and 4.22% of
elapsed time. Fourteen blocks improved in both orders.
Block 25,229,957 took 1.969 → 1.977 seconds (+0.4%).

| Stage | Before, s | After, s | Saved, s |
| --- | ---: | ---: | ---: |
| Witness generation | 11.507 | 10.893 | 0.614 |
| Statement and packing | 1.936 | 1.856 | 0.081 |
| Prover | 83.604 | 79.912 | 3.692 |
| Total | 97.048 | 92.661 | 4.387 |

Within proving, commitment saved 1.15 s, the Boolean R1CS phases saved
1.02 s and opening saved 0.82 s. These durations are already included in
the prover row. The 256-bit product reduction changed by less than 0.5%.

**Block 25,229,951** took 9.98 → 8.30 s.
Its witness shrank from 281,538,327 to 263,662,645 words, crossing the
2²⁸ boundary. Table capacity halved while the live word count fell 6.35%.
Commitment and opening together saved 1.36 s on this block.
Excluding it leaves 14 blocks at **4.450 → 4.593 MGas/s
(+3.21%)**.

Verification is outside the throughput timer. It took longer on all 15 blocks
at 12 cores, averaging **166.9 → 170.4 ms**.
The proof payload shrank on 14 blocks. On 25,229,951 it grew from 418,209
to 456,177 bytes. The mean across all blocks was 403,768 →
402,779 bytes, excluding the header, counts and JSON encoding.

## Work counted in the proofs

Each count covers one pass over the 15 blocks. Multiply each physical
component's invocation count by its size and add over all components.
Both Boolean targets and witness words fell on every block. The three
largest sources of Boolean savings were binary operations (1.438 billion),
SWAP (1.096 billion) and DUP (584 million), together 70.3% of the reduction.

| Measure | Before | After | Reduction |
| --- | ---: | ---: | ---: |
| Boolean targets | 70,896,027,896 | 66,459,473,396 | 6.26% |
| 64-bit witness words | 2,763,618,145 | 2,641,195,936 | 4.43% |
| Send and receive tuples | 320,534,711 | 300,459,713 | 6.26% |
| Bits in those tuples | 204,300,665,824 | 196,743,938,289 | 3.70% |
| Witness bits read by channels | 136,334,719,579 | 131,492,223,944 | 3.55% |
| Keccak calls | 1,548,237 | 1,548,237 | 0.00% |
| 256-bit products | 20,430,618 | 20,430,618 | 0.00% |

The word count rounds each invocation's witness width up to the next
multiple of 64 bits. Tuple widths count both sides. The channel row counts
a witness bit once even when several messages use it. The
[component CSV](opcode-components.csv) combines alternative paths of each
handler and lists only changed totals.

The program grew from 1,384 to 1,491 physical paths. The linear map went
from 73,984,474 to 72,998,022 nonzeros. Its V-Spark description grew
from 16,566,678 to 16,636,110 bytes, with depth unchanged at 18.

## Method and checks

Use the [benchmark build and input instructions](README.md#run-the-benchmark)
in each revision. For each CPU setting we ran the baseline forward, the
new build forward, the new build in reverse, then the baseline in reverse.
Each process used fresh buffers, one warm-up pass and two measured passes.
The totals cover 480 timed proofs and 240 warm-ups. All 720 verified.
For each block, serialized proofs matched across trials, orders and all
four CPU settings within a build.

The headline uses all gas divided by total time from witness generation
until proof completion. The per-block rows use the mean of four times.
Columns ending in `ms_1` and `ms_2` give the forward observations.
Columns ending in `ms_3` and `ms_4` give the reverse observations.
Positive time savings mean less time. Each row uses the full block's
header gas. The timer excludes verification, key setup, decoding, proof
serialization and file I/O.

An earlier 12-core run started with about 36 GiB available. The baseline
varied from 4.345 to 4.556 MGas/s across orders, with much more time in
the 256-bit product reduction on the largest blocks. The new build
measured 4.774 MGas/s. After freeing memory from old build caches we
repeated **both** builds with over 40 GiB available at startup. The
baseline repeated at 4.589 and 4.590 MGas/s. The table uses this repeat.
No individual block or measured trial was removed.

### Implementation references

* The locked release build and prepared key are configured in
  [xtask/src/incremental.rs:64–108](https://github.com/morgana-gpt/zoltraak/blob/0cf5ba3251804806989d3b977fd49f58bcd800d7/xtask/src/incremental.rs#L64-L108).
* The witness and proof timer ends before verification in
  [examples/evm_block/src/lib.rs:302–353](https://github.com/morgana-gpt/zoltraak/blob/0cf5ba3251804806989d3b977fd49f58bcd800d7/examples/evm_block/src/lib.rs#L302-L353).
* The benchmark compares proofs with the warm-up and records the payload length in
  [examples/evm_block/examples/prove_cost.rs:183–218](https://github.com/morgana-gpt/zoltraak/blob/0cf5ba3251804806989d3b977fd49f58bcd800d7/examples/evm_block/examples/prove_cost.rs#L183-L218).
* The phase accounting removes overlap in
  [scripts/summarize_proofs.py:20–43](https://github.com/morgana-gpt/zoltraak/blob/0cf5ba3251804806989d3b977fd49f58bcd800d7/scripts/summarize_proofs.py#L20-L43).
