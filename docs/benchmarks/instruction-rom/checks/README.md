# Instruction ROM measurements outside the headline

[Mainnet PDF](../current-performance.pdf) · [Mainnet CSV](../current-performance.csv) · [Paired benchmark](../README.md)

## Workloads and proof checks

[Case identities](cases.csv) cover 15 mainnet blocks, five Osaka vectors and 36 synthetic cases. The Osaka set contains three unchanged beacon-root vectors and two CLZ vectors adapted to the mainnet timestamp schedule, as in the [original workload](../../prover-witness.md). Use the case name, since several fixtures share a block number. Each of the 56 inputs has a reference proof from each of three builds. The eager and compact ROM builds produced identical proof files. The baseline uses a different circuit. The serial and 12-worker witness images matched within each build on each input.

[Standalone timings](standalone.csv) and [individual cases](standalone-cases.csv) cover the 41 non-mainnet inputs on 12 physical cores and 12 witness workers. The sequence was compact ROM, baseline, baseline, compact ROM. The last two processes used reverse input order. Each process ran one warm-up and two measured passes. [Run metadata](standalone-runs.csv) records all 492 checks. Intervals in the summary give the mean time per complete pass over each group. The total includes all five groups. A negative elapsed change means less time on ROM. The Boolean, commitment, universal contraction and PCS opening intervals are part of the prover. The range columns use the fastest and slowest of the four measured passes.

## Instruction counts

[Path costs](instruction-paths.csv) give 64-bit word counts per path before Boolean pruning. The first read includes the final closing record for that instruction. Untaken JUMPI and invalid jumps include only the work that executes. The final four columns count occurrences on the mainnet sample, Osaka vectors, nine instruction fixtures and remaining synthetic cases. Multiplying the savings per path by those counts reproduces the difference in total words in each group.

The original circuit scanned each code word for jump destinations and extracted PUSH values on demand. The eager ROM host prepared all immediates during indexing. The compact host indexes instruction starts and reads immediates on demand. On the mainnet inputs, 4,753,747 of 24,044,021 instruction positions were opened, plus one implicit stop beyond the code. The case table counts that stop in the opened total.

## Same circuit with different host indexes

[Witness times](witness.csv) compare the eager and compact ROM builds. Each row sums per-case means for one pass over the indicated sample. At 12 workers each build has eight timed passes. At one worker each has four. The order was eager, compact, compact, eager with reversed inputs for the second half. Each process also ran one excluded warm-up pass. WG1 includes WG0. With one worker the generator runs serially and has no separate WG0 interval. The [process table](witness-runs.csv) identifies both executables.

[Index replay](index-replay.csv) uses one CPU and ten measured replays of the mainnet instruction accesses per build. Each duration is the median of the corresponding per-pass totals. The median of the total can differ from the sum of the medians. Index bytes estimate allocated index capacity across images in one pass. The largest block column counts only that block. The replay excludes the rest of witness generation. The local replay and path accounting diagnostics are unpublished.

## Standalone verification

[Verifier times](verification.csv) use saved baseline and compact ROM proofs for the same 56 cases on one and 12 physical cores. The [eight processes](verification-runs.csv) each ran one warm-up and four timed passes. Each build has eight measurements per case and core count. The key build and proof decoding are separate from verification. The baseline verifier uses the earlier revision `e28fd89844b4`. Its verification driver and verifier logic are unchanged in the baseline used for the main benchmark.

| Measurement | Source |
| --- | --- |
| Baseline jump scan | [component-libraries/evm/src/code.rs:131-137](https://github.com/morgana-gpt/zoltraak/blob/c3e65e93c54b481be4816e9ed791357b5420ebec/component-libraries/evm/src/code.rs#L131-L137) |
| Baseline PUSH read | [component-libraries/evm/src/code.rs:499-508](https://github.com/morgana-gpt/zoltraak/blob/c3e65e93c54b481be4816e9ed791357b5420ebec/component-libraries/evm/src/code.rs#L499-L508) |
| Eager ROM index | [component-libraries/evm/src/code/history/decoded.rs:26-71](https://github.com/morgana-gpt/zoltraak/blob/0f7408a816b41943260161c116a005316c8e0152/component-libraries/evm/src/code/history/decoded.rs#L26-L71) |
| Compact ROM index | [component-libraries/evm/src/code/history/decoded.rs:14-80](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/code/history/decoded.rs#L14-L80) |
| Nine signed fixtures | [examples/evm_block/examples/rom_cases.rs:471-488](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/examples/evm_block/examples/rom_cases.rs#L471-L488) |
| Witness interval | [examples/evm_block/examples/witness_cost.rs:79-103](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/examples/evm_block/examples/witness_cost.rs#L79-L103) |
| Standalone baseline verifier | [examples/evm_block/examples/verify_cost.rs:52-70](https://github.com/morgana-gpt/zoltraak/blob/e28fd89844b4659441a40ce205b306f510c5422a/examples/evm_block/examples/verify_cost.rs#L52-L70) |
| Standalone ROM verifier | [examples/evm_block/examples/verify_cost.rs:52-70](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/examples/evm_block/examples/verify_cost.rs#L52-L70) |
