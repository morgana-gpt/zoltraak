# ZoltraaK VM

This project uses a "circuits with branching" paradigm, which we call RCS (Recursive Constraint Systems) arithmetization.
Read the [paper](./paper.pdf) for the high-level mathematical description of the protocol.

Use the nightly toolchain pinned in [rust-toolchain.toml](rust-toolchain.toml).
Rustup selects it automatically from the repository directory. The witness
runtime uses generic constants to choose storage for each integer width.

## Current layout

[Source-linked lifecycle diagrams](docs/review/README.md) trace compilation, witness generation, key construction, proving and verification.

RCS proves Boolean and field constraints with one optional Keccak-f[1600]
component. Applications supply public tuples on either side of the
[permutation](docs/protocol.txt) to express calls, read-once inputs and RAM
boundaries. Every witness column represents one bit. The prover packs bits
into 64-bit words for commitment. Field arithmetic uses basis-weighted bit
columns in the same tensor. The verifier checks the tiled reduction and opens
the packed table with LeanVM's ringswitch and WHIR.

Start with the [affine DSL guide](src/dsl/README.md) to build a program and
generate its witness code. Regenerate the key and proofs whenever the
program matrices change.

The prover packs 64 adjacent Boolean rows per instance with RS64. Keccak uses Hashcaster2 with RMFE. The optional `rs64-gfni` feature
is on by default and selects the accelerated kernel on supported CPUs.

## Build and check

```sh
cargo xtask codegen
cargo check --locked --no-default-features
cargo test --locked --all-features --all-targets
```

The default `prover` feature enables proof construction. The standalone
witness generators work independently of that feature.

## EVM context manager

For opcode work, start with the [opcode API](component-libraries/evm/README.md)
and [path preview tests](component-libraries/evm/OPCODES.md#first-opcode).
The [controller guide](component-libraries/evm/CONTROLLER.md) covers runner
integration, frame protocols and the two-transaction proof example.

## XMSS

The XMSS program verifies a height-32 signature with synchronous calls and a
custom Keccak component. Each call along the authentication path processes
two levels. The [component profile](docs/benchmarks/recursion-components.md#xmss)
lists the call counts for a 1,300-signature batch. Run the known-answer
and rejection tests, then benchmark the RS64 prover. The runner reuses
witness buffers and verifies every timed proof.

```sh
cargo xtask codegen xmss
cargo test --release --locked --manifest-path examples/xmss/Cargo.toml
cargo run --release --locked --manifest-path examples/xmss/Cargo.toml -- 64 8 3
```

The three numbers select signatures per proof, threads and measured trials.
An optional fourth argument supplies a [signer file](docs/benchmarks/recursion-components.md#signer-records).
Include one batch for warmup and one per measured trial.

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
cargo run --release --locked --manifest-path examples/xmss/Cargo.toml --features xmss-root --example root -- 2 8 - 3 2
```

The arguments select signatures per child, workers, a signer file or
`-` for test vectors, measured pairs and the child log inverse rate
(1 or 2). The benchmark stages fifteen leaves, warms up once and times a
fresh sixteenth leaf plus its root on each trial. It verifies every proof
outside the proving timer. Byte counts cover proof streams only.
The [matched benchmark](docs/benchmarks/recursion-components.md#benchmark)
uses child rate 1/4 and root rate 1/2 for both topologies.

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

See the [benchmark and component profiles](docs/benchmarks/recursion-components.md)
for one 1,300-signature leaf and a root over 16 proofs, including the
fold timing and packed word counts.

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
- [XMSS, fixed root and self-recursion benchmarks](docs/benchmarks/recursion-components.md)
- [Kernel sources and licenses](src/kernels/UPSTREAM)

## License

RCS and `zoltraak-witness` are available under your choice of the MIT License
or the Apache License, Version 2.0. [MIT](LICENSE-MIT) · [Apache 2.0](LICENSE-APACHE)
