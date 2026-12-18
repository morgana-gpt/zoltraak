# Fresh nine-cell old Rs64 / direct word / staged word comparison

All nine cells use the same frozen frontier-kernel runtime and identical logical ADD/AND work. Direct word is the faster word mode for few-large and many-small; staged word is substantially faster for skewed. Old Rs64 remains the fastest prover in all three distributions. This does not establish load balancing as complete.

| Complete proving median | Old RCS/Rs64 | Direct word | Staged native bypass |
|---|---:|---:|---:|
| Few large | 118.35 ms | 124.76 ms | 162.36 ms |
| Many small | 151.17 ms | 167.98 ms | 177.20 ms |
| Skewed | 171.63 ms | 406.79 ms | 196.89 ms |

| Complete verification median | Old RCS/Rs64 | Direct word | Staged native bypass |
|---|---:|---:|---:|
| Few large | 4.99 ms | 4.89 ms | 6.70 ms |
| Many small | 5.08 ms | 8.42 ms | 7.29 ms |
| Skewed | 5.89 ms | 11.86 ms | 8.20 ms |

The matched skewed staged prover remains 14.7% slower than old Rs64. Direct word is 5.4% slower than old for few-large and 11.1% slower for many-small. On many-small, staging improves word verification but makes proving slower. The earlier 167.46 ms staged result came from a separate parent/candidate process comparison; it is not substituted for this matched 196.89 ms cell and established no old-RCS parity.

All 36 sampled complete proofs verify. Nine separately traced proofs are byte-identical to their measured salt-1 proofs. All 27 actual generated wrong-ADD, wrong-AND or wrong-nonce proofs reject. Canonical salted inputs match every cell, and each backend occupies each measured order position exactly once. No compile or proof control failed.

## Exact fixture, scope and public geometry

Each distribution has 262,144 nonoverflowing u64 ADD and 262,144 bitwise AND invocations, three committed words per invocation, 128 declared source components per family and one entry. Per-family counts are one ×262,144 plus 127 zeros for few-large; 128 ×2,048 for many-small; and one ×196,608 plus four ×517 plus 123 ×516 for skewed. Source component inventory remains 257. Entry stays at index 1 and both arguments match the actual tuple `[0,1,nonce]`.

Old ADD uses the [shared 65-row nonoverflowing relation](https://github.com/morgana-gpt/zoltraak/blob/936979dc028043ba402ec933c5edc869cc8da286/benchmarks/word-chiplets/old_new_add.rs#L62-L67); old AND uses [64 explicit bit-product equations](https://github.com/morgana-gpt/zoltraak/blob/936979dc028043ba402ec933c5edc869cc8da286/benchmarks/word-chiplets/mixed_add_and.rs#L103-L112). Word ADD uses `[a,b,sum,0,a XOR b XOR sum]` and word AND `[a,b,a AND b]`. No FieldMul surrogate or omitted relation is used. This is an arithmetic bag with a public entry receipt, not EVM execution, opcode fusion or an authenticated arithmetic call tree.

Both backends include primary packing, commitment/OOD, permutation and the complete final opening. Staged mode includes the extra ring frontier, T2, sparse matrix, T1 and ordinary PCS opening. Both full-E permutation lanes remain authenticated. The runtime source is `86caf2041c0b8350b341576876c2486d1685307e`; all libraries were hash-checked from its frozen manifest, with no library rebuild. Both word modes use the same improved frontier kernel where applicable; the kernel is not a new direct-mode protocol.

Every cell commits 1,572,865 primary words into a 2,097,152-word domain. Word PCS written length is 1,605,632 words. All word cells have exactly 2,097,154 live /2,097,172 padded image words. Arithmetic chiplet occupancy is 262,144/262,144 for each family; 18 extra image words are fixed padding for unvisited families/side tables. Large secondary padding is not the source of the skewed direct regression.

| Public distribution geometry | Few large | Many small | Skewed |
|---|---:|---:|---:|
| Live arithmetic source components | 2 | 256 | 256 |
| Primary tiles, old and word | 5 | 513 | 1,041 |
| Arithmetic T2 tiles | 2 | 256 | 520 |
| Direct additive maps | 6 | 768 | 1,560 |
| Direct PCS scalar columns | 258 | 4,098 | 32,769 |
| Direct basis | Factored | Factored | Identity |
| Staged PCS point terms / A payload | 2 /2 KiB | 2 /2 KiB | 2 /2 KiB |

Direct mode's sparse bases have two shared kernel groups for few-large and 32 for many-small; identity is selected for skewed. Staging keeps scalar handoffs and avoids source-word additive PCS maps. Verification still traverses public tiles/matrix entries: constant scalar handoffs do not imply logarithmic work independent of public-key size. No witness-size hint is added.

## Measured phase context

| Word median scope | Few direct | Few staged | Many direct | Many staged | Skew direct | Skew staged |
|---|---:|---:|---:|---:|---:|---:|
| Public batching / transport | 0.11 ms | 53.73 ms | 10.72 ms | 81.11 ms | 85.85 ms | 79.86 ms |
| Complete final opening | 56.15 ms | 48.07 ms | 102.98 ms | 44.34 ms | 259.87 ms | 43.60 ms |

| Staged transport median | Few large | Many small | Skewed |
|---|---:|---:|---:|
| Extra ring frontier | 32.41 ms | 27.33 ms | 36.80 ms |
| T2 rounds | 9.15 ms | 37.98 ms | 25.87 ms |
| Visit projection | 5.64 ms | 9.74 ms | 10.10 ms |
| Matrix rounds | 0.11 ms | 0.12 ms | 0.11 ms |
| T1 rounds | 5.55 ms | 5.53 ms | 6.19 ms |

Source fragmentation still affects staged T2 despite identical dense family populations. The matrix is negligible in this fixture. Independently aggregated medians must not be summed to reconstruct a sampled outer time. Every cell's ranges, individual samples, per-family costs, actual capacities and separately traced inclusive/exclusive old/word phase paths are retained in the data.

Old key preparation is 126.90–128.21 ms per distribution; direct/staged word key preparation is 0.37–0.54 ms. Those are single observations outside proof timers, not warmed preprocessing medians. Combined-process peak RSS, with all three keys and negative controls, is 219.20 MiB few-large, 252.47 MiB many-small and 385.84 MiB skewed; it is not a per-backend peak comparison.

## Public structural selection proposal, not an implementation

The evidence supports keeping direct mode for a compact sparse composed basis, and considering staging when public routing/source fragmentation would force a large identity closure. The intermediate many-small case is a prover/verifier tradeoff, so it does not justify one universal threshold or winner. No automatic mode/default change is made here.

Any future planner should use the pre-commitment public program and counts: symbolic local-query roles, free visit axes, fixed address selectors, tile/edge counts and PCS lane geometry. It may estimate shared low/mid kernel classes and identity closure size. It must select the keyed proof format before W is committed, rather than inspect private witnesses, post-commitment proof timings or actual challenge values. More relation families are needed before generalizing this boundary beyond these ADD/AND cases.

## Reproduction

System allocator; observed four native and four Rayon workers; unchanged rate/grinding with 128-bit challenge fields and the pinned 125-bit round-by-round target. One warmup plus three fresh deterministic salts per backend. The three measured rounds cyclically put each backend first, second and third, using one shared frame generation per salt. [Cyclic execution and complete verification](https://github.com/morgana-gpt/zoltraak/blob/936979dc028043ba402ec933c5edc869cc8da286/benchmarks/word-chiplets/mixed_matrix.rs#L95-L128), [byte diagnostics and generated false proofs](https://github.com/morgana-gpt/zoltraak/blob/936979dc028043ba402ec933c5edc869cc8da286/benchmarks/word-chiplets/mixed_matrix.rs#L131-L166).

Each distribution runs in a fresh process with a 24 GiB address-space cap. Shared source/frame generation and key preparation are outside proof timers; primary packing and return-scope cleanup are included in the authoritative outer timer. Only three measured salts per cell are available; this is not a tail-latency or real-EVM workload study.

Run `mixed_matrix_run.py FROZEN_KERNEL_RUNTIME_MANIFEST FRESH_OUTPUT`. [manifest.json](manifest.json) records all immutable library/source/command/proof hashes, process RSS, checksum equality and measured order assertions. [summary.json](summary.json) indexes every median, range and geometry. [few_large.json](few_large.json), [many_small.json](many_small.json), [skewed.json](skewed.json) contain all nine cells and traces. Local binaries and proofs remain at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/mixed-matrix-v1` and are not committed.
