# Sustained signature proving

**Four signatures per proof did not improve sustained BitZ throughput.** The stock
BitZ PoC reached 72.62 verified signatures/s across twelve single-thread
streams. Holding the opening path fixed, a one-signature dense control
reached 35.44 and a four-signature proof reached 30.63. All runs used
1,536 distinct signatures and messages, with 100 synthetic test keys
cycling through the stream. Each four-signature proof uses four different
keys, messages and signatures.

The fastest tested Zoltraak schedule reached 108.26 verified signatures/s
with six two-core processes and 64 signatures per proof. The public
statements, proof systems, workers and proof counts differ. These numbers
measure the workloads below and cannot isolate the cost of integer R1CS.

## Work and timing

Each record uses a 448-byte message (eight SHA-256 compressions) and a
valid P-256 signature. The [fixture generator](https://github.com/morgana-gpt/zoltraak/blob/830fb3e4edaa6a8685101fdad87754d224b6e7f2/examples/evm_precompiles/examples/signature_cost.rs#L53-L96)
exports the digest, r, s and public coordinates in 160 bytes. The BitZ
driver reconstructs every message and checks its digest against that
file. The full stream had 1,536 distinct digests. Its SHA-256 checksum
was `2c59a3f330e5886fa0c432c94d374750a75ce9c88358d072f2d7b3582dd8ccca`.

- Zoltraak proves a public SHA-256 precompile call and a public P256VERIFY
  call per signature. The first call’s expected output equals the digest
  supplied to the second. Both are in the same statement. One proof can
  cover many signatures and includes EVM precompile overhead.
- The [BitZ PoC relation](https://github.com/albert-garreta/BitZ-PoC/blob/0648220b59dc41359e9d8c2146ee56ab1b740535/src/piop/spartan/ecdsa_sha256/mod.rs#L1-L4)
  proves a single signature on a private message. Its [statement](https://github.com/albert-garreta/BitZ-PoC/blob/0648220b59dc41359e9d8c2146ee56ab1b740535/src/piop/spartan/ecdsa_sha256/relation.rs#L65-L76)
  includes the public key and signature. Increasing the message length
  increases hashing work while the [benchmark still checks one signature](https://github.com/albert-garreta/BitZ-PoC/blob/0648220b59dc41359e9d8c2146ee56ab1b740535/benches/sha256_ecdsa_compare.rs#L391-L402).
  The [stream driver](https://github.com/morgana-gpt/zoltraak/blob/830fb3e4edaa6a8685101fdad87754d224b6e7f2/docs/benchmarks/bitz-p256-stream.rs#L36-L114)
  uses the team’s existing witness, commit, prove and verify APIs in split
  mode at the benchmark’s target 100. It shares one prepared key across
  independent Rayon pools.

**Verified signatures/s** divides all completed signatures by elapsed
wall time, including witness generation, packing where applicable,
commitment, proof generation and local verification. Inputs are ready
before the timer starts. There is no signing, key generation, proof
serialization, disk I/O for inputs or network transport in that interval.
Workers warm up once before each run. Zoltraak’s [stream loop](https://github.com/morgana-gpt/zoltraak/blob/830fb3e4edaa6a8685101fdad87754d224b6e7f2/examples/evm_precompiles/examples/signature_cost.rs#L265-L297)
also emits per-proof timing rows. The BitZ CSV’s `prove_worker_ms`
sums overlapping per-proof times and cannot be used as elapsed time.

The host was an AMD EPYC 7443P. Every configuration used cores 12–23
with no SMT siblings in that set. Some other work ran on disjoint cores
and shared memory bandwidth. Both sustained runs used Rust nightly
2026-12-09, native instructions, optimization level 3, 16 codegen units
and no cross-crate LTO. The two generated precompile witness crates used
128 codegen units each. The original Zoltraak runs use the prover from
b599a8f and the updated runs include d247a09. Repeated observations
are pooled by dividing total signatures by total wall time.

## One proof over independent signatures in the BitZ PoC

| Rayon pools × threads | Stock, 1 per proof | Dense, 1 per proof | Dense, 4 per proof |
| --- | ---: | ---: | ---: |
| 1 × 12 | 15.47 | 7.08 | 6.59 |
| 6 × 2 | 54.04 | 26.15 | 22.49 |
| 12 × 1 | 72.62 | 35.44 | 30.63 |

All columns are verified signatures/s. The [original trials](ecdsa-bitz-stream.csv)
use 1,536 proofs per run. The [new trials](ecdsa-bitz-batches.csv)
use 1,536 or 384 proofs. Each new configuration ran once and verified
every proof. Background memory traffic varied. The single-pool mean time
per signature for commitment plus proving changed from 104.46 ms for the
dense control to 101.18 ms for four, while the full interval increased
from 141.31 to 151.65 ms. The small proving difference did not translate
to a measured throughput win.

The [benchmark patch](https://github.com/morgana-gpt/zoltraak/blob/c3f76c7a2912ab37622259d3dcc03b020dfe3154/docs/benchmarks/bitz-p256-batch.patch#L186-L210)
keeps the original specialized SHA-256 chain for the first message. For
each additional message it uses the upstream
[block-aligned SHA-256 and P-256 circuit](https://github.com/albert-garreta/BitZ-PoC/blob/0648220b59dc41359e9d8c2146ee56ab1b740535/crates/circuit/src/ecdsa_sha256.rs#L9-L29)
in the same relation. The digest for each verification is computed inside
the circuit. The [public input mapping](https://github.com/morgana-gpt/zoltraak/blob/c3f76c7a2912ab37622259d3dcc03b020dfe3154/docs/benchmarks/bitz-p256-batch.patch#L233-L259)
pins 1,024 public bits per signature. Four items have 5,080,505 live
source bits, 5,517,249 live assignment bits and 27,228 nonlinear rows.
The [driver](https://github.com/morgana-gpt/zoltraak/blob/c3f76c7a2912ab37622259d3dcc03b020dfe3154/docs/benchmarks/bitz-p256-batch.rs#L35-L130) makes one
commitment and one proof per group. Outside the timer it checks each
signature slot by changing a signature under the same proof. It also
checks shortened statements and an invalid final signature with a
freshly generated witness and commitment.

The appended SHA-256 circuitry makes the tail map rectangular. The
[structured path](https://github.com/albert-garreta/BitZ-PoC/blob/0648220b59dc41359e9d8c2146ee56ab1b740535/src/bitz/chained.rs#L165-L176) requires a square
identity tail. The existing [fallback](https://github.com/albert-garreta/BitZ-PoC/blob/0648220b59dc41359e9d8c2146ee56ab1b740535/src/piop/spartan/ecdsa_sha256/relation.rs#L1135-L1142)
selects a dense opening. The [single-signature control](https://github.com/morgana-gpt/zoltraak/blob/c3f76c7a2912ab37622259d3dcc03b020dfe3154/docs/benchmarks/bitz-p256-batch.patch#L314-L329)
selects that same path. The four-item run used the same wiring before
the control flag was added. This measures one concrete composition.
There is no measurement here for a specialized multi-message opening.

## Concurrency under the same core budget

Each Zoltraak worker process builds its own key. The [launcher](https://github.com/morgana-gpt/zoltraak/blob/830fb3e4edaa6a8685101fdad87754d224b6e7f2/scripts/benchmark_signature_stream.py#L28-L91)
gives processes disjoint cores and equal numbers of complete batches,
checks that the concatenated records exactly match the reference stream,
then releases the warmed workers together. Timing ends at the last
verified row. Each process configures its LeanVM, Rayon and witness
worker counts to its assigned core count. Pools share that affinity
limit. A BitZ lane has its own Rayon pool, all within the same 12-core
affinity mask.

| Processes × cores | Original verified/s | Updated verified/s |
| --- | ---: | ---: |
| 1 × 12 | 52.58 | — |
| 2 × 6 | 77.24 | — |
| 4 × 3 | 86.91 | 101.24 |
| 6 × 2 | 87.60 | 108.26 |

Each Zoltraak run used 24 proofs of 64 signatures. See the
[original observations](ecdsa-zoltraak-concurrent.csv) and
[updated observations](ecdsa-zoltraak-updated.csv). The four updated runs
alternate the order between two pairs. Each configuration has a separate
process setup and warm-up. The sets ran at different times, so the change
between the two columns includes host variability. More processes require
additional memory and independent key preparation.

## Batch size in a single Zoltraak process, original prover

The [measured intervals](https://github.com/morgana-gpt/zoltraak/blob/830fb3e4edaa6a8685101fdad87754d224b6e7f2/examples/evm_precompiles/examples/signature_cost.rs#L104-L171)
also give a prover-only rate. It divides the signature count by the sum
of non-overlapping prover calls in one process. It excludes witness
generation, packing, proof verification and cleanup.

| Workload | Signatures per proof | Proofs | Wall s | Verified/s | Prover only/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| SHA-256 + P-256 | 16 | 96 | 34.621 | 44.37 | 58.17 |
| SHA-256 + P-256 | 64 | 24 | 27.794 | 55.26 | 71.70 |
| SHA-256 + P-256 | 64 repeated | 24 | 27.631 | 55.59 | 72.04 |
| SHA-256 + P-256 | 128 | 12 | 25.972 | 59.14 | 77.39 |
| SHA-256 + P-256 | 256 | 6 | 25.850 | 59.42 | 74.11 |
| ECRECOVER | 64 | 24 | 29.176 | 52.65 | 68.55 |
| ECRECOVER | 256 | 6 | 24.046 | 63.88 | 79.69 |

See the [seven stream totals](ecdsa-zoltraak-stream.csv) and
[per-proof observations](ecdsa-zoltraak-trials.csv). Trial 0 is a warm-up.
The warm-up also checks that changing public output data causes rejection.
ECRECOVER recovers a secp256k1 public key and returns its Ethereum address.
BitZ’s [secp256k1 benchmark](https://github.com/albert-garreta/BitZ-PoC/blob/0648220b59dc41359e9d8c2146ee56ab1b740535/benches/sha256_ecdsa_compare.rs#L553-L582)
verifies a signature with a supplied public key, so it has no corresponding
ECRECOVER rate here.

## Where batching saved time in the original Zoltraak prover

The [nested stage measurements](ecdsa-stages.csv) cover fixed inputs,
one warm-up and five measured trials per size. Going from one to 64
SHA-256 + P-256 pairs reduced the median prover time per signature
from 111.81 to 16.86 ms. Universal contraction took 62.69 ms for one
signature and 72.07 ms for all 64. Amortizing it accounts for 61.56 ms
of the 94.95 ms saving per signature, about 65%. PCS opening contributed
about 15% and Mul256 reduction about 8%. Timers nest, so GKR and the
conversion to binary should not be added to the full Mul256 reduction.

At 40 and 41 signatures, live Mul256 counts were 128,058 and 131,320.
GKR rounded these to 129,024 and 133,120, while the outer domain grew
from 131,072 to 262,144. Median Mul256 reduction increased from 301 to
364 ms. See the [separate padding sweep](prover-sustained.md).

## Separate latency checks

[Isolated measurements](ecdsa-latency.csv) use fixed batches. Two runs
per configuration each have one warm-up and nine measured proofs. These
were early checks with different compiler profiles. The team’s original
[SHA-256 + P-256 benchmark](https://github.com/albert-garreta/BitZ-PoC/blob/0648220b59dc41359e9d8c2146ee56ab1b740535/benches/sha256_ecdsa.rs#L39-L111) ran in
36.17 ms median proving time for one signature. Zoltraak’s corresponding
two public calls took 100.78 ms. Both times exclude witness generation and
verification. Here only, the PoC used Rust 1.98.1 and its bench profile
with LTO. Zoltraak used level 1 for generated witness code and level 3
for proving. The workloads have different proof encodings, so byte
counts refer to each implementation’s proof object.

The rows marked `bitz-adapter` are a separate functional check of the
[worldfnd library circuit](https://github.com/worldfnd/BitZ/blob/266d87fa36328be31482acafd64a14dde6c862d4/crates/circuit/src/p256.rs#L1461-L1471).
A [local adapter](https://github.com/morgana-gpt/zoltraak/blob/830fb3e4edaa6a8685101fdad87754d224b6e7f2/docs/benchmarks/bitz-p256-library.rs#L44-L123)
uses its general proof system and binds all 1,280 public input bits per
digest verification. We verified one and four prehashed signatures per
proof with one warm-up and three measured trials each. This driver is
independent of the optimized PoC and is excluded from the comparison.

## Reproducing the signature streams

Start in Zoltraak. The fixture file must be new. The benchmark driver only
exports the public records. Choose a target directory with room for the
generated witness crates. The runs above reused optimized witness objects
and linked updated prover objects using the same release settings.

```sh
export RUSTUP_TOOLCHAIN=nightly-2026-12-09
export RUSTFLAGS="-C target-cpu=native"
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_TARGET_DIR="$PWD/target/signature-stream"
bench="$PWD/docs/benchmarks"
inputs="$PWD/target/p256-stream.bin"
cargo xtask codegen evm_precompiles
cargo --config 'profile.release.package.zoltraak-wg1-witness.codegen-units=128' \
      --config 'profile.release.package.zoltraak-wg2-witness.codegen-units=128' \
      build --release --locked --features proof --example signature_cost \
      --manifest-path examples/evm_precompiles/Cargo.toml
binary="$CARGO_TARGET_DIR/release/examples/signature_cost"
P256_INPUTS="$inputs" "$binary" fixtures 1536
taskset -c 12-23 python3 scripts/benchmark_signature_stream.py \
    "$binary" "$inputs" --batch 64 --streams 4 6 6 4
```

For the BitZ PoC, keep the same shell and use two clean copies at
`0648220b59dc41359e9d8c2146ee56ab1b740535`. Set `original` and `batched`
to the absolute paths of those copies. The patch includes the upstream
license and the focused assignment test. The stock single-signature
driver belongs in the original checkout. The batch driver and control
belong in the patched checkout.

```sh
unset CARGO_TARGET_DIR
export CARGO_PROFILE_BENCH_LTO=false CARGO_PROFILE_BENCH_CODEGEN_UNITS=16
export CARGO_PROFILE_BENCH_DEBUG=0 CARGO_PROFILE_BENCH_INCREMENTAL=false
export RAYON_NUM_THREADS=12
features=parallel,span-metrics,ecdsa
cd "$original"
cp "$bench/bitz-p256-stream.rs" examples/p256_stream.rs
cargo build --locked --profile bench --features "$features" --example p256_stream
taskset -c 12-23 target/release/examples/p256_stream "$inputs" 12 12 1 6 2 4 3 12
cd "$batched"
git apply "$bench/bitz-p256-batch.patch"
cp "$bench/bitz-p256-batch.rs" examples/p256_batch.rs
cargo test --locked --profile bench --features "$features" --lib \
    independent_p256_batch_matches_map_and_products
cargo build --locked --profile bench --features "$features" --example p256_batch
taskset -c 12-23 target/release/examples/p256_batch "$inputs" 12 4 1 6 12
BITZ_DENSE_CONTROL=1 taskset -c 12-23 target/release/examples/p256_batch "$inputs" 12 1 1 6 12
```
