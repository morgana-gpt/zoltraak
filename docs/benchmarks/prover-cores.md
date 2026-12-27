# Zoltraak zkEVM block throughput on 4, 12 and 24 physical cores

[PDF report](prover-cores.pdf) · [Summary CSV](prover-cores-summary.csv) · [Phase CSV](prover-cores-phases.csv) · [Blocks CSV](prover-cores-blocks.csv) · [Trials CSV](prover-cores-trials.csv)

On one AMD EPYC 7443P, the prover with 24 witness workers sustained
**5.533 MGas/s** on 24 cores, 3.02× the four-core rate and
1.35× the 12-core rate. Each pass covered 15 ZisK mainnet blocks,
4,532 transactions and 445,399,117 execution gas.
All 240 measured proofs and 120 warm-ups verified against the expected
parent and child hashes and matched the saved proof bytes.

## Witness generation through proof completion

All rates are in MGas/s. WG gives the witness worker count. The last row
holds the prover at 24 cores while using 12 witness workers.

| Cores | WG | Average | Median | Worst | Best | Sustained | Seconds per pass | Pass range |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 4 | 4 | 1.843 | 1.850 | 1.385 | 2.257 | 1.832 | 243.14 | 1.829–1.835 |
| 12 | 12 | 4.070 | 4.124 | 3.054 | 5.015 | 4.084 | 109.06 | 4.054–4.104 |
| 24 | 24 | 5.450 | 5.562 | 4.186 | 6.963 | 5.533 | 80.49 | 5.435–5.625 |
| 24 | 12 | 5.518 | 5.618 | 4.226 | 7.025 | 5.592 | 79.64 | 5.523–5.694 |

For each block, divide its execution gas in millions by the mean time
in seconds across four proofs. Average, median, worst and best describe
those 15 block rates. The extremes apply only to this sample.
Sustained throughput divides all measured gas by all measured time. The
[summary](prover-cores-summary.csv) also gives statistics over individual
calls, including their minimum and maximum.

At 24 cores and 24 witness workers the slowest block by rate was
**26,235,168** (29.142 MGas) and the fastest was
**25,229,951** (57.944 MGas).
Using 12 witness workers on the same 24 cores changed sustained throughput
by +1.06%. This difference is smaller than the pass spread at either setting.
The reverse-order passes were slower on both 24-core configurations.
The [full pass results](prover-cores-passes.csv) retain every measured pass.

## Disjoint IOP costs

The cells give mean seconds per 445.399 MGas pass and the share of total
wall time from witness generation through proof completion. Shares weight
each call by its duration. The [phase CSV](prover-cores-phases.csv) also
gives seconds and shares relative to the prover alone.

| Phase | 4 / 4 | 12 / 12 | 24 / 24 | 24 / 12 |
| --- | ---: | ---: | ---: | ---: |
| Keccak | 9.73 s · 4.00% | 3.73 s · 3.42% | 2.40 s · 2.98% | 2.35 s · 2.95% |
| BitZ | 41.87 s · 17.22% | 20.15 s · 18.48% | 16.61 s · 20.63% | 16.56 s · 20.79% |
| Boolean R1CS | 39.60 s · 16.29% | 17.07 s · 15.65% | 11.61 s · 14.42% | 11.64 s · 14.62% |
| Grand product | 8.83 s · 3.63% | 4.75 s · 4.36% | 3.94 s · 4.90% | 3.94 s · 4.95% |
| Field R1CS | 0.00052 s · 0.0002% | 0.00081 s · 0.0007% | 0.00085 s · 0.0011% | 0.00084 s · 0.0011% |
| Rest | 143.12 s · 58.86% | 63.36 s · 58.09% | 45.93 s · 57.07% | 45.16 s · 56.70% |

At 24 / 24, BitZ is the largest IOP at
24.82% of prover time and
20.63% of time to proof.
Witness generation accounts for 11.46 s
(14.23%) of the pass.
WG1 includes WG0. Adding their durations would count the same interval twice.
Commitment and the polynomial commitment scheme (PCS) opening together
take 23.91 s, or 52.1% of Rest
and 29.7% of total time to proof.

- **Keccak** includes its paired prefix and the packed base. The base
  invokes shared rounds. Subtract the callback interval before assigning
  the timed work to the three families below.
- **Boolean R1CS** includes operand preparation, RS64 projection, common
  Boolean rounds and normalization.
- **Grand product** includes the product preparation and scheduled product
  rounds. Preparation already includes the upper product tree.
- **Field R1CS** includes native setup and scheduled field calls. All 1,038
  components have zero native field targets. The table records the small
  measured cost of running this schedule.
- **BitZ** uses the inner multiplication proof including GKR and prime-field
  work. Its surrounding gather, absorption, projection and final reduction
  are in Rest.
- **Rest** includes all remaining elapsed time. The [breakdown](prover-cores-rest.csv)
  separates witness, packing, statement and timing overhead, linear maps,
  commitment, outer Mul256 work, shared rounds, contraction, tiling,
  opening and residual prover work. For prover-only shares, Rest contains
  only work inside the prover.

## Why 24 / 12 was faster than 24 / 24

On this machine, setting 12 witness workers while keeping 24 cores for
the prover saved 0.847 s on average per pass.
The scoped witness pool runs WG1, the WG2 output jobs and record release.
The prover runs after that pool finishes. See
[examples/evm_block/src/transactions.rs:207-235](https://github.com/morgana-gpt/zoltraak/blob/c3e65e93c54b481be4816e9ed791357b5420ebec/examples/evm_block/src/transactions.rs#L207-L235).

Pairing the same height, trial and block order gives 60
[matched comparisons](prover-cores-workers.csv). Every one favored 12 workers
for WG2 writing and total witness time. Proving alone split 30/30.
All four paired passes and 46 of 60 calls took less time to proof with 12
witness workers. They reduced the time spent writing WG2 outputs by 13.5%.
The four savings ranged from 0.615 to 0.632 seconds for WG2 writing alone.
Releasing the records saved another 0.103 seconds on average. Establishing whether
memory traffic, page allocation or scheduling caused the difference
would require separate measurements.

| Stage in seconds per pass | 24 workers | 12 workers | Seconds saved | Calls faster with 12 |
| --- | ---: | ---: | ---: | ---: |
| WG1 including WG0 | 6.020 | 5.992 | +0.028 | 28/60 |
| WG2 allocation | 0.022 | 0.020 | +0.001 | 35/60 |
| WG2 writing | 4.627 | 4.002 | +0.625 | 60/60 |
| Record release | 0.428 | 0.325 | +0.103 | 49/60 |
| Total witness | 11.456 | 10.689 | +0.768 | 60/60 |
| Packing | 2.127 | 2.129 | -0.002 | 32/60 |
| Proving | 66.907 | 66.825 | +0.082 | 30/60 |
| Time to proof | 80.492 | 79.645 | +0.847 | 46/60 |

Each saving is the 24-worker duration minus the 12-worker duration.
WG1, both WG2 rows and record release are inside total witness time.
We compared the same 15 blocks repeatedly, so the 60 pairs cover 15
distinct workloads. The result supports using 12 witness workers on this
host for this sample. The effect may differ on other machines.

## Measurement boundaries

| Measurement | Published source |
| --- | --- |
| Timer start, statement, packing, proof and verifier | [examples/evm_block/src/lib.rs:275-330](https://github.com/morgana-gpt/zoltraak/blob/c3e65e93c54b481be4816e9ed791357b5420ebec/examples/evm_block/src/lib.rs#L275-L330) |
| Resident key, fresh inputs and byte comparisons | [examples/evm_block/examples/prove_cost.rs:129-178](https://github.com/morgana-gpt/zoltraak/blob/c3e65e93c54b481be4816e9ed791357b5420ebec/examples/evm_block/examples/prove_cost.rs#L129-L178) |
| Top-level proving phases | [src/verifier/prover/mod.rs:156-227](https://github.com/morgana-gpt/zoltraak/blob/c3e65e93c54b481be4816e9ed791357b5420ebec/src/verifier/prover/mod.rs#L156-L227) |
| Keccak callbacks and common rounds | [src/verifier/prover/layer.rs:471-549](https://github.com/morgana-gpt/zoltraak/blob/c3e65e93c54b481be4816e9ed791357b5420ebec/src/verifier/prover/layer.rs#L471-L549) |
| Field setup, Boolean work and product preparation | [src/verifier/prover/layer.rs:568-634](https://github.com/morgana-gpt/zoltraak/blob/c3e65e93c54b481be4816e9ed791357b5420ebec/src/verifier/prover/layer.rs#L568-L634) |
| BitZ and its enclosing reduction | [src/verifier/prover/bitz_open.rs:94-113](https://github.com/morgana-gpt/zoltraak/blob/c3e65e93c54b481be4816e9ed791357b5420ebec/src/verifier/prover/bitz_open.rs#L94-L113) |
| Disjoint intervals and per-block statistics | [scripts/summarize_proofs.py:20-109](https://github.com/morgana-gpt/zoltraak/blob/c3e65e93c54b481be4816e9ed791357b5420ebec/scripts/summarize_proofs.py#L20-L109) |

## Repeating the benchmark

The [input manifest](prover-witness-workload.csv) identifies the cases and
their file hashes. Use the 15 rows whose case starts with `z`, in file order.
These are the [same mainnet blocks](rcs-workload.md) as the earlier runs.
Gas ranges from 5,443,474 to 58,862,996 per block and excludes blob gas.
Standalone Osaka and synthetic fixtures are outside this sample.

Measurements ran from 2026-12-26T23:34:21Z to 2026-12-27T00:36:25Z.
The CPU has one socket and 24 physical cores with SMT enabled.
Pin the entire process to one hardware thread per selected core with
`taskset -c 0-3`, `0-11` or `0-23`. Set `RAYON_NUM_THREADS` to the physical
core count. Only one benchmark process ran at a time. The
[process log](prover-cores-runs.csv) includes affinity, peak resident memory,
page faults, times and binary hashes. The CPU accounting residual subtracts
the process CPU seconds from aggregate active CPU time on its mask, divided
by mask capacity. Sampling and clock granularity can yield small negative
values even when the other load is negligible.

Use a clean checkout of the measured revision `c3e65e93c54b481be4816e9ed791357b5420ebec`.
Build the optimized witness and proof crates with Rust nightly 2026-12-09
(1.102.0-nightly, 3839a756d). The six generated source and data files
matched the previous build. The added timing spans are enabled by the
benchmark feature in [examples/evm_block/Cargo.toml:30-37](https://github.com/morgana-gpt/zoltraak/blob/c3e65e93c54b481be4816e9ed791357b5420ebec/examples/evm_block/Cargo.toml#L30-L37).

```sh
export RUSTFLAGS='-C target-cpu=native'
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_TARGET_DIR="$PWD/target" RAYON_NUM_THREADS=12
cargo xtask codegen evm_block
cargo build --release --locked --features timings \
  --manifest-path examples/evm_block/Cargo.toml \
  --config 'profile.release.package.zoltraak-wg1-witness.codegen-units=256' \
  --config 'profile.release.package.zoltraak-wg2-witness.codegen-units=256' \
  --example prove_cost
export GLIBC_TUNABLES=glibc.malloc.hugetlb=1:glibc.malloc.mmap_threshold=524288:glibc.malloc.trim_threshold=4194304
```

Invoke the release example with `2 fresh --witness-workers N` plus one
group per input containing the parent hash, child hash, block RLP, witness
JSON and reference proof JSON. To capture a first reference, pass a dash
for the proof and use a new directory in `EVM_BLOCK_CAPTURE_DIR`.
See [examples/evm_block/examples/prove_cost.rs:78-126](https://github.com/morgana-gpt/zoltraak/blob/c3e65e93c54b481be4816e9ed791357b5420ebec/examples/evm_block/examples/prove_cost.rs#L78-L126).

Run separate processes in order 4/4, 12/12, 24/24, 24/12. Then repeat in
reverse order, also reversing the list of blocks. Each process builds a key,
performs one warm-up pass and times two passes. Use fresh prover scratch
and fresh witness images for each call. Key setup, file I/O, input decoding,
proof serialization, verification and reference checks are outside the
witness-to-proof interval. No measured call was discarded.

Recompute the headline rates and the phase CSV from the original timer
columns in the [trials CSV](prover-cores-trials.csv), using Python 3.10 or
newer. For a new run, pass the two raw CSV files for one configuration
in place of the combined trials file.

```sh
python3 scripts/summarize_proofs.py docs/benchmarks/prover-cores-trials.csv
python3 scripts/summarize_proofs.py --phases docs/benchmarks/prover-cores-trials.csv
```

### Earlier timer control

Run 0 is a separate [12-core control](prover-cores-control.csv) with the
[previous timer set](prover-wg0.md). It produced 15 verified warm-ups
and 15 verified timed proofs. It lacks the direct time-to-proof timer.
The common interval including verification took 109.76 s in this
single control pass and 111.50 s on
average in the new 12-core runs. These observations include run-to-run
variation. The control contributes no samples to the reported rates or shares.
