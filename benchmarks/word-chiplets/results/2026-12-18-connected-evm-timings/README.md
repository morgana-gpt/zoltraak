# Connected EVM transport timings

This is a balanced complete-prover comparison on actual EVM bytecode,
stack/code/bitmap histories and one connected control chain. All 80 sampled
proofs verify. The [execution gate](../2026-12-18-connected-evm-loop/README.md)
separately accepts nine complete proofs, rejects 27 generated false proofs
and preserves six prior direct/staged streams.

## Complete proving, milliseconds

| Iterations | Default direct | Factored direct | Staged | Fused |
|---:|---:|---:|---:|---:|
| 1024 | 185.50 | 233.37 | 228.97 | 243.08 |
| 2048 | 320.87 | 492.91 | 300.79 | 320.12 |
| 3072 | 443.18 | 766.21 | 387.17 | 400.46 |
| 4096 | 506.87 | 512.78 | 412.39 | 552.16 |

## Complete verification, milliseconds

| Iterations | Default direct | Factored direct | Staged | Fused |
|---:|---:|---:|---:|---:|
| 1024 | 115.90 | 20.58 | 44.59 | 47.31 |
| 2048 | 117.60 | 21.43 | 45.49 | 47.71 |
| 3072 | 175.86 | 23.07 | 45.87 | 47.65 |
| 4096 | 119.16 | 21.26 | 45.60 | 47.17 |

Each cell has one warmup and four measured salts. Cyclic order places each
of the four modes in each measured position exactly once. Frames are
generated once per salt and borrowed unchanged by all four modes. Default
direct is the original composed boundary; factored direct explicitly uses
the opt-in factored boundary. Staged is native-bypass transport, and fused
is the new local-functional/T2 reduction. No automatic selection or default
change is made. These data contain no old Boolean RCS baseline.

The 4,096-iteration staged median is 412.39 ms for 180,232 execution gas;
fused is 552.16 ms on that same work. At 1,024 iterations default direct is
the faster measured prover; staging is faster at the three larger sizes.
Factored direct has substantially lower measured verification cost. The
3,072-iteration factored prover regresses despite less logical work than
4,096: its measured range is 718.13–798.30 ms, versus 512.78 ms median at
4,096. This is an observed public-layout/transport performance problem,
not evidence of a cheaper logical execution. Its exact phase data are kept
for attribution; this report does not assign the whole difference to T2.

## Workload, data footprint and witness generation

| Iterations | Gas | Opcode visits | Primary words | Live / padded images | Witness generation ms |
|---:|---:|---:|---:|---:|---:|
| 1024 | 45,064 | 13,316 | 624,815 | 1,620,431 / 1,835,086 | 200.38 |
| 2048 | 90,120 | 26,628 | 1,249,455 | 3,240,399 / 3,670,094 | 405.90 |
| 3072 | 135,176 | 39,940 | 1,874,095 | 4,860,367 / 7,274,574 | 601.00 |
| 4096 | 180,232 | 53,252 | 2,498,735 | 6,480,335 / 7,340,110 | 796.50 |

The workload is the [existing loop generator](https://github.com/morgana-gpt/zoltraak/blob/822b63a9a3c33b5fdfa01fbd81819681607b651e/benchmarks/word-chiplets/evm_loop_trace.rs#L118-L456).
It executes thirteen opcodes per iteration and checks the recurrence
accumulator := (accumulator + increment) XOR mask modulo 2²⁵⁶. The final
counter-zero branch falls through to POP/STOP. This is arithmetic/stack/
control execution, without storage, memory expansion or signature checks.
All 344 source bodies are declared; twelve are visited. Exact visits and
per-body primary widths are in `component-visits.csv`.

All four modes have identical live/padded image counts within each size.
At 3,072 iterations image padding is about 49.7% of live images; at 4,096
it is about 13.3%. The nearly identical padded image areas do not explain
all differences in transport cost. Source fragmentation and composed
opening geometry remain material. The generic named-input/history-map
witness generator also grows linearly and at 4,096 takes 796.50 ms in
median, longer than all four prover medians at that size.
That is a measured generator bottleneck; no input-only memoization or
specialized trace-generation optimization is implemented here.

Proving includes packing, commitment/OOD, local chiplets, both full-E
permutation lanes, selected matrix/tiling transport and the complete WHIR
opening. The authoritative outer timer includes return-scope cleanup.
DSL compilation, source/key preparation and witness generation are outside
that timer and retained separately. Verification times measure the complete
`WordProgram::verify` call with a prepared public key/statement. Preparing
those admitted resource snapshots is outside the verification timer.

The public boundary fixes initial/final control and stack/code/bitmap
snapshots and actual STOP halt. Intermediate steps match internally. This
is not signed-transaction, authenticated state/code-root or full-block
validation. No Lean/EVM equivalence theorem or full opcode coverage is
claimed by a successful benchmark proof.

## Reproduction and evidence

The frozen producer is 81eaa7abc85080043eb1f1ec37a317918e8bba17. Four native
and four Rayon workers, System allocation and unchanged security/grinding
settings are used. Each size runs in a fresh process with a 24 GiB address
space cap. Process peak RSS is 283.84 / 458.22 / 668.87 / 625.62 MiB; each
process contains all four keys, catalogue compilation and witness generation,
so these are not per-backend memory measurements. Only four measured salts
per cell are available; min/max ranges are descriptive rather than
confidence intervals.

`manifest.json` binds all source/library/command/proof hashes. The four raw
reports retain every sample, component inventory and complete proving
profile. `ranges.csv` contains full proving/verification ranges and
`word-phases.csv` contains independently aggregated phase medians; those
medians must not be summed to reconstruct an outer median. The retained
proof-control gate applies to the same source families and frozen backend.
The timings introduce no new backend or arithmetic relation.

The [comparison driver](https://github.com/morgana-gpt/zoltraak/blob/d13228851add9f57d7340bff2a033345de2b06a3/benchmarks/word-chiplets/evm_loop_matrix.rs#L1-L144)
and [frozen runner](https://github.com/morgana-gpt/zoltraak/blob/d13228851add9f57d7340bff2a033345de2b06a3/benchmarks/word-chiplets/evm_loop_matrix_run.py#L20-L79)
retain the actual proof calls; native artifacts/proofs remain at
`/home/codex/work/evm-message-proof-artifacts/word-chiplets/evm-loop-matrix-v1`.
