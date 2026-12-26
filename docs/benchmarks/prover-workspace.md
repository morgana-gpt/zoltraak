# Prover throughput and Mul256 attribution

Across two ZisK mainnet blocks with **27,203,360 execution gas**, the
default prover went from **3.090 to 3.785 Mgas/s** in a paired replay.
That is 18.4% less prover time and 22.5% higher throughput. A caller
retaining scratch across proofs reached **3.859 Mgas/s**. Proving starts
after witness generation and packing and ends before verification.

## Optimized witness generation

**2.061 Mgas/s** is the measured rate from a decoded block to a locally
verified proof. Removing only the local verification interval gives
**2.126 Mgas/s**, including witness cleanup. Proving alone in this run
reached **3.242 Mgas/s**. The difference from the paired prover rate
above reflects separate runs with freshly generated witnesses.

Both generated witness crates used optimization level 3 and 256 codegen
units. The sum of the mainnet witness medians fell to **3.298 seconds**.
The earlier run recorded 116.421 seconds with those crates at level 0.
The optimized measurements supersede estimates based on that build.

| Block or vector | Gas used | Witness s | Prover s | Prover Mgas/s | Pipeline s | Pipeline Mgas/s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 25,229,957 | 9,768,139 | 1.156 | 2.661 | 3.672 | 4.388 | 2.226 |
| 24,697,070 | 17,435,221 | 2.142 | 5.729 | 3.043 | 8.810 | 1.979 |
| Mainnet total | 27,203,360 | 3.298 | 8.390 | 3.242 | 13.198 | 2.061 |
| vector1348 | 116,540 | 0.010 | 0.211 | 0.551 | 0.314 | 0.371 |
| vector1346 | 116,624 | 0.010 | 0.213 | 0.548 | 0.315 | 0.370 |
| vector1347 | 116,624 | 0.010 | 0.211 | 0.554 | 0.313 | 0.373 |
| vector0 | 26,011 | 0.010 | 0.212 | 0.123 | 0.314 | 0.083 |
| vector1 | 26,011 | 0.010 | 0.206 | 0.126 | 0.307 | 0.085 |

Each [pipeline sample](prover-pipeline.csv) times the default proving
call with one prepared key. It starts after reading and decoding the
block and ends when the call returns. It includes execution, witness
generation, statement construction, packing, proving, releasing the
witness and checking the proof locally. It excludes key construction
(42.45 s once), serialization and comparison to the saved proof. The
[stage boundaries](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/examples/evm_block/src/lib.rs#L178-L225)
put witness cleanup between proving and verification. The CSV records
seconds and raw proof bytes.

The host used 24 LeanVM workers, 12 Rayon threads and 48 witness workers.
The seven inputs ran in alternating order with one warm-up and three
measured trials each. All 28 proofs verified against both headers and
matched the saved proofs, counts and packing headers byte for byte.
The table uses per-block medians and sums them for the two mainnet blocks.
Pipeline ranges were 4.109–4.883 s and 8.686–9.904 s. Each column has
its own median, so the columns need not add up. To exclude verification,
subtract its duration within each trial before taking medians.

## How much Mul256 work comes from ECDSA?

Of 1,434,713 live multiplications, **1,311,512 (91.41%)** belonged to
secp256k1 recovery. Transaction signatures alone used 1,206,232 (84.07%).
This measures the frequency of calls. The time attributable to each
source also depends on padding, shared stages and the other inputs.

| Block | Gas used | Source | Recoveries | Mul256 calls | Share of all Mul256 |
| --- | ---: | --- | ---: | ---: | ---: |
| 25,229,957 | 9,768,139 | Transaction | 107 | 342,312 | 82.46% |
| | | Authorization | 6 | 19,216 | 4.63% |
| | | ECRECOVER | 15 | 47,664 | 11.48% |
| | | All recovery | 128 | 409,192 / 415,112 | 98.57% |
| 24,697,070 | 17,435,221 | Transaction | 270 | 863,920 | 84.73% |
| | | Authorization | 2 | 6,356 | 0.62% |
| | | ECRECOVER | 10 | 32,044 | 3.14% |
| | | All recovery | 282 | 902,320 / 1,019,601 | 88.50% |

The [replay tool](https://github.com/morgana-gpt/zoltraak/blob/da114d45ce638c10d6ece3467f031a31d235a8b0/examples/evm_block/examples/signature_cost.rs#L48-L110)
checks every physical component count against the saved proof. It reruns
each recovery on its original inputs and matches its complete sequence
of WG1 records, including advice, to a disjoint range in the block. All
410 sequences matched. This separates recovery from other users of the
same curve components, including BN254 on the larger block. There were
no P256VERIFY calls on either block. The five small vectors each used
99.47–99.51% of their multiplications for a single transaction signature.

Supply matching program statistics, inputs and an already verified proof
from the [block replay](bitz-blocks.md#replay). The diagnostic replays WG1
without generating another proof.

```sh
cargo run --release --locked --manifest-path examples/evm_block/Cargo.toml \
  --features timings --example signature_cost -- \
  "$out/components.json" "$block" "$witness" "$out/proof.json"
```

## Paired prover measurements

A is the starting prover at `d4e885d3337955409ba1d834aedc8c3391a49589`.
B and C use `d9b44330f6e71a3f16e20c7cd39f9d5d2ab99866`.
B creates fresh scratch for each proof. C passes one workspace across the
entire run. Both use the same key and verifier. The starting version was
remeasured in the same process as B and C, so its times can differ from
the [previous run](prover-priorities.md).

| Block or vector | Gas used | Prover s, A → B → C | Prover Mgas/s, A → B → C |
| --- | ---: | ---: | ---: |
| 25,229,957 | 9,768,139 | 2.850 → 2.443 → 2.322 | 3.427 → 3.998 → 4.207 |
| 24,697,070 | 17,435,221 | 5.953 → 4.744 → 4.728 | 2.929 → 3.675 → 3.688 |
| Mainnet total | 27,203,360 | 8.803 → 7.188 → 7.050 | 3.090 → 3.785 → 3.859 |
| vector1348 | 116,540 | 0.171 → 0.168 → 0.169 | 0.682 → 0.693 → 0.690 |
| vector1346 | 116,624 | 0.170 → 0.168 → 0.167 | 0.687 → 0.695 → 0.698 |
| vector1347 | 116,624 | 0.171 → 0.168 → 0.167 | 0.683 → 0.694 → 0.697 |
| vector0 | 26,011 | 0.170 → 0.168 → 0.167 | 0.153 → 0.155 → 0.156 |
| vector1 | 26,011 | 0.169 → 0.167 → 0.167 | 0.153 → 0.155 → 0.155 |

Gas is the execution gas used from each RLP header after checking the
parent and child hashes, excluding blob gas. Mgas/s divides that gas by
seconds and by one million. Aggregate rates use total gas divided by
the sum of the two block medians. The five vectors are excluded from the
mainnet total.

### Where the time went

See the [RS64 and Flock comparison](rs64-flock.md) for the Boolean R1CS
measurements inside the common quadratic layer.

The BitZ IOP is inside the Mul256 reduction. GKR and its scratch timer
are nested further inside. Packing and verification are outside the
prover. The scratch timer measures allocation and initialization. It
excludes the later release, which is inside the full reduction.

| Seconds | 25,229,957, A → B → C | 24,697,070, A → B → C |
| --- | ---: | ---: |
| Prover | 2.850 → 2.443 → 2.322 | 5.953 → 4.744 → 4.728 |
| Mul256 reduction | 1.058 → 0.833 → 0.698 | 2.510 → 1.619 → 1.563 |
| BitZ IOP | 0.880 → 0.734 → 0.686 | 2.088 → 1.586 → 1.542 |
| GKR | 0.790 → 0.624 → 0.574 | 1.867 → 1.399 → 1.352 |
| Scratch initialization | 0.092 → 0.048 → 0.000 | 0.223 → 0.052 → 0.000 |
| Common quadratic layer | 0.703 → 0.551 → 0.557 | 1.482 → 1.157 → 1.185 |
| Initial tiling | 0.187 → 0.152 → 0.149 | 0.245 → 0.242 → 0.242 |
| Commitment | 0.269 → 0.268 → 0.269 | 0.568 → 0.566 → 0.557 |
| PCS opening | 0.406 → 0.406 → 0.404 | 0.787 → 0.794 → 0.801 |
| Packing | 0.104 → 0.104 → 0.103 | 0.236 → 0.230 → 0.242 |
| Verification | 0.140 → 0.142 → 0.142 | 0.141 → 0.142 → 0.142 |

The two largest remaining prover stages are the Mul256 reduction
(34.1% on both blocks) and the common quadratic layer (22.5% and 24.4%).
The IOP alone accounts for 30.1% and 33.4%. Reuse saved another 5.0% of
prover time on the smaller block and 0.35% on the larger one. The latter
difference is within the run-to-run spread. Prefer the default when
memory is tight.

| Block | A range, s | B range, s | C range, s | First C, s | Witness, s |
| --- | ---: | ---: | ---: | ---: | ---: |
| 25,229,957 | 2.802–3.115 | 2.359–2.768 | 2.257–2.507 | 2.478 | 38.384 |
| 24,697,070 | 5.889–5.990 | 4.662–5.396 | 4.637–5.015 | 5.271 | 78.038 |

These ranges and the first C run are in seconds. That first run includes
growth from an empty or smaller allocation. The witness in this paired
experiment was generated once per input with both generated crates at
optimization level 0. It was shared by all modes and excluded from the
prover intervals.

The [147 trials](prover-replay.csv) include a warm-up for each mode
(trial 0) followed by all six permutations of A, B and C. The table
uses the median of the six measured trials for each input and mode.
The recorded witness time is repeated for each trial of the same input.
All proofs were checked against both expected hashes and compared
byte for byte with an independently saved proof, including the packing
header and execution counts. The five small cases are three beacon-root
vectors and two CLZ vectors with mainnet timestamps. See the
[input provenance](bitz-blocks.md#block-measurements).

The host was a 24-core EPYC 7443P with 24 LeanVM workers, 12 Rayon
threads and 48 witness workers. Release builds used native CPU
instructions, 16 codegen units for the prover and no cross-crate LTO. Other builds
overlapped part of the small-vector runs. Treat small deltas as noise.

The verifier, DSL and RCS program were unchanged. Every component’s
statistics and layout matched. The 1,038 components still have 10,919,724
witness bits, 15,746,189 I/O bits, 5,129,399 Boolean targets and zero
field targets. V-SPARK has 703,274 distinct operations and a 14,768,936
byte description.

### Local cost model

The [new fit](prover-refit.csv) combines the updated default prover’s
seven block medians with 28 standalone medians (three trials each).
The standalone run overlapped compilation. With both mainnet blocks
held out, the seven-factor fit with separate intercepts overestimated
them by 27.1% and 47.2%. Holding one out at a time gave −12.6% and
+15.7%. Use direct timings to estimate the IOP share, especially near
padding boundaries.

```sh
python3 scripts/fit_prover_cost.py docs/benchmarks/prover-refit.csv --offsets --holdout 25229957 --holdout 24697070
```

## Memory and input sensitivity

The [GKR scratch buffer](https://github.com/morgana-gpt/zoltraak/blob/d9b44330f6e71a3f16e20c7cd39f9d5d2ab99866/bitz/src/gkr.rs#L40-L66)
now uses 2 KiB per product rounded to a whole column group. The prover
[binds three leaf coordinates](https://github.com/morgana-gpt/zoltraak/blob/d9b44330f6e71a3f16e20c7cd39f9d5d2ab99866/bitz/src/gkr.rs#L595-L663)
before writing the remaining eighth of the values. A larger batch
releases the previous buffer before allocating the new one.

| Block | Live products | Rounded | Earlier MiB | Updated MiB |
| --- | ---: | ---: | ---: | ---: |
| 25,229,957 | 415,112 | 417,792 | 1,632 | 816 |
| 24,697,070 | 1,019,601 | 1,019,904 | 3,984 | 1,992 |

These figures cover GKR scratch alone. For a fresh proof the number of
rounded products cannot exceed the next power of two. This bounds the
scratch request below 4 KiB per live product, independent of operand
values. At 131,072 dense products, a separate single-process measurement
of the isolated reduction saw peak RSS fall from 592 to 336 MiB.

The default releases scratch during proving. The optional
[ProverWorkspace](https://github.com/morgana-gpt/zoltraak/blob/d9b44330f6e71a3f16e20c7cd39f9d5d2ab99866/src/verifier/prover/mod.rs#L41-L82)
holds the largest allocation across calls, including while later stages
run. A stream that processes the second block keeps 1,992 MiB even on the
smallest subsequent vector. Unused capacity can contain data from earlier
witnesses. Use one workspace per sequential proof stream and drop it to
release the memory. The amount scales with concurrent streams.

### Standalone checks

The nested BitZ proof was measured with fresh scratch on four pinned
cores. Each cell is a median of four verified trials, in milliseconds,
excluding release and verification. The builds ran in A B B A order,
with two trials per input per process. The shared host was also compiling
during these trials, so small differences are inconclusive.

| Products | Dense earlier → updated | Zero earlier → updated |
| ---: | ---: | ---: |
| 3,249 | 22.73 → 23.44 | 24.70 → 22.39 |
| 65,536 | 262.80 → 228.40 | 283.18 → 223.08 |
| 65,537 | 292.28 → 249.97 | 323.69 → 253.56 |
| 131,072 | 626.96 → 417.86 | 678.46 → 430.52 |

The smallest dense case was 3.1% slower. Going one above 65,536
products increased the updated dense time by 9.4%. Some work still
scales with the padded domain. The
[opening projection](https://github.com/morgana-gpt/zoltraak/blob/d9b44330f6e71a3f16e20c7cd39f9d5d2ab99866/src/verifier/prover/bitz_open.rs#L6-L70)
works on 16 adjacent words per column, skipping zeros and caching equal
rows. For 1,019,601 synthetic products that step alone took 63.56 → 27.04 ms
on dense inputs and 63.86 → 10.68 ms on one-limb inputs, measured over
13 alternating pairs on four pinned cores.

The second check measures the entire standalone prover after packing.
These are the means of two process medians per build in milliseconds,
with three verified trials per process on four pinned cores in A B B A order.

| Instances | Dense earlier → updated | Uniform earlier → updated |
| ---: | ---: | ---: |
| 4,096 | 43.35 → 41.78 | 31.03 → 25.62 |
| 4,097 | 33.37 → 29.34 | 47.26 → 43.09 |
| 65,536 | 275.56 → 249.31 | 230.65 → 186.33 |
| 131,071 | 512.44 → 471.92 | 436.18 → 350.96 |

[Gathering generated columns](https://github.com/morgana-gpt/zoltraak/blob/d9b44330f6e71a3f16e20c7cd39f9d5d2ab99866/src/verifier/prover/layer.rs#L35-L91)
uses 256-instance jobs for multi-group components. This improves locality
and can require up to 16 times as many job descriptors as 4,096-instance
jobs. [Uniform normalization](https://github.com/morgana-gpt/zoltraak/blob/d9b44330f6e71a3f16e20c7cd39f9d5d2ab99866/src/verifier/prover/rs64.rs#L419-L442)
combines weights before updating the buckets. If only the last word
differs, the prover can scan a column twice. Dense inputs lose the uniform
shortcut but still saved 7.9% at 131,071 instances, compared with 19.5%
for uniform inputs. The measurements cover these workloads only.

```sh
export RUSTFLAGS="-C target-cpu=native" RAYON_NUM_THREADS=4
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo run --release --locked --example prover_cost -- --stress 3 4096 4097 65536 131071
cargo run --release --locked --manifest-path bitz/Cargo.toml --example mul_cost -- --dense 2 3249 65536 65537 131072
cargo run --release --locked --manifest-path bitz/Cargo.toml --example mul_cost -- --zero 2 3249 65536 65537 131072
```

Pass `--reuse` as the first argument to either example to retain scratch.
The full prover benchmark warms up once per case in that mode. The BitZ
benchmark reports every trial, including initial allocation and growth.
