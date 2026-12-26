# BitZ leaf rounds and batch preparation

This isolates the first change to the leaf rounds. It compares BitZ at
`211434ede91f4a8472cd90d1d9f6dd19ed33c222` and
`96f454b0b391435af81fe8131986d1736b615336`. See the
[prover measurements](prover-priorities.md) for the later combined changes.

## Isolated Mul256 proofs

The comparison uses a 24-core AMD EPYC 7443P, native CPU instructions,
12 Rayon workers, release optimization, 16 codegen units and LTO disabled.
The baseline has the [parallel first writes](bitz-blocks.md#scratch-allocation-experiment).
Each process ran two trials per size, using a fresh workspace per trial.
The order was baseline, updated, updated, baseline. Every proof was
verified. Median prover intervals exclude verification, input construction
and releasing the workspace.

| Live products | Baseline ms | Updated ms | Time saved |
| ---: | ---: | ---: | ---: |
| 1,024 | 11.654 | 8.976 | 23.0% |
| 3,249 | 19.062 | 15.781 | 17.2% |
| 65,536 | 233.395 | 161.803 | 30.7% |
| 415,112 | 1,424.491 | 996.032 | 30.1% |
| 1,019,601 | 3,258.143 | 2,224.191 | 31.7% |

A separate run of just 1,019,601 products measured peak resident memory
for the isolated process. The median of two fresh processes per version
fell from **8.13 to 4.24 GiB**. This includes the input and other buffers.
The full block prover also holds the witness, key and commitment data.

Use the following commands in each checkout. The first size of 1 also
initializes the worker pools and is omitted from the table.

```sh
export RUSTFLAGS="-C target-cpu=native" RAYON_NUM_THREADS=12
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo build --release --locked --manifest-path bitz/Cargo.toml --example mul_cost
exe="${CARGO_TARGET_DIR:-bitz/target}/release/examples/mul_cost"
"$exe" 2 1 1024 3249 65536 415112 1019601
/usr/bin/time -f '%M KiB' "$exe" 1 1019601
```

## What changed

Four leaf bits select one of sixteen entries in a table shared by all
columns. After the first challenge the prover replaces each table entry
with the product of two interpolated values. Each side can be read alone
by masking out the other pair of bits, which makes its value one.
The second round can then use the same two-table calculation as the
preceding tree layer. This delays expanding the leaf values by one round
and halves scratch space from 8 to 4 KiB per rounded product.
See [bitz/src/gkr.rs:423-437](https://github.com/morgana-gpt/zoltraak/blob/96f454b0b391435af81fe8131986d1736b615336/bitz/src/gkr.rs#L423-L437)
and [bitz/src/gkr.rs:578-620](https://github.com/morgana-gpt/zoltraak/blob/96f454b0b391435af81fe8131986d1736b615336/bitz/src/gkr.rs#L578-L620).

The transpose assigns disjoint output rows to workers.
Large copies also split by destination. Prime-field preparation and
product checks use the existing dedicated pool under the modulus lock.
See [bitz/src/matrix.rs:116-161](https://github.com/morgana-gpt/zoltraak/blob/96f454b0b391435af81fe8131986d1736b615336/bitz/src/matrix.rs#L116-L161),
[bitz/src/mul.rs:73-125](https://github.com/morgana-gpt/zoltraak/blob/96f454b0b391435af81fe8131986d1736b615336/bitz/src/mul.rs#L73-L125)
and [bitz/src/mul.rs:155-216](https://github.com/morgana-gpt/zoltraak/blob/96f454b0b391435af81fe8131986d1736b615336/bitz/src/mul.rs#L155-L216).

The [expanded reference test](https://github.com/morgana-gpt/zoltraak/blob/96f454b0b391435af81fe8131986d1736b615336/bitz/src/gkr.rs#L1155-L1214)
checks the entire leaf transcript and terminal claim, including zero
coordinates and missing columns. A separate comparison of 30 batches of
random full-width operands at one and twelve workers produced identical
proof bytes and opening queries across versions. Each verifier accepted
the other version’s proofs. The updated prover rejected every batch after
one bit of the product was flipped.
