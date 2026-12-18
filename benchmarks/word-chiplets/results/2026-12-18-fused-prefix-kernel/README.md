# Exact routed-prefix sharing and flat weight blocks

The bounded fused-coefficient kernel passes the dense oracle and retained complete-proof gates. It shares only exactly equal low-point/length tensors and changes the weight-work dispatch, preserving all keys, transcripts and fields. There is no default-mode or security change. A balanced performance comparison is still pending.

The [cache](https://github.com/morgana-gpt/zoltraak/blob/5d5ec6616504c97c0e1e5e350851e9e0a53b45ac/src/word_chiplets/fused_coefficients.rs#L300-L361) retains only planned repeated prefixes, releases each at its last use and has a 16 MiB prover-scratch budget. A full, small or disabled cache computes the same uncached tensor. This budget never rejects a program/proof or changes a key. It bounds retained cache storage, not all live arrays or temporary fallback allocation. Original maps, high address factors and output scales remain independent.

Row allocation/zeroing is one flat parallel dispatch. The [fill pass](https://github.com/morgana-gpt/zoltraak/blob/5d5ec6616504c97c0e1e5e350851e9e0a53b45ac/src/word_chiplets/fused_coefficients.rs#L435-L486) then processes canonical rows and their contributions in order, with disjoint 4,096-word chunks as the only parallel unit. It never nests dispatch in the pinned pool. Every overlapping routed contribution still accumulates into the same canonical row, which is subsequently globally folded. The initial E128 image and coefficient tables remain materialized; map precomposition is a separate candidate.

The gate passes:

| Scope | Result |
|---|---|
| Dense oracle | 20 geometries, 140 routed-MLE queries, 140 complete quadratic polynomials, 584 global folded-row snapshots, 20 masked affine handoffs |
| Cache budgets | 0, 64 bytes and 16 MiB match the same dense coefficients |
| Block boundaries | 24 materializations over 0, 1, 4,095, 4,096, 4,097 and 8,193 visits |
| Independent maps/selectors | Shared low points with different high selectors, ordinary/Frobenius maps and output scales match direct enumeration |
| Malformed routes | Four rejected |
| Previous formats | 20 short + four large staged streams and two legacy anchors byte-identical; 80 malformed/trailing and four generated false proofs reject |
| New fused format | All 63 retained valid, generated-false and targeted-corruption files byte-identical |
| Homogeneous anchor | Warmup and retained million-ADD proof accept; actual false-sum and trailing proofs reject in both reference/candidate |
| Homogeneous byte checks | Both valid and generated false-sum streams are identical across reference/candidate |

The fused controls retain the previously published 17 complete program cases, 34 cross-mode checks, 68 malformed/trailing checks, 15 generated false program proofs, eight generic long-selector proofs with 21 generated false claims, three empty/nonzero-target producer rejections and a zero-coefficient terminal-image mutation. Generic transport cases do not claim opcode semantics. Full-E permutation uses both K lanes and the existing affine M/T1/WHIR suffix is unchanged.

The corrected span guard now emits the exact homogeneous geometry: seven original functionals/routing pieces, two low-prefix groups, 5,242,882 requested prefix words versus 1,048,577 distinct words. Runtime cache statistics are five hits, two misses and exactly 16,777,216 peak retained bytes. The prior diagnostic's missing-counter issue is therefore resolved in this compiled candidate.

One warmed retained-proof diagnostic records coefficient wall time 93.33 ms reference versus 67.47 ms candidate; complete proving is 382.95 versus 350.29 ms. These are single sequential diagnostic samples with tracing, not medians or a causal full-proof speedup claim. Candidate wall scopes are 15.87 ms allocation dispatch, 14.98 ms low-prefix accesses/construction and 36.07 ms scale/map/accumulation; map preparation is 0.49 ms. Its allocation-worker sum is 57.82 ms and must not be added to those wall scopes or compared as a wall span. The earlier row-worker sums and these new flat-dispatch wall spans have different boundaries.

Per-runtime process peak RSS is 471,392 KiB reference and 422,604 KiB candidate, including key/witness preparation, warmup, traced proof and false-proof generation. This is diagnostic process memory, not a per-phase allocation or a general capacity claim. Initial fused E128 image/weight payloads remain unchanged. The next planned comparison balances old RCS/Rs64, reference fused and candidate fused on the established few/many/skew/million-ADD conditions, using the same proof scope and actual false controls.

[gate-manifest.json](gate-manifest.json), [runtime-manifest.json](runtime-manifest.json), [math-manifest.json](math-manifest.json), [math-run.log](math-run.log), [keyed-checks.json](keyed-checks.json), [old-format-checks.json](old-format-checks.json), [homogeneous-manifest.json](homogeneous-manifest.json) and both diagnostic JSON files retain exact commands, source/dependency/proof hashes and complete outputs. Compiled producer source is `5d5ec66`; subsequent runner-only commits are `0dbd70c` and `f5f7e0c`. The optimized build passed in 57.40 seconds. Four native/four Rayon workers, System allocator and an external 24 GiB cap are used. Binaries/proofs remain at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/fused-prefix-v1`; no generated library is committed.
