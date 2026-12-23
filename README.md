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

## Fixed root for sixteen standalone XMSS proofs

The `xmss-root` feature builds the root and its child verifier with the
affine DSL. It works without `legacy-dsl`. Choose a trusted standalone
XMSS key and one child WHIR rate when building the root key. Rate 1/2
is the default. The sixteen proofs can have different positive batch sizes.

The receiver supplies the sixteen ordered groups of public keys and messages.
Each row enters both the child's transcript and the permutation check.
The root verifies the child reductions, authenticates their openings and
folds the remaining evaluations in one sumcheck. Its public output contains
one opening of the XMSS program tensor and one of the Keccak linear map.
Use `verify_deferred` when passing these obligations to a parent. Use
`verify` for the final decision. The root proof omits the public rows
and all child proof streams.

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
for the comparison with self-recursion and the commands to reproduce it.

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

The last command times one eight-signature leaf and a two-child root. See
the [timings and reproduction steps](docs/benchmarks/recursion.txt) for the
20,800-signer comparison and the proof size trade-off at 2²⁴ words.

- The affine application reuses the XMSS verifier. A cursor tracks the next
  address and child ordinal. Each translated row supplies the public claim,
  the child's permutation factor and its serialized statement. The sponge
  absorbs 17 words per Keccak call.
  [examples/recursion/program/src/lib.rs:53-126](https://github.com/morgana-gpt/zoltraak/blob/f8caaaf56b2c86b8074bbe285d720020f54b0133/examples/recursion/program/src/lib.rs#L53-L126),
  [examples/recursion/program/src/lib.rs:145-183](https://github.com/morgana-gpt/zoltraak/blob/f8caaaf56b2c86b8074bbe285d720020f54b0133/examples/recursion/program/src/lib.rs#L145-L183)
- The `recursion` feature enables the word DSL for the verifier's native
  field arithmetic. This keeps field words compact. Linking adjusts tuple
  strides and rebuilds the layout until the verifier's own dimensions and
  component metadata agree.
  [src/programs/aggregate/mod.rs:133-165](https://github.com/morgana-gpt/zoltraak/blob/f8caaaf56b2c86b8074bbe285d720020f54b0133/src/programs/aggregate/mod.rs#L133-L165),
  [src/programs/aggregate/mod.rs:186-250](https://github.com/morgana-gpt/zoltraak/blob/f8caaaf56b2c86b8074bbe285d720020f54b0133/src/programs/aggregate/mod.rs#L186-L250)
- Child reductions run in parallel. A single fold combines the inherited and
  fresh openings. The final receiver checks the ordered list, execution proof
  and both carried matrix openings. Use the aggregate verifier for this step.
  [src/programs/aggregate/prove/scheduled.rs:40-71](https://github.com/morgana-gpt/zoltraak/blob/f8caaaf56b2c86b8074bbe285d720020f54b0133/src/programs/aggregate/prove/scheduled.rs#L40-L71),
  [src/programs/aggregate/mod.rs:252-266](https://github.com/morgana-gpt/zoltraak/blob/f8caaaf56b2c86b8074bbe285d720020f54b0133/src/programs/aggregate/mod.rs#L252-L266)

For a three-level example with both signatures and child proofs, see
[examples/recursion/tests/roundtrip.rs:16-55](https://github.com/morgana-gpt/zoltraak/blob/f8caaaf56b2c86b8074bbe285d720020f54b0133/examples/recursion/tests/roundtrip.rs#L16-L55).
The 20,800-signer comparison uses the historical signer export and the
same leaf ordering as the legacy benchmark.
[examples/recursion/src/main.rs:119-179](https://github.com/morgana-gpt/zoltraak/blob/f8caaaf56b2c86b8074bbe285d720020f54b0133/examples/recursion/src/main.rs#L119-L179),
[scripts/leanvm/xmss_scale.rs:20-47](https://github.com/morgana-gpt/zoltraak/blob/e59d6e0d543e4297fb1c8d5761cc69977ec0f7e1/scripts/leanvm/xmss_scale.rs#L20-L47)

Two optimizations affect large roots. Adjacent rows share permutation
challenges in batches of 16, and the fold prover combines weights for
inherited openings at the first child's point.
[src/programs/aggregate/common.rs:420-439](https://github.com/morgana-gpt/zoltraak/blob/f8caaaf56b2c86b8074bbe285d720020f54b0133/src/programs/aggregate/common.rs#L420-L439),
[src/verifier/prover/fold.rs:115-144](https://github.com/morgana-gpt/zoltraak/blob/f8caaaf56b2c86b8074bbe285d720020f54b0133/src/verifier/prover/fold.rs#L115-L144)

The proof size comparison depends on how many WHIR lanes are live.
Each lane grows with the domain, so a wider domain can transmit fewer
words per query.
[src/verifier/prover/mod.rs:127-137](https://github.com/morgana-gpt/zoltraak/blob/f8caaaf56b2c86b8074bbe285d720020f54b0133/src/verifier/prover/mod.rs#L127-L137),
[src/verifier/whir_trace.rs:43-62](https://github.com/morgana-gpt/zoltraak/blob/f8caaaf56b2c86b8074bbe285d720020f54b0133/src/verifier/whir_trace.rs#L43-L62)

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
