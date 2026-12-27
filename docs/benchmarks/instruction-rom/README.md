# Zoltraak zkEVM performance with the compact instruction ROM

[Two-page PDF](current-performance.pdf) · [Throughput and IOP costs](current-performance.csv) · [Per-block results](data/current-blocks.csv) · [Baseline comparison](data/comparison.csv)

The benchmark measures the compact instruction ROM at `749713c174fa`. The same program is now on `feature/evm`.
The [previous benchmark](../prover-cores.md) used baseline `c3e65e93c54b`. We reran it here with the same inputs, CPU, prover, transaction-parallel witness pipeline and timers as the ROM build. The comparison measures the ROM circuit and its host index together. Each circuit has its own reference proofs.

## Workload and timing

- One pass covers 15 [ZisK mainnet blocks](data/inputs.csv), 4,532 transactions and 445,399,117 execution gas. The sample excludes blob gas, synthetic cases and standalone execution tests.
- Each process builds a key, warms up all 15 blocks and measures two full passes. Each call uses fresh witness and proof buffers. The timer starts with witness generation and includes the statement, packing and prover. It excludes key setup, input decoding, file I/O, output serialization and verification.
- Sustained MGas/s divides total measured gas in millions by total measured seconds. Each block rate divides its gas in millions by its mean time across four proofs. Average, median, worst and best use the 15 block rates.
- The four configurations use 4/4, 12/12, 24/24 and 24/12 physical cores / witness workers on one AMD EPYC 7443P. Each process is pinned to one hardware thread per selected core, starting at CPU 0. The prover uses every selected core. The witness pool is limited separately.
- At 4/4 and 12/12 the process order is baseline, ROM, ROM, baseline. Both 24-core configurations use the opposite order. Within each quartet the last two processes reverse block order. The 240 timed ROM proofs and 120 warm-ups all verified and matched the ROM reference bytes. The baseline had the same number of checks.
- The six time shares sum to the witness and proof interval before rounding. Keccak excludes callbacks assigned to the other IOPs. BitZ measures the inner multiplication proof. Rest includes its outer reduction, witness generation, packing, statement setup and all other prover work. WG1 includes WG0.

## Data

[Opcode cost per gas](opcode-gas/README.md) separates estimates for individual instructions and transaction initialization from measurements of complete signed blocks on 12 physical cores. The [seven-page report](opcode-gas/opcode-gas.pdf) and [opcode CSV](opcode-gas/opcodes.csv) show the most frequent instructions first.

[Component work](profile/README.md) breaks down Boolean packs, witness volume, channel traffic and direct Keccak and Mul256 calls by family, component and block.

[Additional checks](checks/README.md) cover the Osaka and synthetic cases, separate witness runs and standalone verification. These inputs and timings stay outside the mainnet headline.

The [summary](data/paired-summary.csv) and [process logs](data/paired-runs.csv) retain both builds. The [ROM trials](data/current-trials.csv) and [baseline trials](data/baseline-trials.csv) include all original timing spans in milliseconds. Filter out rows with `warmup = 1` for timing statistics. The [comparison](data/comparison.csv) gives wall time, throughput and phase savings. Positive saved seconds mean less time on the ROM build. The CSV files give the exact revisions, executable hashes and block identifiers.

[Pass timings](data/paired-passes.csv) retain the four measured passes per build and configuration. [Block comparisons](data/paired-blocks.csv) pair blocks by height. In the [phase comparison](data/paired-phases.csv), the six `time_to_proof` rows sum to the total. The `rest_detail` rows show the breakdown of Rest. All percentage shares use the full witness and proof time as their denominator.

[RCS totals](data/rcs.csv) and [per-block counts](data/rcs-blocks.csv) use the component multiplicities in the verified proofs. Instruction totals include first reads, repeats, jumps and closing records. Boolean words count 64-bit packs before pruning. Ordinary witness words exclude dedicated Keccak and Mul256 images. WG2 image bytes cover the full output buffers. Proof bytes count the proof payload alone. Program metrics are fixed per circuit. Each percentage is relative to the baseline.

A separate local diagnostic scanned the Boolean operands written for the same cases. Its source is unpublished. Live packs and cells exclude groups with all three operands zero across all instances. Operand words exclude all-zero operand columns per group. Mixed products count pairs where neither input word is uniformly zero or uniformly one. These counts describe the data and do not measure CPU instructions.

## Build and measurements

Both release builds used Rust nightly 2026-12-09, native CPU features, 16 codegen units, 256 units for each generated witness crate, LTO disabled and the timings feature. See the [build instructions](../prover-cores.md#repeating-the-benchmark). The standalone fixture generator was built separately. The block benchmark uses the published ROM sources. Its build tree retained an earlier copy of the separate generator example, which does not link into the benchmark.

| Measurement | Source |
| --- | --- |
| Baseline interval | [examples/evm_block/src/lib.rs:279-330](https://github.com/morgana-gpt/zoltraak/blob/c3e65e93c54b481be4816e9ed791357b5420ebec/examples/evm_block/src/lib.rs#L279-L330) |
| ROM interval | [examples/evm_block/src/lib.rs:279-330](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/examples/evm_block/src/lib.rs#L279-L330) |
| Key setup, inputs and proof checks | [examples/evm_block/examples/prove_cost.rs:129-179](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/examples/evm_block/examples/prove_cost.rs#L129-L179) |
| Recompute throughput or phase shares from either trials CSV | [scripts/summarize_proofs.py:20-109](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/scripts/summarize_proofs.py#L20-L109) |
| Interleaved IOPs | [src/verifier/prover/layer.rs:471-634](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/layer.rs#L471-L634) |
| Boolean pruning | [src/verifier/prover/layer.rs:80-101](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/layer.rs#L80-L101) and [src/verifier/prover/layer.rs:200-223](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/layer.rs#L200-L223) |
| BitZ | [src/verifier/prover/bitz_open.rs:94-113](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/bitz_open.rs#L94-L113) |
| Instruction starts and PUSH values | [component-libraries/evm/src/code/history/decoded.rs:14-80](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/code/history/decoded.rs#L14-L80) |
| Instruction and jump reads | [component-libraries/evm/src/code/instruction.rs:144-223](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/code/instruction.rs#L144-L223) |
