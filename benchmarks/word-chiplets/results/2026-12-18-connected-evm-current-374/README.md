# Current 374-source connected EVM comparison

All 80 sampled complete proofs accept, all 16 plain/profiled diagnostic streams are identical, and all 48 generated wrong ADD/branch/final-output proofs reject. All 80 trailing-byte controls reject. This measures the current combined host witness generator and global fused coefficient kernel, with the complete 374-source catalogue. It does not measure a speedup against an earlier runtime/catalogue or change the default transport.

## Complete proving, milliseconds

| Loop iterations | Default direct | Factored direct | Staged native bypass | Fused frontier/T2 |
|---:|---:|---:|---:|---:|
| 1,024 | 180.85 | 227.59 | 229.39 | 262.55 |
| 2,048 | 323.99 | 498.36 | 320.29 | 366.57 |
| 3,072 | 437.40 | 773.29 | 403.18 | 402.68 |
| 4,096 | 517.01 | 500.23 | 418.90 | 555.00 |

## Complete verification, milliseconds

| Loop iterations | Default direct | Factored direct | Staged native bypass | Fused frontier/T2 |
|---:|---:|---:|---:|---:|
| 1,024 | 116.48 | 21.47 | 48.08 | 51.29 |
| 2,048 | 118.08 | 30.15 | 48.58 | 51.76 |
| 3,072 | 172.25 | 23.90 | 49.27 | 52.95 |
| 4,096 | 120.58 | 22.62 | 50.05 | 52.32 |

These are medians of four fresh measured salts after one warmup. Every mode occupies every measured order position once. Frames and public initial/final histories are generated once per salt and borrowed unchanged by all four modes. SHA-256 hashes bind those frames and boundaries. At 4x, staged has the lowest prover median while factored direct has the lowest verifier median. The factored prover still costs more at 3x than at 4x; fused does not uniformly outperform staging. No architecture or automatic scheduling decision follows from this small workload. [ranges.csv](ranges.csv) retains every minimum/maximum; these ranges are descriptive, not confidence intervals.

## Workload and witness generation

| Iterations | Gas | Opcode visits | Primary words | Live / padded images | Primary tiles | Witness generation ms |
|---:|---:|---:|---:|---:|---:|---:|
| 1,024 | 45,064 | 13,316 | 624,815 | 1,620,431 / 1,835,161 | 36 | 143.54 |
| 2,048 | 90,120 | 26,628 | 1,249,455 | 3,240,399 / 3,670,169 | 36 | 283.89 |
| 3,072 | 135,176 | 39,940 | 1,874,095 | 4,860,367 / 7,274,649 | 55 | 431.60 |
| 4,096 | 180,232 | 53,252 | 2,498,735 | 6,480,335 / 7,340,185 | 36 | 572.59 |

The bytecode executes accumulator := (accumulator + increment) XOR mask modulo 2²⁵⁶, decrementing a counter through a real JUMPI loop and ending with POP/STOP. Each iteration executes thirteen opcodes. Actual stack, code, jump-bitmap and control histories are linked through the mandatory permutation argument and fixed public boundary. The [existing trace generator](https://github.com/morgana-gpt/zoltraak/blob/a1e9011e29c12a7ad1acd3a4935f478ae0e62a8f/benchmarks/word-chiplets/evm_loop_trace.rs#L118-L456) checks an independent stack recurrence and successor control at every step.

All 374 source bodies remain declared; twelve are visited. Seventeen source bodies declare the BE Keccak family and all have zero visits. They are retained in the actual public key/registry rather than removed for the benchmark. This workload executes no Keccak, SHA3, storage, memory expansion, signature validation or transaction admission. [component-visits.csv](component-visits.csv) preserves every declared source's visits, width and local chiplet calls. All four modes have exactly matching live/padded image counts at each size. The 3x trace has more primary tiles and greater secondary padding than 4x.

Witness generation is timed separately, including the named-input/history-map execution and source witness/admission work. At 4x its median is 572.59 ms, longer than every complete-prover median. No memoization, chunking or new generator change was added by this comparison. Source compilation and per-salt public key preparation are separate; 4x key preparation medians are approximately 49–51 ms per mode. Preparing public histories is outside the verifier timer.

## Current 4x prover phase medians, milliseconds

| Phase | Default direct | Factored direct | Staged native bypass | Fused frontier/T2 |
|---|---:|---:|---:|---:|
| Primary packing | 20.32 | 19.10 | 17.89 | 20.16 |
| Fused matrix + secondary image generation | 18.83 | 19.86 | 18.08 | 20.37 |
| Commitment + OOD | 34.67 | 35.87 | 35.58 | 33.24 |
| Local arithmetic families, sum within each sample | 76.14 | 79.44 | 76.07 | 77.08 |
| Permutation argument | 4.13 | 4.21 | 3.98 | 4.12 |
| Transport preparation/reduction | 172.93 | 10.26 | 203.90 | 324.59 |
| Final opening | 174.82 | 320.35 | 54.66 | 69.44 |

These are independently aggregated phase medians and must not be added to reconstruct an outer median. The outer timer includes primary packing, commitment/OOD, local chiplets, both full-E permutation lanes, the selected tiling/matrix transport, complete WHIR opening and return cleanup. The transport row has different internal work in each architecture; it is not a T2-only cost. All full profiles, including staged subphases and allocation/geometry diagnostics, are retained in the four report JSON files and [word-phases.csv](word-phases.csv). No cause is assigned to time outside measured spans.

## Reproduction and limits

Frozen compiled source: 99ec1fc18c860e350a992952f55d17d413d8bca1. The [mode selection and complete proof calls](https://github.com/morgana-gpt/zoltraak/blob/a1e9011e29c12a7ad1acd3a4935f478ae0e62a8f/benchmarks/word-chiplets/evm_loop_matrix.rs#L15-L32) use the current DSL linker. The [measurement/control loop](https://github.com/morgana-gpt/zoltraak/blob/a1e9011e29c12a7ad1acd3a4935f478ae0e62a8f/benchmarks/word-chiplets/evm_loop_matrix.rs#L145-L228) fixes the full catalogue and unchanged per-salt witness. The [runner](https://github.com/morgana-gpt/zoltraak/blob/a1e9011e29c12a7ad1acd3a4935f478ae0e62a8f/benchmarks/word-chiplets/evm_loop_matrix_run.py#L45-L123) hash-checks all 92 frozen libraries, records actual commands and waits/reaps each process, with termination cleanup on cancellation.

All modes use four observed native/four Rayon workers, System allocation, a 24 GiB address-space cap and unchanged pinned rate, 125-bit round-by-round target and grinding. No proof stage is omitted. Each size uses a fresh process. Peak RSS is 305.49 / 551.54 / 789.30 / 716.55 MiB; each process includes compilation, all four keys, witness generation and false-proof controls, so these are not per-mode or proof-only peaks. No witness-size verifier hint was added; verification still traverses the relevant public layout/matrix descriptors and is not claimed logarithmic for arbitrary public plans.

The public statement fixes initial/final stack/code/bitmap/control resources. This remains a connected arithmetic/control subset, not signed-transaction, authenticated Ethereum roots, full opcode or block validation. The new 374-source/frozen-runtime results do not establish a host-generator or kernel speedup against the earlier 344-source run. Full evidence and proof bytes remain at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/evm-loop-current-matrix-v1`; [manifest.json](manifest.json) binds source, catalogue, library, command, proof and boundary hashes. Reproduce with `evm_loop_matrix_run.py RUNTIME_MANIFEST CATALOGUE FRESH_OUTPUT` and extract with `evm_loop_matrix_summary.py RUN FRESH_OUTPUT`.
