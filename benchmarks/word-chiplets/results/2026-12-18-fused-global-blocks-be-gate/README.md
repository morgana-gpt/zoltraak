# Global disjoint coefficient blocks on the checked BE runtime

The global-block producer passes its independent dense oracle and combined complete-proof gate on the checked BE dependency graph. Old and new BE/LE streams are preserved. Performance and adoption remain pending a balanced comparison; the earlier per-row scheduler's many-small regression is retained in its [published report](../2026-12-18-fused-prefix-comparison/README.md).

The focused [source change](https://github.com/morgana-gpt/zoltraak/blob/1d06309c9d36be78abd61903761b5310822e1d4c/src/word_chiplets/fused_coefficients.rs#L427-L545) replaces the sequential row fill with one global list of disjoint mutable row slices, each at most 4,096 E128 coefficient entries. Every job applies its row's intersecting route pieces in the original order. The same complete Q row is subsequently globally folded; no per-piece witness is introduced. All borrows are safe Rust and no pool dispatch is nested.

Immutable repeated low-point/length tensors are selected within a 16 MiB retained tensor budget. Selection is prover work/scratch only; no cache budget rejects a statement or changes its key. A miss constructs only its dyadic intersection tensor, at most 4,096 entries / 64 KiB per worker. For an intersection beginning at original dense address D with length 2^e, its coefficient is scale·Phi(eq(p[e..],D>>e)·eq(p[..e],u)). The [actual fallback](https://github.com/morgana-gpt/zoltraak/blob/1d06309c9d36be78abd61903761b5310822e1d4c/src/word_chiplets/fused_coefficients.rs#L504-L528) keeps every fixed high-address selector inside Phi, with outer scale outside. Ordinary and general Frobenius terms remain independent even when their low tensors match. The public routed coefficient MLE, original Q table, verifier, key and transcript are unchanged. Initial E128 image/weight tables are still materialized.

The leaf is based exactly on accepted BE source `ebb8aa61f044a6e788d0115992008e4eb34afa61`. Core commit `1d06309` changes only the coefficient file and the expanded oracle/runner; it does not rebase unrelated experimental history. The donor/PCS/verifier fork stays at `202fbd13`, while shared primitives/parallel/Fiat–Shamir stay at `14dd273`. The same direct source oracle passes with both the older and checked BE libraries.

| Gate | Result |
|---|---|
| Dense algebra and exact Q | 20 geometries, 140 routed-MLE queries, 140 full quadratic polynomials, 584 globally folded-row snapshots, 20 masked affine handoffs |
| Budgets and block boundaries | 0/64-byte/16-MiB cache budgets, 24 long coefficient materializations at 0/1/4,095/4,096/4,097/8,193 visits |
| Malformed routing | Four rejections |
| Retained generic fused files | All 63 valid/false/targeted-corruption streams byte-identical |
| Previous transport formats | 20 short + four large staged streams and two legacy anchors byte-identical |
| Million-ADD anchor | Valid and generated false-sum streams byte-identical; false-sum and trailing proofs reject |
| BE controls | 15 accepted complete proofs, 11 generated false proofs reject; all 18 retained BE files byte-identical |
| Actual changed-kernel BE coverage | Fused counts 1 and 513 accept; generated fused midpoint proof rejects |
| LE and unrelated side 17 | All 12 retained valid/false streams byte-identical |

The BE gate uses the accepted nine-line fused-control harness leaf `5ea1337b`, imported without another overlapping harness. The runtime-base checkout initially lacked that later helper; this provenance difference was corrected before the combined gate. This checks the distinguished BE permutation interface and global binding, without claiming EVM SHA3/sponge integration or a formal Lean proof.

A homogeneous diagnostic confirms one retained 16 MiB tensor, 1,282 globally schedulable blocks, 1,280 cached intersections and two one-entry fallback tensors. That observation validates the new scheduling geometry; no throughput claim is drawn from a diagnostic sample. There is no new protocol round, grinding change, witness-size verifier hint, primary acceptance limit or automatic mode selection. Existing experimental family/primary limits remain.

[combined-gate.json](combined-gate.json), [runtime-manifest.json](runtime-manifest.json), [math-manifest.json](math-manifest.json), [math-run.log](math-run.log), [generic-gate.json](generic-gate.json), [fused-checks.json](fused-checks.json), [be-le-manifest.json](be-le-manifest.json), [be-checks.json](be-checks.json) and [homogeneous-manifest.json](homogeneous-manifest.json) retain exact source/library/driver/proof hashes and commands. The optimized producer build passed in 55.24 seconds from `7f0e07b`; later commits affect control helpers/evidence only. Four native/four Rayon workers, System allocator and an external 24 GiB cap are used. Binaries, Cargo records and proofs remain under `/home/codex/work/evm-message-proof-artifacts/word-chiplets/fused-global-blocks-be-v1` and are not committed.
