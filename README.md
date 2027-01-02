# ZoltraaK VM

ZoltraaK proves programs written in an [affine Rust DSL](src/dsl/README.md).
The [Ethereum program](docs/review/evm-block.md) proves execution of a mainnet
block under Osaka rules. It takes the block and a pre-state witness, so a local
Ethereum database is unnecessary. The verifier supplies a trusted parent hash
and the expected child hash. Consensus and data availability are outside this proof.

**6.45 MGas/s sustained for witness generation and proving** on one AMD EPYC
7443P with 24 physical cores and 12 witness workers. The sample covers 15
mainnet blocks, 4,532 transactions and 445,399,117 execution gas. All 240
timed proofs verified. Key construction, input decoding, I/O, proof
serialization and verification are outside the timing interval.

[Benchmark PDF](docs/benchmarks/evm/zkEVM-Osaka.pdf) ·
[Results and reproduction instructions](docs/benchmarks/evm/README.md) ·
[DSL guide](src/dsl/README.md) · [Protocol paper](paper.pdf)

## Prove and verify a mainnet block

The repository includes block 26,709,514 and its witness. The block contains
one transfer using 21,000 gas and 16 withdrawals. Run these commands from the
repository root on Linux with Rustup and the pinned [nightly toolchain](rust-toolchain.toml).
The first build generates the witness crates and prepares the proving and
verification keys. Use `--regenerate` after program or generator changes.
Even reordering equivalent constraints can change the program ID. Keep
the matching verifier for any proofs you need to verify again.
For CLI-only edits you can omit that flag and reuse the generated files.
The example limits compiler concurrency to one job to save memory.

```sh
export RUSTFLAGS="-C target-cpu=native"
export CARGO_BUILD_JOBS=1
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 \
    cargo xtask inc-build evm_block --regenerate -- --features proof,generated-vspark --bin evm-block

exe="$CARGO_TARGET_DIR/release/evm-block"
data=examples/evm_block/tests/data
parent=0x14b2a08dbe0bb58a485df8214987f17509aa41d5ac1bfa26bbb1e2ca565587ca
child=0x86adbd05a6b25c34f47d07b0c7712b4c7d89a01da0f019fd02505ae700a9fc4f
out=$(mktemp -d)
"$exe" prove "$parent" "$child" "$data/26709514.rlp" "$data/26709514.json" "$out/block.json"
"$exe" verify "$parent" "$child" "$out/block.json"
```

The prover checks its proof before writing a new file. The second command
verifies it in a separate process using only the two hashes and the proof.
The [block guide](docs/review/evm-block.md) describes the input formats,
execution requests and blob fixtures. For opcode work, start with the
[opcode API](component-libraries/evm/README.md), [path previews](component-libraries/evm/OPCODES.md#first-opcode)
and [controller guide](component-libraries/evm/CONTROLLER.md).

## Run the tests

```sh
cargo check --locked --no-default-features
cargo test --locked --all-features --all-targets
cargo test --locked --manifest-path component-libraries/evm/Cargo.toml
cargo xtask test-block
```

The block tests use the generated crates and prepared keys from the quick start.
The first run may rebuild release dependencies after an incremental build.
To keep test builds short, `test-block` disables optimization only for the test
harness. The application, witness code and prover use release settings.
The [DSL guide](src/dsl/README.md) also walks through a smaller RAM program.

## Proof system

The arithmetization uses recursive constraint systems (RCS) for circuits
with branching. [Lifecycle diagrams](docs/review/README.md) trace compilation,
witness generation, key construction, proving and verification.

Build one `rcs::Protocol` per program. It owns the program matrix and key
identity used by both `prove` and `verify`. The `prover` feature adds proving
methods and reusable scratch space. Shared types such as `Header` and
`Profile` live in `rcs::protocol`.

RCS proves Boolean and field constraints. Programs can also call Keccak-f[1600]
and, with the `bitz` feature, full 256-bit multiplication. Applications supply
public tuples on either side of the
[permutation](docs/protocol.txt) to express calls, read-once inputs and RAM
boundaries. Every witness column represents one bit. The prover packs bits
into 64-bit words for commitment. Field arithmetic uses basis-weighted bit
columns in the same tensor. The verifier checks the tiled reduction and opens
the packed table with LeanVM's ringswitch and WHIR.

The prover packs 64 adjacent Boolean rows per instance with RS64. Keccak uses Hashcaster2 with RMFE.
The optional `rs64-gfni` feature
is on by default and selects the accelerated kernel on supported CPUs.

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
For a DSL-built V-SPARK key, `program_stats()` returns the static report.
Use `execution_stats(&statement.counts)` for a single run, or pass
`&proof.counts` for a fixed root. The `calls()` iterator includes unused
components. A bare sparse tensor lacks the layout metadata for these reports.
With the prover enabled, `key.program_report(&writer::TUPLE_BITS)` combines
the static report with the compiled linear layer, channel usage and tuple
widths, including the fixed Keccak and Mul256 call ports.

## Witness generation examples

Generate the [RAM example](examples/ram/program/src/lib.rs) and run its trace checks with

```sh
cargo xtask codegen ram
cargo test --locked --manifest-path examples/ram/Cargo.toml
cargo test --locked --no-default-features --test dag
```

The [branching test](tests/dag.rs) compiles both witness passes and runs
all paths. The [DSL guide](src/dsl/README.md) covers state and calls.

## Documentation

- [Writing programs with the affine DSL](src/dsl/README.md)
- [Protocol and program interfaces](docs/protocol.txt)
- [XMSS, fixed root and self-recursion benchmarks](docs/benchmarks/recursion-components.md)
- [Kernel sources and licenses](src/kernels/UPSTREAM)

## License

RCS and `zoltraak-witness` are available under your choice of the MIT License
or the Apache License, Version 2.0. [MIT](LICENSE-MIT) · [Apache 2.0](LICENSE-APACHE)
