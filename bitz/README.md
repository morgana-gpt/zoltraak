# Mul256 in RCS

Register `rcs::dsl::build::custom::mul256` once and call
`let (low, high) = b.mul256(id!(mul256), a, b_word);` with two 256-bit
operands. A single custom constraint binds a × b = low + 2²⁵⁶ × high.
Both halves remain in the witness even when only the low half is used.
WG1 computes the product. WG2 writes 16 little-endian u64 lanes in the
order a, b, low, high. The fixed tuple prefixes these with zero and the
dense component index. Discovery uses the registry dispatch ID.

## Proof

The root crate enables `bitz` by default. A verifier-only build can choose
`--no-default-features --features bitz`. Keys containing Mul256 are rejected
when this feature is disabled. The verifier key binds the relation kind
and its port. Live Mul256 calls require native verification. Recursive
circuit verification of this reduction is unsupported and rejected.

The compact commitment stores only the live 1,024-bit instances. All calls
share one batch rounded up to the next power of two. The prover skips
whole identity groups in the product GKR. Its transcript must match a
dense proof including the zero suffix. The prime-field check uses a fresh
prime derived after the WHIR commitment and out-of-domain sampling.
The nested transcript reduces to a binary opening ordered by bit within
a word, instance and lane. The verifier weights the live subcubes by
their fixed instance coordinates and mixes the result into the same
tiling sumcheck and WHIR opening as the ordinary witness.

The prover binds three leaf coordinates in lookup tables. It writes
one eighth of the leaf values to the GKR workspace, which also holds
each higher layer in turn. Scratch takes 2 KiB per product after rounding
the live count up to whole groups of columns. Dense and padded layouts
use the same proof format.

By default RCS releases this scratch during each proof. Sequential
callers can retain it with `rcs::ProverWorkspace` and check the size
with `scratch_bytes()`. Storage grows to the largest batch seen and
may contain earlier witness data. Drop the workspace to free it.

The upstream dynamic field uses a process-global modulus. The prime work
uses a lock and a dedicated Rayon pool. Applications sharing that field
must coordinate modulus changes. The binary prover runs outside the lock.
This implementation targets little-endian machines. It has not undergone
an independent cryptographic audit.

## Checks

From the repository root run

```sh
cargo test --locked --manifest-path bitz/Cargo.toml --lib
cargo test --locked --release --test tiled --test custom
cargo xtask codegen evm_words
cargo test --locked --release --manifest-path examples/evm_words/Cargo.toml --features proof
```

The last suite uses generated WG1 and WG2 calls, V-SPARK and the explicit
matrix key, including a program with both Keccak and Mul256.

## Measure Mul256

The example generates valid synthetic products, uses a fresh workspace for
each trial and verifies the returned query. The nested BitZ proof,
workspace release and verification are timed separately. Gathering,
projection, tiling and the shared commitment are outside this benchmark.
Pass `--reuse` first to keep one workspace across all trials and sizes.
Trial zero then includes any growth. The final drop is outside the timer.
The first positional argument is the number of trials per live count.

```sh
RUSTFLAGS="-C target-cpu=native" RAYON_NUM_THREADS=12 \
  cargo run --locked --release --manifest-path bitz/Cargo.toml \
  --example mul_cost -- 4 3249 415112 1019601
```

See the [workspace and block throughput measurements](../docs/benchmarks/prover-workspace.md),
[isolated BitZ measurements](../docs/benchmarks/bitz-compact.md),
[combined prover measurements](../docs/benchmarks/prover-priorities.md)
and [block timing guide](../docs/benchmarks/bitz-blocks.md#replay).
