# ZoltraaK VM

This project uses a "circuits with branching" paradigm, which we call RCS (Recursive Constaint Systems) arithmetization. 
Read the [paper](./paper.pdf) for the high-level mathematical description of the protocol.

Use the nightly toolchain pinned in [rust-toolchain.toml](rust-toolchain.toml).
Rustup selects it automatically from the repository directory. The witness
runtime uses generic constants to choose storage for each integer width.

## Current layout

RCS proves executions of Boolean and native-word R1CS components with one
optional Keccak-f[1600] component. Applications supply public tuples on
either side of the [permutation](docs/protocol.txt) to express calls,
read-once inputs and RAM boundaries.
The prover commits a single table of 64-bit words. The verifier checks the tiled
reduction on the bits of that table and opens it with LeanVM's ringswitch and WHIR.

Start with the [affine DSL guide](src/dsl/README.md) to build a program and
generate its witness code. The [word-based DSL](src/dsl/legacy/README.md)
and its tests are available with the optional `legacy-dsl` feature.
By default, the prover packs 64 adjacent Boolean rows per instance with
RS64. Keccak uses Hashcaster2 with RMFE. The optional `rs64-gfni` feature
is on by default and selects the accelerated kernel on supported CPUs.

## Build and check

```sh
cargo xtask codegen
cargo check --locked --no-default-features
cargo test --locked --all-targets
cargo test --locked --features legacy-dsl --all-targets
```

The default `prover` feature enables proof construction. The standalone
witness generators work independently of that feature. The last command
also runs the word-based compiler and interpreter tests.

## XMSS

The [XMSS program](examples/xmss/program/src/lib.rs) verifies a height-32
signature with synchronous calls and a custom Keccak component. Run its
known-answer and rejection tests, then compare both DSLs and Boolean
backends on the same inputs. Every timed proof is verified.

```sh
cargo xtask codegen xmss
cargo test --release --locked --manifest-path examples/xmss/Cargo.toml
cargo run --release --locked --manifest-path examples/xmss/Cargo.toml --features legacy-xmss -- 64 8 3
```

The three numbers select signatures per proof, threads and measured trials.
See the [benchmark results and reproduction steps](docs/benchmarks/xmss.txt)
for the historical signer file and the Boolean-only comparison.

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
- [XMSS proof benchmarks](docs/benchmarks/xmss.txt)
- [Historical aggregation harness at e59d6e0](https://github.com/morgana-proofs/zoltraak/blob/e59d6e0d543e4297fb1c8d5761cc69977ec0f7e1/README.md#single-layer-xmss-aggregation-benchmark)
- [Kernel sources and licenses](src/kernels/UPSTREAM)

## License

RCS and `zoltraak-witness` are available under your choice of the MIT License
or the Apache License, Version 2.0. [MIT](LICENSE-MIT) · [Apache 2.0](LICENSE-APACHE)
