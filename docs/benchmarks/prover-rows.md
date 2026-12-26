# Shared prover measurements on the baseline EVM program

The updated prover took **130.52 s** across 48 timed mainnet proofs, down
from **149.34 s** (12.6% less time). It was faster in 48 of 48 matched
pairs. The two versions produced identical proof bytes, counts and packing
headers. These results keep the original 1,038-component program.

## Paired proving

The [paired data](prover-rows-paired.csv) compare f045325 with c408dc4
on eight mainnet blocks and five Osaka cases. For each input, both
versions proved the same optimized witness. Both had a resident key
and their own reusable workspace. One warm-up pair preceded six
measured pairs, alternating which build ran first. All 182 proofs
verified and matched the saved reference, including warm-ups.

Mainnet inputs used 99,247,084 execution gas per pass and 595,482,504 across six
passes per build. Proving throughput rose from **3.987 to
4.562 Mgas/s**. The table excludes warm-ups and Osaka cases.
A positive saving means that the update took less time. GKR is inside
Mul256, and product preparation is inside the common quadratic layer.

| Interval | Before s | After s | Time saved | Faster pairs |
| --- | ---: | ---: | ---: | ---: |
| Packing | 3.971 | 3.991 | -0.5% | 29/48 |
| Proving | 149.338 | 130.524 | +12.6% | 48/48 |
| Mul256 reduction | 39.058 | 30.625 | +21.6% | 48/48 |
| GKR | 35.111 | 26.638 | +24.1% | 48/48 |
| Common quadratic | 39.499 | 30.429 | +23.0% | 48/48 |
| Product preparation | 8.407 | 5.128 | +39.0% | 48/48 |
| Universal contraction | 4.856 | 4.811 | +0.9% | 28/48 |
| Initial tiling | 9.284 | 7.756 | +16.5% | 48/48 |
| Commitment | 24.122 | 24.189 | -0.3% | 21/48 |
| PCS opening | 25.684 | 25.867 | -0.7% | 30/48 |
| Verification | 6.469 | 6.487 | -0.3% | 15/48 |

## Isolating the last three changes

A [second comparison](prover-rows-incremental.csv) uses 5a1ae13 as the
baseline. Both builds retained the full sparse backing tensor. The
candidate used the updated kernels through ec2da77. The three blocks
25,229,957, 24,697,070 and 24,697,073 used 49,480,488 gas per pass and
296,882,928 across the six measured passes. All 42 proofs matched.

| Interval | Before s | After s | Time saved | Faster pairs |
| --- | ---: | ---: | ---: | ---: |
| Proving | 70.640 | 69.451 | +1.7% | 17/18 |
| GKR | 15.585 | 15.179 | +2.6% | 18/18 |
| Product preparation | 2.625 | 2.385 | +9.1% | 18/18 |
| Initial tiling | 4.368 | 3.952 | +9.5% | 18/18 |

The updated kernels group dense lookups by byte, reduce each tuple's
fingerprint once and reuse rows during tiling. See
[bitz/src/gkr.rs:914-965](https://github.com/morgana-gpt/zoltraak/blob/c408dc47d9a7fdae2155b852ab77d87cb68dd85c/bitz/src/gkr.rs#L914-L965),
[src/verifier/prover/generated.rs:152-197](https://github.com/morgana-gpt/zoltraak/blob/c408dc47d9a7fdae2155b852ab77d87cb68dd85c/src/verifier/prover/generated.rs#L152-L197),
[src/kernels/packed/column_fold.rs:149-186](https://github.com/morgana-gpt/zoltraak/blob/c408dc47d9a7fdae2155b852ab77d87cb68dd85c/src/kernels/packed/column_fold.rs#L149-L186) and
[src/verifier/prover/tiles/product.rs:77-100](https://github.com/morgana-gpt/zoltraak/blob/c408dc47d9a7fdae2155b852ab77d87cb68dd85c/src/verifier/prover/tiles/product.rs#L77-L100).

## Resident memory

A separate eight-case run changed only the key's retention of the
sparse tensor. After building a key, process RSS was 5.91 GiB with
the full tensor and 3.35 GiB with the WG2-only key. Peak RSS in
those runs was 17.77 and 15.18 GiB. Construction took 36.22 and 36.89 s
respectively, outside the timed proofs. The two builds verified all
three mainnet blocks and five Osaka cases against the same references.

The smaller key requires complete generated WG2 images for proving.
It checks the same program before releasing the sparse entries and
retains channel statistics. Direct proving callers should keep the
ordinary key. See [src/verifier/mod.rs:105-119](https://github.com/morgana-gpt/zoltraak/blob/c408dc47d9a7fdae2155b852ab77d87cb68dd85c/src/verifier/mod.rs#L105-L119) and
[src/verifier/vspark.rs:122-136](https://github.com/morgana-gpt/zoltraak/blob/c408dc47d9a7fdae2155b852ab77d87cb68dd85c/src/verifier/vspark.rs#L122-L136).

## Full replay and remaining costs

The [single-key replay](prover-rows-blocks.csv) ran once per case,
with fresh witness generation and a fresh workspace. All 20 proofs
verified and matched. The 15 mainnet blocks used 445,399,117 execution gas.
This sample describes phase shares and memory use. Use the paired
runs above to assess speedups.

| Interval | Seconds | Share of proving |
| --- | ---: | ---: |
| Witness generation | 37.430 | — |
| Packing | 3.303 | — |
| Proving | 98.216 | 100.0% |
| Commitment | 20.399 | 20.8% |
| PCS opening | 18.902 | 19.2% |
| Mul256 reduction | 21.689 | 22.1% |
| BitZ IOP | 21.006 | 21.4% |
| GKR | 18.958 | 19.3% |
| Common quadratic | 25.122 | 25.6% |
| Universal contraction | 2.473 | 2.5% |
| Initial tiling | 5.510 | 5.6% |
| Keccak prefix | 3.245 | 3.3% |
| Verification | 2.451 | — |
| Witness through verification and release | 141.821 | — |

This gives 4.535 Mgas/s in proving and
3.141 Mgas/s from witness generation through
local verification and cleanup. Commitment and PCS opening together
accounted for 40.0% of proving.

An [earlier instrumented pass](prover-rows-common.csv) over the same
15 blocks separated the common quadratic work. Boolean processing
took 17.02 s, or 66.3% of that layer and 17.1% of proving. The first
Boolean message and bind took 6.18 s together. The channel product
work took 5.35 s. These timers come from a separate run on an earlier
build and exclude the later kernel improvements.

## Measurement details

All runs used an AMD EPYC 7443P, physical cores 0–11, twelve workers,
native CPU instructions and release optimization for both witness
generators. The paired runs used GLIBC_TUNABLES=glibc.malloc.hugetlb=1.
The full replay also set the glibc mmap and trim thresholds to 524,288
and 4,194,304 bytes. All CSV times are milliseconds, including nested
timers. File I/O, decoding, key construction and serialization are
outside the timed pipeline.

The paired runner and extra phase probes were local measurement
adapters. The published [examples/evm_block/examples/prove_cost.rs:95-130](https://github.com/morgana-gpt/zoltraak/blob/c408dc47d9a7fdae2155b852ab77d87cb68dd85c/examples/evm_block/examples/prove_cost.rs#L95-L130)
runs one build at a time and checks saved proof bytes. Use the same
[block list](rcs-workload.md) for comparisons. To fit three large
reference proofs in memory, the reference runner recomputed their
commitments before opening and checked that the roots agreed. All
timed runs here committed once.
