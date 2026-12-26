# Prover scaling on 3, 6 and 12 physical cores

**Four times as many cores gave 2.85× mainnet prover throughput.**
The full verified pipeline gained 2.26×. The two small Osaka cases
gained 1.75× in the prover and 1.45× overall. Signature streams also
scaled better at the larger batch size.

These results are for the monolithic d247a09 prover on an EPYC 7443P,
before any further tuning. Each process set its CPU affinity and the
LeanVM, Rayon and witness worker counts to the specified budget. The
pools share the same cores. None of these budgets uses SMT siblings.
The 3- and 6-core runs fit in one L3 group, while 12 cores span two.
Other benchmarks on disjoint cores shared memory bandwidth. The results
are observations on this host, with no assumption of linear scaling.

## Mainnet and Osaka

[Per-run timers](prover-core-scaling.csv) are in seconds. A local adapter
used one key and reused the prover workspace. Each fresh process ran
one warm-up pass (trial 0) followed by three measured passes through
all four cases. All 48 proofs verified and matched the saved proof
bytes, component counts and header. The pipeline includes fresh
optimized witness generation, packing, proving, verification and
witness release. It excludes setup, input decoding, serialization and
reference comparison. Timers follow the [same stages as the block
example](https://github.com/morgana-gpt/zoltraak/blob/d247a09360fc819330b7d3b014e8411e203b1187/examples/evm_block/src/lib.rs#L167-L225), with the local
adapter releasing the witness immediately after verification. The
adapter used for these timings is unpublished.

| Block or vector | Gas | 3 cores Mgas/s | 6 cores Mgas/s | 12 cores Mgas/s |
| --- | ---: | ---: | ---: | ---: |
| 25,229,957 | 9,768,139 | 1.098 | 1.607 | 2.499 |
| 24,697,070 | 17,435,221 | 0.860 | 1.302 | 1.935 |
| Both mainnet blocks | 27,203,360 | 0.933 | 1.397 | 2.106 |
| Osaka 1346 | 116,624 | 0.338 | 0.430 | 0.482 |
| Osaka 0 | 26,011 | 0.073 | 0.098 | 0.109 |

Rates divide total gas by total pipeline time. The next table gives
mean seconds per pass through both mainnet blocks. Timers nest and
should not be summed. For example, GKR is part of Mul256, and RS64
normalization is part of the common quadratic layer.

| Stage | 3 cores | 6 cores | 12 cores | 3 → 12 speedup |
| --- | ---: | ---: | ---: | ---: |
| Full pipeline | 29.165 | 19.473 | 12.917 | 2.26× |
| Witness | 4.369 | 3.611 | 3.328 | 1.31× |
| Packing | 0.571 | 0.523 | 0.406 | 1.41× |
| Prover | 23.088 | 14.224 | 8.104 | 2.85× |
| Commitment | 4.747 | 2.599 | 1.297 | 3.66× |
| Mul256 reduction | 5.044 | 3.215 | 2.019 | 2.50× |
| GKR | 4.482 | 2.846 | 1.705 | 2.63× |
| Paired Keccak rounds | 0.876 | 0.458 | 0.257 | 3.41× |
| Common quadratic | 4.679 | 3.431 | 2.056 | 2.28× |
| RS64 normalization | 0.519 | 0.262 | 0.133 | 3.90× |
| Universal contraction | 1.055 | 0.610 | 0.348 | 3.03× |
| Initial tiling | 1.472 | 0.879 | 0.484 | 3.04× |
| PCS opening | 5.078 | 2.930 | 1.571 | 3.23× |
| Verification | 0.286 | 0.276 | 0.279 | 1.02× |

The clearest monolithic prover targets at 12 cores are Mul256 and
the common quadratic layer, each about 2 s per pair. In this build
[bitz/src/mul.rs:48–70](https://github.com/morgana-gpt/zoltraak/blob/d247a09360fc819330b7d3b014e8411e203b1187/bitz/src/mul.rs#L48-L70)
caps the prime-field part at four threads. That cap does not apply
to the entire GKR. The numbers alone cannot separate scheduling,
memory bandwidth and sequential dependencies.

## Signature streams

[Totals](ecdsa-core-scaling.csv) use the same 1,536 SHA-256 + P-256
records per size and core count as the [BitZ comparison](ecdsa.md).
We checked the exported input bytes against the same reference file
and the live product counts and proof lengths across runs. Each proof
was locally verified. Each configuration ran once with a warm key,
after a warm-up proof for each size. These are sustained runs with
one prover process. Mean prover and verifier times are milliseconds
per proof. The [nested timings](ecdsa-core-groups.csv) sum consecutive
proofs for each 64-signature range. Timings in both files are in ms.

| Signatures per proof | Metric | 3 cores | 6 cores | 12 cores | 3 → 12 speedup |
| ---: | --- | ---: | ---: | ---: | ---: |
| 4 | Verified/s | 14.35 | 19.61 | 21.90 | 1.53× |
| 4 | Prover ms | 220.99 | 147.02 | 122.44 | 1.81× |
| 4 | Verification ms | 49.63 | 49.46 | 49.51 | 1.00× |
| 64 | Verified/s | 27.15 | 40.93 | 54.05 | 1.99× |
| 64 | Prover ms | 2,056.81 | 1,286.28 | 903.23 | 2.28× |
| 64 | Verification ms | 65.26 | 64.57 | 67.32 | 0.97× |

For batches of four, Mul256 reduction took 37.81 ms on six cores and
37.57 ms on twelve. For batches of 64 those times were 575.13 and
426.36 ms. The extra parallelism brings more benefit as the batches
grow, while verification costs about the same at fixed batch size.

## Independent groups on a fixed 12-core budget

This separate scheduling experiment keeps the 64 input signatures
in each group identical and divides them into consecutive disjoint
slices. Each warmed process proves and verifies one slice. The
[launcher](https://github.com/morgana-gpt/zoltraak/blob/c85d8775704019034241e3c2ab34e5722572502e/scripts/benchmark_signature_stream.py#L36-L70)
reassembles the exported input stream and waits for the slowest verifier
before releasing any worker for the next group. Each group of signatures
is independent. No storage continuation, aggregation or extra circuit
work is included. There were 24 groups per run.

| Workers × cores | Signatures per proof | Mean group ms | Verified/s | Proof bytes per group |
| --- | ---: | ---: | ---: | ---: |
| 1 × 12 | 64 | 1,154.6 | 55.43 | 312,090 |
| 2 × 6 | 32 | 905.0 | 70.72 | 543,526 |
| 4 × 3 | 16 | 809.5 | 79.06 | 1,038,540 |

[All five trials](ecdsa-split-groups.csv) ran in order 1, 2, 4, 4, 1
workers. Means pool the total elapsed time. Proof bytes sum the raw proof
buffers and exclude statements and transport. Four workers saved about
345 ms per group and produced 3.33× as many bytes. This gives a measured
budget for additional overhead on this signature workload only.

To repeat the scheduling sweep, use the fixture and binary from the
[build instructions](ecdsa.md) at c85d877 or later.

```sh
taskset -c 12-23 python3 scripts/benchmark_signature_stream.py \
    "$binary" "$inputs" --group-size 64 --streams 1 2 4 4 1
```
