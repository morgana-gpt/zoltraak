# ZoltraaK VM

This project uses a "circuits with branching" paradigm, which we call RCS (Recursive Constraint Systems) arithmetization.
Read the [paper](./paper.pdf) for the high-level mathematical description of the protocol.

Use the nightly toolchain pinned in [rust-toolchain.toml](rust-toolchain.toml).
Rustup selects it automatically from the repository directory. The witness
runtime uses generic constants to choose storage for each integer width.

## Current layout

RCS proves Boolean and field constraints with one optional Keccak-f[1600]
component. Applications supply public tuples on either side of the
[permutation](docs/protocol.txt) to express calls, read-once inputs and RAM
boundaries. Every witness column represents one bit. The prover packs bits
into 64-bit words for commitment. Field arithmetic uses basis-weighted bit
columns in the same tensor. The verifier checks the tiled reduction and opens
the packed table with LeanVM's ringswitch and WHIR.

Start with the [affine DSL guide](src/dsl/README.md) to build a program and
generate its witness code. Regenerate program keys and proofs after migrating
from the retired word DSL and mixed witness layout.

By default, the prover packs 64 adjacent Boolean rows per instance with
RS64. Keccak uses Hashcaster2 with RMFE. The optional `rs64-gfni` feature
is on by default and selects the accelerated kernel on supported CPUs.

## Build and check

```sh
cargo xtask codegen
cargo check --locked --no-default-features
cargo test --locked --all-features --all-targets
```

The default `prover` feature enables proof construction. The standalone
witness generators work independently of that feature.

## XMSS

The XMSS program verifies a height-32 signature with synchronous calls and a
custom Keccak component. Each call along the authentication path processes
two levels. See the [unrolling measurements](docs/benchmarks/recursive-dsl.md#xmss-loop-unrolling)
and [examples/xmss/program/src/lib.rs:150-206](https://github.com/morgana-gpt/zoltraak/blob/2a285cdb45543177d748f343806c0122c3d05055/examples/xmss/program/src/lib.rs#L150-L206).
Run its known-answer and rejection tests, then compare the RS64 and RMFE16
Boolean backends on the same inputs. Every timed proof is verified.

```sh
cargo xtask codegen xmss
cargo test --release --locked --manifest-path examples/xmss/Cargo.toml
cargo run --release --locked --manifest-path examples/xmss/Cargo.toml -- 64 8 3
```

The three numbers select signatures per proof, threads and measured trials.
See the [historical benchmarks](docs/benchmarks/xmss.txt) for the signer file
format and results for older releases.

## Fixed root for sixteen standalone XMSS proofs

The `xmss-root` feature builds the root and its child verifier with the
affine DSL. Choose a trusted standalone
XMSS key and one child WHIR rate when building the root key. Rate 1/2
is the default. The sixteen proofs can have different positive batch sizes.

The receiver supplies the sixteen ordered groups of public keys and messages.
Each row enters both the child's transcript and the permutation check.
The root verifies the child reductions, authenticates their openings and
folds the remaining evaluations in one sumcheck. Its public output contains
one opening of the XMSS program tensor and one of the Keccak linear map.
Use `verify_deferred` when passing these obligations to a parent. Use
`verify` for the final decision. The root proof omits the public rows
and all child proof streams. See
[src/programs/xmss_root/mod.rs:199-213](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/src/programs/xmss_root/mod.rs#L199-L213).

After generating the XMSS witness crates, run the mixed-size test and
the benchmark with two signatures per leaf and eight workers.

```sh
cargo test --release --locked --manifest-path examples/xmss/Cargo.toml --features xmss-root --test root
cargo run --release --locked --manifest-path examples/xmss/Cargo.toml --features xmss-root --example root -- 2 8 - 3 1
```

The arguments select signatures per child, workers, a signer file or
`-` for test vectors, measured pairs and the child log inverse rate
(1 or 2). The benchmark stages fifteen leaves, warms up once and times a
fresh sixteenth leaf plus its root on each trial. It verifies every proof
outside the proving timer. Byte counts cover proof streams only.
For 16 × 1,300 signatures, child rate 1/4 gave the lowest combined
latency on both 10 and 24 cores. See the [fixed-root benchmark](docs/benchmarks/xmss-root.md)
for the rate sweep and the [matched comparison](docs/benchmarks/recursive-dsl.md)
for current timings.

## Recursive XMSS aggregation

A node proves an ordered list of public keys and messages. It may verify a
signature directly or consume a child proof for a contiguous range. Each
child covers at least two rows and fewer rows than its parent. The same
program key works at every depth.

```sh
cargo xtask codegen recursion
cargo test --locked --features recursion --all-targets
cargo test --release --locked --manifest-path examples/recursion/Cargo.toml
cargo run --release --locked --manifest-path examples/recursion/Cargo.toml -- 4 8 2 1 0 0
```

The last command times one eight-signature leaf and a two-child root.
The recursive verifier and XMSS components share one affine program. Its
layout is computed until the dimensions used by the verifier match the
program it verifies. Only then is the V-SPARK key built.

A node reduces its children in parallel. One fold combines their fresh
and inherited openings. The receiver checks the ordered list, execution
proof and both carried matrix openings. The same key handles leaves,
mixed nodes and roots. See
[src/programs/aggregate/mod.rs:97-184](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/src/programs/aggregate/mod.rs#L97-L184).

See the [current benchmark and component profiles](docs/benchmarks/recursion-components.md)
for one 1,300-signature leaf and a root over 16 proofs. The
[earlier comparisons](docs/benchmarks/recursive-dsl.md) cover the fold,
V-SPARK description size and the word-domain boundary.

## Component reports

Set `RECURSION_STATS=1` for either root benchmark to print
[component sizes and call counts](docs/benchmarks/recursion-components.md).
For a DSL-built V-SPARK verifier, `program_stats()` returns the static report.
Use `execution_stats(&statement.counts)` for a single run, or pass
`&proof.counts` for a fixed root. The `calls()` iterator includes unused
components. A bare sparse tensor lacks the layout metadata for these reports.
See [src/verifier/stats.rs:87-121](https://github.com/morgana-gpt/zoltraak/blob/f4cba3a9aa39d09d957dbbb10095bccd5fc0085a/src/verifier/stats.rs#L87-L121).

## Witness generation examples

The [standalone program](examples/wg1/program/src/lib.rs) bundles its local
root with [reusable components](component-libraries/wg1/library.rs).
`cargo xtask codegen wg1` builds this program and writes the generated crates to
`.local/affine-kernels`, `.local/wg1-witness` and `.local/wg2-witness`. Regenerate after editing the
program or its components.

```sh
cargo xtask codegen
cargo run --locked --manifest-path examples/wg1/Cargo.toml
cargo run --release --locked --manifest-path examples/ram/Cargo.toml -- 4
cargo run --release --locked --manifest-path examples/left_shift/Cargo.toml -- 1 --bench
cargo test --locked --manifest-path examples/wg1/Cargo.toml
```

The [runner](examples/wg1/main.rs) passes the generated entrypoint to the
[harness](examples/common/harness.rs). See the [DSL guide](src/dsl/README.md)
for configuration, state and call conventions.

## Documentation

- [Writing programs with the affine DSL](src/dsl/README.md)
- [Protocol and program interfaces](docs/protocol.txt)
- [Fixed and self-recursive XMSS roots](docs/benchmarks/recursive-dsl.md)
- [Historical XMSS proof benchmarks](docs/benchmarks/xmss.txt)
- [Historical aggregation harness at e59d6e0](https://github.com/morgana-proofs/zoltraak/blob/e59d6e0d543e4297fb1c8d5761cc69977ec0f7e1/README.md#single-layer-xmss-aggregation-benchmark)
- [Kernel sources and licenses](src/kernels/UPSTREAM)

## License

RCS and `zoltraak-witness` are available under your choice of the MIT License
or the Apache License, Version 2.0. [MIT](LICENSE-MIT) · [Apache 2.0](LICENSE-APACHE)
