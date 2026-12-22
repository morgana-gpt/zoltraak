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
The [XMSS benchmark and aggregation harness](https://github.com/morgana-proofs/zoltraak/blob/e59d6e0d543e4297fb1c8d5761cc69977ec0f7e1/README.md#single-layer-xmss-aggregation-benchmark)
are preserved at `e59d6e0`.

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
- [Historical XMSS signature dispatch, witness generation and benchmark method](docs/xmss.txt)
- [Kernel sources and licenses](src/kernels/UPSTREAM)

## License

RCS and `zoltraak-witness` are available under your choice of the MIT License
or the Apache License, Version 2.0. [MIT](LICENSE-MIT) · [Apache 2.0](LICENSE-APACHE)
