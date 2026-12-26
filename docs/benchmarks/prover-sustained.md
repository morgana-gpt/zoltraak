# Sustained zkEVM proving on two ZisK blocks

With a warm key and reusable prover workspace, the pipeline processed
**81,610,080 gas in 32.455 s**, or **2.515 Mgas/s** including verification.
It averaged **2.582 Mgas/s** when subtracting only local verification.
Each timed pass included both mainnet blocks below, three times in total.
The host was an AMD EPYC 7443P with 24 LeanVM workers, 12 Rayon threads
and 48 witness workers. Both generated witnesses were built at optimization
level 3 with 256 codegen units. These worker pools run in different stages.

## Whole pipeline

| Block | Gas per block | Fresh s | Fresh Mgas/s | Reuse s | Reuse Mgas/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| 25,229,957 | 9,768,139 | 3.394 | 2.878 | 3.323 | 2.939 |
| 24,697,070 | 17,435,221 | 7.703 | 2.264 | 7.495 | 2.326 |
| Both per pass | 27,203,360 | 11.097 | 2.451 | 10.818 | 2.515 |

The [16 pipeline observations](prover-sustained.csv) are in seconds. Each mode
uses the same key. The timer starts at execution on the decoded input and
includes witness generation, packing, proving, local verification and release
of the witness. It excludes key setup, input decoding, file access,
serialization and comparison to the reference. A local benchmark adapter
retained the witness until verification finished. The fresh mode allocates
prover scratch on each call. Reuse passes one workspace across blocks. Trial
zero warmed each configuration. The order of modes reversed on each pass.
The table reports mean time and total gas divided by total elapsed time.
All 16 results verified against the expected block hashes and matched the
saved proof, counts and packing header byte for byte.

## Alternating builds with the same witness

In a separate run we kept both prepared keys resident and shared one
optimized witness per input. Each call used fresh prover scratch. Six
measured pairs per case alternated which build ran first after a warm-up
pair. [All 98 replays](prover-paired.csv) verified and matched the same
reference bytes. On the mainnet blocks the prover alone processed
163,220,160 gas in 58.550 s before and 53.890 s after, for **2.788 to
3.029 Mgas/s** or **8.6% more throughput**. Compare builds within this
run. Memory residency and background traffic differ from the pipeline run.

The table gives medians in milliseconds, before → after. Nested timers
overlap. In particular, GKR is included in Mul256 reduction, and
normalization runs inside the common quadratic layer.

| Case | Gas | Prover | Mul256 reduction | GKR | Contraction | Normalization |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 25,229,957 | 9,768,139 | 3,262 → 3,093 | 833 → 739 | 622 → 530 | 170 → 143 | 85 → 37 |
| 24,697,070 | 17,435,221 | 6,785 → 6,064 | 1,917 → 1,705 | 1,465 → 1,254 | 223 → 192 | 191 → 70 |
| Osaka 1348 | 116,540 | 215 → 184 | 17 → 16 | 12 → 12 | 123 → 91 | 1 → 1 |
| Osaka 1346 | 116,624 | 216 → 183 | 17 → 16 | 12 → 12 | 124 → 90 | 1 → 1 |
| Osaka 1347 | 116,624 | 214 → 182 | 17 → 17 | 12 → 12 | 123 → 90 | 1 → 1 |
| Osaka 0 | 26,011 | 214 → 184 | 17 → 16 | 12 → 12 | 122 → 89 | 1 → 1 |
| Osaka 1 | 26,011 | 210 → 178 | 17 → 17 | 12 → 12 | 123 → 90 | 1 → 1 |

The baseline was the prover in 830fb3e. Four changes ran together in d247a09.

- [bitz/src/gkr.rs:103–120](https://github.com/morgana-gpt/zoltraak/blob/d247a09360fc819330b7d3b014e8411e203b1187/bitz/src/gkr.rs#L103-L120) and
  [bitz/src/gkr.rs:602–650](https://github.com/morgana-gpt/zoltraak/blob/d247a09360fc819330b7d3b014e8411e203b1187/bitz/src/gkr.rs#L602-L650)
  bind one extra variable before expanding each of the three lookup layers
  when the active child buffer reaches 256 MiB. Dense writes fall from N/8
  to N/16 elements per layer. The scratch capacity stays unchanged.
- [src/verifier/prover/rs64.rs:439–490](https://github.com/morgana-gpt/zoltraak/blob/d247a09360fc819330b7d3b014e8411e203b1187/src/verifier/prover/rs64.rs#L439-L490)
  splits long uneven normalization work into blocks of 16,384 words.
- [src/verifier/prover/open/columns.rs:39–65](https://github.com/morgana-gpt/zoltraak/blob/d247a09360fc819330b7d3b014e8411e203b1187/src/verifier/prover/open/columns.rs#L39-L65)
  and [src/verifier/prover/open/columns.rs:189–213](https://github.com/morgana-gpt/zoltraak/blob/d247a09360fc819330b7d3b014e8411e203b1187/src/verifier/prover/open/columns.rs#L189-L213)
  defer columns without witness or support until the shared point is known.
  [src/verifier/prover/open/columns.rs:94–111](https://github.com/morgana-gpt/zoltraak/blob/d247a09360fc819330b7d3b014e8411e203b1187/src/verifier/prover/open/columns.rs#L94-L111)
  also reuses the even terms of the first dot product.
- [bitz/src/mul.rs:132–155](https://github.com/morgana-gpt/zoltraak/blob/d247a09360fc819330b7d3b014e8411e203b1187/bitz/src/mul.rs#L132-L155)
  distributes the zero check for large suffixes across lanes.

## Padding boundaries

The [four-worker microbenchmark](bitz-padding.csv) records milliseconds
and scratch bytes for dense products. Each order and size has a warm-up
at trial zero. The baseline has 12 measured trials per count across two
orders. The parallel check has six per count. Entries are medians.

| Live | Gather and check ms | Three MLEs ms | Outer call ms | Scratch MiB |
| ---: | ---: | ---: | ---: | ---: |
| 65,536 | <0.001 | 4.912 | 5.603 | 128 |
| 65,537 | 2.223 | 4.932 | 10.220 | 132 |
| 262,144 | <0.001 | 16.736 | 19.222 | 512 |
| 262,145 | 16.864 | 17.297 | 60.257 | 520 |

The outer call accounted for the largest measured increase at both
boundaries. [bitz/src/mul.rs:163–204](https://github.com/morgana-gpt/zoltraak/blob/d247a09360fc819330b7d3b014e8411e203b1187/bitz/src/mul.rs#L163-L204)
builds padded tables for that call. GKR scratch grew only slightly.
At 262,145 live products the parallel check cut the validation of the
zero suffix alone from 10.683 to 2.971 ms. The whole-proof timings were
noisy, so this microbenchmark supports a claim about that check only.
