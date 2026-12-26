# Monolithic prover update

The optimized prover was faster in all 12 matched mainnet trials.
At a fixed 12-core budget it processed **2.679 Mgas/s**, up from
**2.565 Mgas/s**. Including packing gives **2.623 vs 2.455 Mgas/s**.
One block still produces one proof. The RCS program, verification
algorithm and proof format are unchanged.

## Matched proofs

The [paired replay data](prover-monolithic.csv) compare f045325 to the
prover at e3e20f4. Each build kept its own key and reusable workspace.
Both consumed the same optimized witness per case. A warm-up pair
preceded six measured pairs, alternating which build ran first. The
benchmark ran both builds in one process, with two keys resident.
All 98 proofs verified and matched the saved proof, counts and packing
header byte for byte. The static component sizes and layouts also matched.

The table gives medians in milliseconds. Prover time excludes packing,
witness generation, verification and serialization.

| Block or Osaka case | Execution gas | Packing before → after | Prover before → after |
| --- | ---: | ---: | ---: |
| 25,229,957 | 9,768,139 | 119.99 → 63.99 | 3,323.38 → 3,217.49 |
| 24,697,070 | 17,435,221 | 359.05 → 152.43 | 7,299.45 → 7,115.18 |
| 1348 | 116,540 | 1.43 → 0.97 | 179.05 → 173.58 |
| 1346 | 116,624 | 1.44 → 0.92 | 183.84 → 179.60 |
| 1347 | 116,624 | 1.42 → 0.95 | 180.50 → 176.78 |
| 0 | 26,011 | 1.45 → 1.13 | 182.88 → 179.34 |
| 1 | 26,011 | 1.45 → 1.08 | 176.54 → 170.86 |

Both mainnet block headers specify a **60,000,000 gas limit**. Block
25,229,957 used 9,768,139 gas and 24,697,070 used 17,435,221, totaling
27,203,360 per pass. Six measured passes per build give a cumulative
**163,220,160 gas across 12 replays**.
Throughput divides the cumulative gas by the corresponding elapsed time
in the table below. Warm-ups and Osaka vectors are excluded. Timers nest,
so the Mul256 reduction already includes GKR.
The final column counts pairs in which the updated build was faster.

| Interval | Before s | After s | Faster pairs |
| --- | ---: | ---: | ---: |
| Packing | 2.859 | 1.298 | 12/12 |
| Prover | 63.625 | 60.928 | 12/12 |
| Mul256 reduction | 11.869 | 11.176 | 12/12 |
| GKR | 9.875 | 9.857 | 6/12 |
| Common quadratic | 16.752 | 16.173 | 11/12 |
| Universal contraction | 2.410 | 1.670 | 12/12 |
| PCS opening | 18.785 | 18.278 | 4/12 |
| Verification | 1.723 | 1.787 | 10/12 |

Packing saved 54.6% of its own time. Inside the prover, the most
consistent gains came from contraction and Mul256. The PCS opening
code was unchanged and only four pairs improved there. The increase
in total verification time was concentrated in two trials. The shared
prime-field pool also serves verification and can now use up to 12
workers. Treat the aggregate gain as a measurement of the combination,
including run-to-run variability.

## Fresh witnesses and sustained signatures

### Fresh witnesses with one resident key

The [12-core run](prover-monolithic-pipeline.csv) used 12 workers each
for LeanVM, Rayon and witness generation. The [24-core run](prover-monolithic-wide.csv)
used 24 LeanVM, 12 Rayon and 48 witness workers. These pools share cores.
Each run warmed up once, then executed three passes over the two mainnet
blocks and Osaka cases 1346 and 0. All 32 proofs, including the warm-ups,
verified locally and matched the saved results byte for byte.

A timed replay starts after input decoding and includes optimized witness
generation, packing, proving, local verification and witness cleanup.
Key setup, file I/O and proof serialization are excluded. Each row below
shows mean seconds per replay on f045325. The combined row gives seconds
per pass over both mainnet blocks. Each pass represents 27,203,360 gas,
for 81,610,080 cumulative gas per worker configuration over three passes.
Rates use total execution gas divided by total time.

| Cores | Block | Witness s | Pack s | Prove s | Verify s | Pipeline s | Verified Mgas/s |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 12 | 25,229,957 | 1.068 | 0.078 | 2.212 | 0.133 | 3.716 | 2.628 |
| 12 | 24,697,070 | 2.198 | 0.184 | 5.344 | 0.138 | 8.416 | 2.072 |
| 12 | Both | 3.266 | 0.262 | 7.556 | 0.271 | 12.132 | 2.242 |
| 24 | 25,229,957 | 0.944 | 0.072 | 2.094 | 0.137 | 3.485 | 2.803 |
| 24 | 24,697,070 | 2.057 | 0.174 | 4.609 | 0.139 | 7.531 | 2.315 |
| 24 | Both | 3.001 | 0.246 | 6.703 | 0.276 | 11.016 | 2.469 |

Subtracting the local verification timer gives 2.294 Mgas/s on 12 cores
and 2.533 Mgas/s on 24. The paired benchmark holds two keys in memory
and alternates builds. Use those pairs to estimate the change in prover
time and the separate single-key runs to estimate pipeline throughput.

### Standalone signature stream

On 12 physical cores, each build ran [24 consecutive proofs](prover-monolithic-signatures.csv)
of 64 SHA-256 and P-256 pairs after one warm-up proof. The 1,536 inputs
were identical across builds. All proofs verified locally. For each batch, both builds
reported the same Mul256 count and proof length. Each measured stream
produced 7,490,152 bytes. We did not compare the signature proofs byte
for byte.

| Build | Wall time, ms | Verified signatures/s | Mean prover ms per proof |
| --- | ---: | ---: | ---: |
| e3e20f4 | 25,816.253 | 59.497 | 816.28 |
| f045325 | 25,418.758 | 60.428 | 797.89 |

The 1.6% difference comes from one warmed stream per build. It needs
more runs to distinguish the improvement from measurement noise.

## Implementation and checks

- [bitz/src/mul.rs:48–70](https://github.com/morgana-gpt/zoltraak/blob/f045325d29dadd40990e2f45183a85b7e6c3b875/bitz/src/mul.rs#L48-L70) and
  [bitz/src/mul.rs:162–195](https://github.com/morgana-gpt/zoltraak/blob/f045325d29dadd40990e2f45183a85b7e6c3b875/bitz/src/mul.rs#L162-L195) raise the
  private pool ceiling from four to twelve workers, expose shorter
  jobs and build the three existing tables concurrently. Starting
  with the high word pair avoids multiplying a zero accumulator.
- [src/verifier/prover/pack.rs:73–143](https://github.com/morgana-gpt/zoltraak/blob/f045325d29dadd40990e2f45183a85b7e6c3b875/src/verifier/prover/pack.rs#L73-L143)
  reads component rows directly at a fixed stride. There is no slice
  descriptor per invocation on this path. [src/verifier/prover/pack.rs:300–343](https://github.com/morgana-gpt/zoltraak/blob/f045325d29dadd40990e2f45183a85b7e6c3b875/src/verifier/prover/pack.rs#L300-L343)
  shares tall word columns between workers in 8,192-word pieces and
  schedules small tiles first. The bit transpose keeps complete columns.
- [src/verifier/prover/cubic.rs:21–33](https://github.com/morgana-gpt/zoltraak/blob/f045325d29dadd40990e2f45183a85b7e6c3b875/src/verifier/prover/cubic.rs#L21-L33)
  schedules short rows first, preserving the row index for weighting.
  [src/verifier/prover/cubic.rs:127–157](https://github.com/morgana-gpt/zoltraak/blob/f045325d29dadd40990e2f45183a85b7e6c3b875/src/verifier/prover/cubic.rs#L127-L157)
  handles complete pairs together and the partial pair separately.
- [src/verifier/prover/tables.rs:486–567](https://github.com/morgana-gpt/zoltraak/blob/f045325d29dadd40990e2f45183a85b7e6c3b875/src/verifier/prover/tables.rs#L486-L567)
  groups eight frames per byte column for the existing bit fold,
  skips zero groups and uses a shorter table for up to 64 rows.

The [focused data](prover-monolithic-kernels.csv) report milliseconds.
The packing check used synthetic words with the recorded component
widths and counts, matching every word and header. Its medians use four
timed observations per build. The Mul256 checks used 12 warm proofs
per size per build and a separate instrumented run with ten measured
prime-phase observations. Trial 0 is the warm-up in each run.

| Live products | Prime phase before → after, ms | Full Mul256 before → after, ms |
| ---: | ---: | ---: |
| 12,806 | 5.02 → 3.33 | 30.66 → 29.21 |
| 204,678 | 47.83 → 28.12 | 304.87 → 282.80 |
| 415,112 | 94.56 → 54.50 | 617.13 → 570.54 |
| 1,019,601 | 185.22 → 85.75 | 1,374.08 → 1,316.67 |

These are separate synthetic measurements on 12 physical cores. The
prime-phase savings overlap the full reduction. The [Mul256 benchmark](https://github.com/morgana-gpt/zoltraak/blob/f045325d29dadd40990e2f45183a85b7e6c3b875/bitz/examples/mul_cost.rs#L28-L74)
supports repeated proofs with scratch reuse. Local instrumentation
for the isolated prime phase, packing check and alternating builds
is unpublished.

The host used an AMD EPYC 7443P and Rust nightly 2026-12-09, native CPU
instructions, optimization level 3, 16 codegen units and no cross-crate
LTO. The optimized block witnesses use 256 codegen units and the standalone
precompile witnesses use 128. The primary runs pinned each process to 12
physical cores. The wider run used all 24 physical cores and their SMT
siblings. Other activity could affect shared memory bandwidth. These
timings do not establish performance on other architectures.

The release suite passed 196 tests. Ten BitZ tests passed with one
and twelve Rayon workers. The build with the recursion and xmss-root
features also passed a release check. The [earlier scaling report](prover-scaling.md)
uses the previous build and a different benchmark schedule.
