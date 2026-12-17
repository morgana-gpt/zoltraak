# Removing fixed prover overhead

The initial small nested-message measurements spent most proving time on
matrix work independent of the message's active component count. Two focused
changes remove that overhead while preserving the complete proof bytes.

These tables use a portable x86 build. The subsequent
[native CPU comparison](Prover-scaling.md#native-cpu-baseline) preserves the
same key and proof bytes while removing much of the software arithmetic cost.

The [inactive-source identity](Prover-inactive-components.md) skips zero-visit
source projections and folding, then reconstructs their matrix values before
component interpolation. The [sparse-support constructor](Concrete-sparse-support-cache.md)
builds the same authoritative graph/key and retains the normalized support of
that same consumed construction input. The graph remains authoritative;
deserialized and directly authored keys retain the existing expansion fallback.

## Combined measurements

Both changes were first measured separately, then combined on the same
897-component program, source frames and independent public claims. Each
combined proof verifies and is byte-identical to the corresponding baseline.
Program ID, statement, header and metadata also match exactly.

| Stage | Success before → combined | Revert before → combined |
| --- | ---: | ---: |
| Source compilation | 4.955 → 4.974 s | 4.931 → 4.967 s |
| Validation, key setup and packing | 18.668 → 19.385 s | 18.796 → 19.322 s |
| Cold prove | 21.155 → 6.145 s | 21.104 → 5.703 s |
| Verify | 0.212 → 0.211 s | 0.204 → 0.207 s |
| Universal contraction | 9.616 → 1.387 s | 9.621 → 1.327 s |
| Cold scatter/maps | 7.475 → 0.453 s | 7.476 → 0.452 s |
| Proof bytes | 114,529 → 114,529 | 106,609 → 106,609 |
| Peak resident memory | 2,732,444 → 2,510,068 KiB | 2,728,224 → 2,510,892 KiB |

Construction includes approximately 0.83 seconds normalizing retained support;
that work remains visible before proving. Setup plus cold prove decreases from
39.823 to 25.530 seconds for success and 39.899 to 25.025 seconds for revert.
Source compilation is a further separate stage. Key construction is reusable
across messages sharing the same program.

These are individual measured runs with protocol fourteen, the ordinary
Boolean profile, inverse-rate log one, 24 backend threads, 48 Rayon threads and
generic x86_64 release settings. The [measurement record](Prover-overhead.json)
includes build settings, phase times and hashes. No new proof parameters,
component semantics or public-input interface are introduced.

## Workload meaning

The success case consumes 14,749 execution gas across 25 EVM opcode steps,
with nested CALL, storage/log handling and authenticated state/code/output
boundaries. Its proof includes 445 source component visits and seventeen
Keccak permutations. The [workload snapshot](Concrete-finalization-pass.md)
explains its gas allowance, exact opcode mix and excluded transaction admission.
This remains a small selected case. Larger workloads and varied active families
are needed for a general throughput estimate.

The subsequent [fixed-key scaling study](Prover-scaling.md) repeats this exact
closed component workload one to four times. It finds a large remaining fixed
cost within the unchanged minimum PCS domain; that experiment does not model
transaction batching or a larger admitted transaction.
