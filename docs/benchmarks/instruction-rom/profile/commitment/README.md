# Tiling, commitment and permutation sources

[Phase times](timing.csv) · [Bit counts and denominators](coverage.csv) · [By block](by-block.csv) · [By component family](families.csv)

On the [15 compact ROM blocks](../../data/inputs.csv), the initial WHIR commitment took **3.45–3.57 times as long as initial tiling**. The permutation maps read **137,908,086,197 distinct bits** out of 183,811,178,496 bits supplied to WHIR, or **75.03%**. The prover commits the packed witness once. The generated left and right tuple arrays contribute **zero additional columns** to that commitment.

## Phase times

Seconds per pass over 445,399,117 gas on one AMD EPYC 7443P. Each row averages four timed passes over the same blocks. The first number in each percentage pair is tiling. The second is commitment.

| Cores/workers | Initial tiling | Commitment | Share of those two | Share of witness + proof | PCS opening |
|---|---:|---:|---:|---:|---:|
| 4/4 | 12.41 s | 42.76 s | 22.49% / 77.51% | 5.85% / 20.15% | 41.62 s |
| 12/12 | 4.75 s | 16.45 s | 22.42% / 77.58% | 4.96% / 17.15% | 15.31 s |
| 24/24 | 2.97 s | 10.58 s | 21.92% / 78.08% | 4.13% / 14.72% | 9.18 s |
| 24/12 | 2.97 s | 10.61 s | 21.87% / 78.13% | 4.15% / 14.81% | 9.43 s |

The timings use the [recorded trials](../../data/current-trials.csv) with warm-ups excluded. Each share divides summed times. The witness and proof interval ends before verification. Initial tiling reduces claims for the PCS opening. Block packing, scatter, universal contraction and the PCS opening have their own timers in [the timing table](timing.csv). For example, at 24/24, packing took 1.83 s and universal contraction took 1.41 s.

## Where the source bits go

| Use | Distinct bits | Share of WHIR input |
|---|---:|---:|
| Left only | 50,356,702,435 | 27.40% |
| Both sides | 37,252,593,286 | 20.27% |
| Right only | 50,298,790,476 | 27.36% |
| Neither side, including padding | 45,903,092,299 | 24.97% |

Left reads 87,609,295,721 bits (47.66%) and right reads 87,551,383,762 (47.63%). Subtract their intersection once to get the union. A bit counts once even if many tuples use it. At word granularity, 2,316,660,864 of 2,872,049,664 input words contain at least one such source (80.66%).

A second partition of those 137,908,086,197 bits shows how often other parts of the proof use the same sources. Each percentage below still uses the **full WHIR input** as its denominator.

| Kind of source used in a tuple | Bits | Share of WHIR input |
|---|---:|---:|
| Also read directly by ordinary A/B/C gate maps | 67,893,200,255 | 36.94% |
| Dedicated Keccak and Mul256 ports | 25,875,311,232 | 14.08% |
| Ordinary sources without a direct A/B/C reference | 44,139,574,710 | 24.01% |

The last row includes 7.81 billion bits from trie components and 7.74 billion from instruction ROM and jumps. These are the two largest [family contributions](families.csv) to that row. A source may be essential to consistency between components even if no ordinary gate reads it directly. The bit counts alone cannot establish a removable fraction of commitment time.

## Counting and checks

- **Source positions.** For each component, take the union of witness coordinates with a nonzero coefficient in the left or right map. Multiply by the invocation count in each verified proof. Include the fixed right ports of Keccak and Mul256. The committed Keccak midpoint stays outside the port. This measurement is independent of the actual zero or one at each coordinate. Declared tuple widths include tags, constants and repeated uses and can also combine several inputs into one output bit.
- **Padding.** The [compiled widths](../blocks.csv) total 179,878,758,789 bits (76.67% covered). Rounding each component frame to whole words yields 182,258,831,936 bits (75.67%). Rounding each block to whole WHIR lanes gives 183,811,178,496 bits (75.03%). This last measure counts the input before encoding and excludes the implicit zero lanes. Coverage ranges from 72.79% on block 24,628,590 to 78.84% on block 26,235,168.
- **Reproduction.** Set `EVM_BLOCK_CAPTURE_DIR` to a new directory in the [benchmark run](../../README.md#build-and-measurements) to capture program statistics and proof JSON. Multiply each component's send, receive and union counts by its proof count. The intersection is left + right − union. For these blocks, the stack logarithm equals the header word logarithm, from 26 through 29. There are 64 lanes in a full stack. Each written lane thus contains `2^word_bits` bits. Multiply that by the lane count in the proof's last byte for the actual WHIR input length.
- **Cross-checks.** Each of the 15 proof files matched its published hash and passed verification twice. The sum of the tile sizes for every component matched its word-rounded width times its count. Each final lane count matched the rounded tile total. The source counts agree with the [existing per-block profile](../blocks.csv) and the [physical components](../shapes.csv). A fresh 12-core replay of block 26,235,156 reproduced the proof and program statistics byte for byte.

## Measurement sources

| Step | Implementation |
|---|---|
| Capture | [examples/evm_block/examples/prove_cost.rs:16-23](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/examples/evm_block/examples/prove_cost.rs#L16-L23) · [examples/evm_block/src/lib.rs:154-203](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/examples/evm_block/src/lib.rs#L154-L203) |
| Distinct sources and shared gates | [src/verifier/stats/channels.rs:10-31](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/stats/channels.rs#L10-L31) · [src/verifier/stats/channels.rs:63-136](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/stats/channels.rs#L63-L136) |
| Packing and tuple reads | [examples/evm_block/src/lib.rs:279-294](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/examples/evm_block/src/lib.rs#L279-L294) · [src/verifier/prover/generated.rs:319-345](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/generated.rs#L319-L345) |
| Tile sizes and stack | [src/verifier/prover/pack.rs:289-303](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/pack.rs#L289-L303) · [src/verifier/shape.rs:307-315](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/shape.rs#L307-L315) |
| Commitment and lane count | [src/verifier/prover/mod.rs:160-184](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/mod.rs#L160-L184) · [src/verifier/prover/mod.rs:224-234](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/mod.rs#L224-L234) |
| Universal contraction, tiling and opening | [src/verifier/prover/mod.rs:198-223](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/mod.rs#L198-L223) |
