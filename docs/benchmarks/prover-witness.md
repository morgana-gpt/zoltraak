# Parallel transaction witnesses for Osaka blocks

The [follow-up comparison](prover-wg0.md) covers parallel state trie
processing, the updated WG2 writer and independent worker counts.
It repeats the original baseline alongside both parallel builds.

With 12 physical cores, time to proof fell from
**137.10 to 113.65 seconds** per 15-block pass. That gives
**3.249 → 3.919 Mgas/s** (+20.6%).
The blocks contain 4,532 transactions and 445,399,117 execution gas.
Witness generation used 62.4% less time. Its share of the time to proof
fell from 27.4% to 12.4%. With 24 physical cores the parallel build
processed **5.244 Mgas/s**. That rate includes the witness, packing
and proving. Verification and cleanup bring it to 5.072 Mgas/s.

## Where the time went

The table shows mean seconds per pass over the [same 15 ZisK blocks](rcs-workload.md).
Each build ran twice. For the paired counts, compare each block in the first
two runs, then in the last two runs. A positive saving means less time.
WG1 discovers calls and collects their inputs and advice. WG2 writes
the final witness buffers. Both stages are part of the witness total.

| Phase | Original s | Parallel s | Time saved | Faster pairs |
| --- | ---: | ---: | ---: | ---: |
| WG1 discovery, including the new WG0 pass | 25.939 | 8.400 | +67.6% | 30/30 |
| WG2 allocation and writing | 6.430 | 5.011 | +22.1% | 29/30 |
| Releasing WG1 records | 3.127 | 0.343 | +89.0% | 30/30 |
| All witness work | 37.541 | 14.102 | +62.4% | 30/30 |
| Packing | 3.311 | 3.332 | -0.6% | 11/30 |
| Proving | 96.250 | 96.212 | +0.04% | 16/30 |
| Witness + packing + proving | 137.101 | 113.646 | +17.1% | 30/30 |
| Local verification | 2.452 | 2.452 | -0.01% | 21/30 |
| Full call, including verification and cleanup | 139.967 | 116.513 | +16.8% | 30/30 |

The full call processed 3.182 → 3.823 Mgas/s. Witness throughput
alone was 11.86 → 31.59 Mgas/s. Peak process memory across each build's
two runs was 38.46 → 40.30 GiB. The key is resident for a pass.
[Key times and peak memory](prover-witness-runs.csv) are recorded separately.

WG0 took **4.927 s**. That includes 0.325 s preparing signers and
4.601 s executing transactions in order and handing off snapshots.
Replay ran concurrently with this work and 3.469 s of final block processing.
Only 0.21 ms of the WG1 timer fell outside WG0, the prelude
and final processing. That residual covers waiting and scheduling, so it
cannot measure the total CPU work done by replay workers.

The [per-block means](prover-witness-blocks.csv) give a time saving of
60.8% to 65.7% on witness generation and 16.0% to 20.2% on time to proof.
These are ranges over block means. The two rows below show the largest
and smallest blocks by gas. Throughput in this table includes packing.

| Block | Transactions | Gas used | Original witness s | Parallel witness s | Parallel time to proof s | Mgas/s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 24,628,611 | 627 | 58,862,996 | 4.851 | 1.850 | 14.921 | 3.945 |
| 26,235,156 | 91 | 5,443,474 | 0.536 | 0.184 | 1.606 | 3.389 |

## Worker scaling

The [witness-only runs](prover-witness-scaling.csv) used 3, 6, 12, 12, 6 and 3
physical cores in order with a warm-up per process. At twelve workers WG1
was 1.17× as fast as at three and WG2 was 1.55× as fast. The
overall speedup was **1.29×**. The ordered trace and final block
processing limit scaling. These runs time the same 15 blocks without a
resident proving key. The columns overlap as described above. The first
three and six cores share one L3 cache. The first twelve span two caches.

| Workers | WG0 s | Final processing s | WG1 residual ms | WG1 s | WG2 s | Witness s | Mgas/s |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 3 | 6.033 | 3.857 | 586.81 | 10.481 | 7.640 | 19.152 | 23.26 |
| 6 | 5.248 | 3.882 | 0.73 | 9.134 | 7.417 | 17.638 | 25.25 |
| 12 | 5.017 | 3.901 | 0.49 | 8.922 | 4.934 | 14.899 | 29.90 |

## Core placement

A [second witness-only series](prover-witness-placement.csv) spread workers
over more 32 MiB L3 caches. All CPU IDs below are separate physical
cores. The first row is a new control. Each process ran a warm-up and
a measured pass. The runs followed table order, then reversed it.

| CPU IDs | Workers | L3 caches | WG0 s | WG1 s | WG2 s | Witness s | Mgas/s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0-11 | 12 | 2 | 5.035 | 8.943 | 4.995 | 14.985 | 29.72 |
| 0,6,12 | 3 | 3 | 6.186 | 10.662 | 7.367 | 19.039 | 23.39 |
| 0-1,6-7,12,18 | 6 | 4 | 5.367 | 9.155 | 5.533 | 15.743 | 28.29 |
| 0-2,6-8,12-14,18-20 | 12 | 4 | 5.018 | 8.837 | 4.324 | 14.225 | 31.31 |
| 0-23 | 24 | 4 | 4.924 | 8.924 | 4.724 | 14.813 | 30.07 |

At 12 workers the wider placement reduced witness time by
5.1% and WG2 time by 13.4%. Using all 24 cores raised witness
time by 4.1% compared with 12 spread across four caches. Placement
changes both cache sharing and memory traffic. This test measures
their combined effect.

### Complete proofs

The [proof runs](prover-witness-cpus.csv) use the parallel build with
a resident key and the same warm-up as the main comparison. The 0-11
row reuses its two parallel runs. Four additional processes ran in
the order 12 spread, 24, 24, 12 spread. All 160 additional proofs
verified and matched the reference bytes. [Memory and setup](prover-witness-cpu-runs.csv)
are per process. The rate measures time to proof.
Each run used the listed cores for the witness and the general prover
pools. The BitZ prime-field pool in [bitz/src/mul.rs:56-66](https://github.com/morgana-gpt/zoltraak/blob/001b0054e606839ebde446ec283b792902ebd246/bitz/src/mul.rs#L56-L66)
still used at most 12 threads.

| CPU IDs | Witness s | Pack s | Prove s | To proof s | Mgas/s | Verify s | Full call s | Peak GiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0-11 | 14.102 | 3.332 | 96.212 | 113.646 | 3.919 | 2.452 | 116.513 | 40.30 |
| 0-2,6-8,12-14,18-20 | 13.464 | 3.008 | 94.211 | 110.683 | 4.024 | 2.470 | 113.568 | 40.10 |
| 0-23 | 13.973 | 2.998 | 67.959 | 84.931 | 5.244 | 2.457 | 87.808 | 40.56 |

Across the same four caches, 24 cores ran the prover 1.39× as fast
as 12. Including witness generation and packing gave **1.30×**.
Time to proof fell in all 30 paired mainnet measurements. Speedups
on block means ranged from 1.28× to 1.34×. The largest block by gas,
24,628,611 (58.863 Mgas), took 14.52 s on 12 cores and 11.10 s on 24.
Witness time increased on 13 of 15 block means.

The [prover intervals](prover-witness-cpu-stages.csv) below show where
the extra cores helped on the same 445.40 Mgas. Speedup compares the
two placements spanning all four caches. These intervals cover part of
the prover, and some timers overlap.

| Phase | 12 compact s | 12 spread s | 24 s | Speedup from 12 spread |
| --- | ---: | ---: | ---: | ---: |
| Commitment | 20.342 | 19.784 | 13.165 | 1.50× |
| Mul256 reduction | 21.958 | 21.088 | 18.600 | 1.13× |
| Paired Keccak rounds | 3.207 | 3.224 | 1.858 | 1.74× |
| Common quadratic layer | 23.512 | 23.121 | 17.467 | 1.32× |
| Universal contraction | 2.460 | 2.507 | 1.872 | 1.34× |
| Initial tiling | 5.461 | 5.551 | 3.394 | 1.64× |
| PCS opening | 18.432 | 18.162 | 10.869 | 1.67× |

Within Mul256, GKR used 18.159 s on 12 cores spread across four
caches and 16.016 s on 24 cores. Each placement has just two
measurements. We did not control clock frequency or memory bandwidth.

## How much came from splitting transactions?

Grouping WG1 records also reduces allocation and release costs. An
[earlier control experiment](prover-witness-controls.csv) separated that
effect using one local prototype, one pass per process and two passes
per variant in mirrored order. This measurement adapter is unpublished.
It predates parallel signer preparation and the final sparse writer.

| Discovery and output layout | WG1 s | WG2 s | Witness s | Mgas/s |
| --- | ---: | ---: | ---: | ---: |
| Original serial discovery | 26.486 | 6.360 | 38.429 | 11.59 |
| Serial discovery into one group | 17.709 | 4.713 | 23.490 | 18.96 |
| Transaction replay into separate groups | 12.576 | 5.017 | 18.637 | 23.90 |

Grouping alone saved 14.94 s. Replay then saved another
4.85 s despite a 0.30 s increase in WG2 time.
This isolates the incremental benefit on the prototype. The changes
between the prototype and the two release builds overlap.

## Execution and correctness

The coordinator keeps the block's persistent state. WG0 snapshots
first touches, including timestamps and earlier code, plus the continuation
needed to restart a signed transaction. Each independent WG1 job executes
the transaction again and checks the next continuation word for word.
The worker running WG0 also settles the block and completes the trie.
See [component-libraries/evm/src/backend.rs:161-202](https://github.com/morgana-gpt/zoltraak/blob/001b0054e606839ebde446ec283b792902ebd246/component-libraries/evm/src/backend.rs#L161-L202)
and [examples/evm_block/src/transactions.rs:137-195](https://github.com/morgana-gpt/zoltraak/blob/001b0054e606839ebde446ec283b792902ebd246/examples/evm_block/src/transactions.rs#L137-L195).

The generated decoder precomputes sender recovery in parallel. Only WG0
can reuse that result, and only when all inputs including the clock match.
WG1 always emits the recovery rows.
See [examples/evm_block/src/transactions.rs:91-118](https://github.com/morgana-gpt/zoltraak/blob/001b0054e606839ebde446ec283b792902ebd246/examples/evm_block/src/transactions.rs#L91-L118)
and [src/dsl/build/sequential.rs:249-270](https://github.com/morgana-gpt/zoltraak/blob/001b0054e606839ebde446ec283b792902ebd246/src/dsl/build/sequential.rs#L249-L270).

WG2 traverses streams in serial order within each component. Each worker
gets disjoint slices in the final nine buffers. A single worker or at most
one signed transaction retains serial discovery.
See [witness-runtime/src/allocation/grouped.rs:230-260](https://github.com/morgana-gpt/zoltraak/blob/001b0054e606839ebde446ec283b792902ebd246/witness-runtime/src/allocation/grouped.rs#L230-L260),
[examples/evm_block/src/transactions.rs:197-225](https://github.com/morgana-gpt/zoltraak/blob/001b0054e606839ebde446ec283b792902ebd246/examples/evm_block/src/transactions.rs#L197-L225)
and [examples/evm_block/src/lib.rs:279-305](https://github.com/morgana-gpt/zoltraak/blob/001b0054e606839ebde446ec283b792902ebd246/examples/evm_block/src/lib.rs#L279-L305).

All 160 proofs in the original and parallel comparison verified against the expected headers.
The serialized proofs, including counts and packing headers, matched the
saved references. Both builds used the same 1,038 components and identical
program statistics. The [workload manifest](prover-witness-workload.csv)
gives the input hashes, gas and serialized proof digests. The first 20
cases are in replay order. Only mainnet blocks contribute to the rates.

- The five small cases in each pass are three unchanged Osaka beacon-root
  vectors and two CLZ vectors adapted to the mainnet timestamp schedule.
- Two further CLZ fixtures at timestamp 1,000 were outside the
  mainnet schedule in [component-libraries/evm/src/block/fees.rs:9-22](https://github.com/morgana-gpt/zoltraak/blob/001b0054e606839ebde446ec283b792902ebd246/component-libraries/evm/src/block/fees.rs#L9-L22).
  Both builds generated witnesses but failed to
  prove those originals. For the last two manifest entries we retained
  the transactions and parent, set the block timestamp to 1,764,798,551
  and recomputed the state root for the beacon-roots storage update.
  Each used 26,011 gas. The eight additional proofs verified and matched.
- A separate 12-worker check matched the single-worker component layout
  and all nine buffers word for word across the 20 cases and 12 synthetic
  inputs. These included empty and single-transaction blocks plus ten
  16-transaction blocks. The 15 mainnet inputs alone accounted for
  90,766,920 records and 90,139,520,976 output bytes per pass.
  Fixture regression tests also compare two and four workers in
  [examples/evm_block/tests/block.rs:567-603](https://github.com/morgana-gpt/zoltraak/blob/001b0054e606839ebde446ec283b792902ebd246/examples/evm_block/tests/block.rs#L567-L603).

## Repeating the comparison

The [raw timings](prover-witness-passes.csv) use milliseconds. Each run
processed all 20 inputs twice. Trial zero warmed the process, and trial
one supplied the results. The original build at 70df982 ran first and last.
See [examples/evm_block/src/lib.rs:273-296](https://github.com/morgana-gpt/zoltraak/blob/70df9825aab26cd0db11fef9b13e7f05ff6706c2/examples/evm_block/src/lib.rs#L273-L296).
The parallel build at 001b005 ran second and third. For the two extra
CLZ cases the parallel pilot used 256 codegen units for the application.
The comparison, buffer checks and scaling runs used 16 units for the
application and 256 for each generated witness crate.

The machine was an AMD EPYC 7443P. The main comparison pinned the
process to physical cores 0–11. LeanVM, Rayon and the witness pool
each had 12 workers sharing those cores. Both builds used rustc
1.102.0-nightly (3839a756d), release optimization, native instructions,
LTO disabled and fresh proof scratch per block. Use a separate output
directory per build and regenerate the program at that revision. The
following settings reproduce the parallel build. For the other placements,
change the CPU mask and set the Rayon count to its core count.

```sh
export RUSTFLAGS='-C target-cpu=native'
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export RAYON_NUM_THREADS=12
cargo xtask codegen evm_block
cargo build --release --locked --features timings \
  --manifest-path examples/evm_block/Cargo.toml \
  --config 'profile.release.package.zoltraak-wg1-witness.codegen-units=256' \
  --config 'profile.release.package.zoltraak-wg2-witness.codegen-units=256' \
  --example prove_cost --example witness_cost
export GLIBC_TUNABLES=glibc.malloc.hugetlb=1:glibc.malloc.mmap_threshold=524288:glibc.malloc.trim_threshold=4194304
```

Run the proof example under `taskset -c 0-11` with `1 fresh` and one
group of parent hash, child hash, block RLP, witness JSON and reference
proof JSON per input. Use a dash in place of a saved proof on a first
capture and set `EVM_BLOCK_CAPTURE_DIR` to a new directory. File reads,
input decoding, key setup, serialization and comparison are outside the
timed call. Time to proof sums the witness, packing and proving spans.
The full call also includes the statement, local verification and cleanup.
See [examples/evm_block/examples/prove_cost.rs:94-138](https://github.com/morgana-gpt/zoltraak/blob/001b0054e606839ebde446ec283b792902ebd246/examples/evm_block/examples/prove_cost.rs#L94-L138)
and [examples/evm_block/src/lib.rs:216-245](https://github.com/morgana-gpt/zoltraak/blob/001b0054e606839ebde446ec283b792902ebd246/examples/evm_block/src/lib.rs#L216-L245).

For witness-only runs use `--check 1` followed by the block RLP and
witness JSON pairs. The check retains both witnesses during the warm-up.
Omit `--check` for throughput measurements. See
[examples/evm_block/examples/witness_cost.rs:43-95](https://github.com/morgana-gpt/zoltraak/blob/001b0054e606839ebde446ec283b792902ebd246/examples/evm_block/examples/witness_cost.rs#L43-L95).
