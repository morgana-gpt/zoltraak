# Shared low-lane additive basis: bounded byte-identical diagnostics

Sharing equal low-lane factors removes much of the equal-workload source-fragmentation regression. It does not solve the field-dominant ragged case, and this check does not select a new default. The whole-proof diagnostics retain an unfavorable single-Add observation as well.

| Retained salt-one proof | Ungrouped prover, ms | Grouped diagnostic, ms | Input maps → kernel groups |
|---|---:|---:|---:|
| Equal 4,096, few big | 41.82 | 36.89 | 7 → 2 |
| Equal 4,096, many tiny | 3,422.85 | 317.32 | 1,792 → 128 |
| Equal 65,536, few big | 98.76 | 91.35 | 7 → 2 |
| Equal 65,536, many tiny | 3,576.17 | 323.14 | 1,792 → 128 |
| Field dominant 65,536, many tiny | 7,148.86 | 5,555.40 | 3,584 → 2,688 |
| Single nonoverflowing Add 65,536 | 39.99 | 49.01 | 3 → 1 |

Each grouped entry is one complete-proof diagnostic with exactly the retained input and proof stream, not a fresh benchmark median or a matched warmup/repeat experiment. All six grouped factored proofs are byte-identical to the retained ungrouped proofs and pass full verification. One old-backend proof also remains byte-identical and verifies. The existing independent harness passes 721 mathematical/full-opening checks and 15 rejection controls. No full sweep, axis change, transcript change or default switch was made.

The canonical mixed cases use the current four-word Add fixture with actual final carries, nonunit coefficients, affine constants, and matching family occupancy across source layouts. The single-Add case is the earlier isolated nonoverflowing relation with a public receipt. These scopes must not be conflated with full EVM execution. The new checks use System allocation, four native workers, four Rayon workers and the 24 GiB address-space cap, with unchanged challenge/security parameters.

## Exact change

An opening weight is represented by b(l, x) = sum_t A(l, t) K_t(x), where l is the high lane address and x is the address within a lane. Previously every additive map received its own 128 coordinate functions, even when those functions were identical. If several maps have the same entire low-lane equality factors and support, their K_t are equal and their A coefficients can be added. High-lane selector differences remain in A.

The implementation [groups by all low and middle factor coordinates within a lane, support extent, and in-lane offset](https://github.com/morgana-gpt/leanVM/blob/4b8eac759ef6cdeffdffb17e15ec5c5a4406bc32/crates/experimental_prover/pcs/src/stack_open/basis.rs#L98-L111). It creates one ring projection/lift descriptor per group, keeps every input map's high-lane factors separately, and [accumulates each map's coordinate images into the group's A columns](https://github.com/morgana-gpt/leanVM/blob/4b8eac759ef6cdeffdffb17e15ec5c5a4406bc32/crates/experimental_prover/pcs/src/stack_open/basis.rs#L568-L607). No verifier polynomial or challenge schedule changes. The unchanged proof bytes check that the resulting WHIR messages and openings agree on these fixtures.

| Canonical geometry | Original A payload | Shared A payload | Shared scalar basis terms |
|---|---:|---:|---:|
| Equal, few big | 0.879 MiB | 0.254 MiB | 260 |
| Equal, many tiny | 224.751 MiB | 16.751 MiB | 17,153 |
| Field dominant, many tiny | 450.251 MiB | 338.251 MiB | 346,369 |

Input map count and actual kernel group count are distinct diagnostic fields. A payload is one derived internal matrix size, not peak allocation. The maximum child RSS in this bounded driver run was 2.78 GiB; this is not a matched peak-memory comparison with the earlier whole suite.

The ragged field-dominant case still has thousands of distinct supported low-lane points, so this sharing rule cannot merge most maps. Its PCS stage remains approximately 5.45 seconds. Even the improved equal-many-tiny diagnostic remains slower than the earlier dense-mode samples. A general efficient backend has not yet been established by this change.

Runtime source is `d7f0f25fcd4117773a0c2b948fa85902d11607f0`, pinned to PCS fork `4b8eac759ef6cdeffdffb17e15ec5c5a4406bc32`. Exact compiled libraries, commands, cap and runtime linkage are in [manifest.json](manifest.json); the full profiles and retained proof hashes are in [result.json](result.json); the full-authentication control output is in [math-full.log](math-full.log). Earlier canonical medians and controls remain in the [ungrouped report](../2026-12-18-factored-distribution/README.md).
