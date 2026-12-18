# Matched old Rs64 and current word ADD/AND, varying source fragmentation

The current word path is close to old Rs64 for two large source components, but loses substantially on the skewed partition. At identical logical work and dense chiplet occupancy, complete proving medians are:

| Source distribution | Old RCS/Rs64, without chiplet T2 | Current direct word | Word / old | Old / word verification |
|---|---:|---:|---:|---:|
| Few large | 126.35 ms | 127.89 ms | 1.01× | 4.88 / 4.86 ms |
| Many small | 156.62 ms | 171.62 ms | 1.10× | 5.08 / 8.09 ms |
| Skewed | 182.37 ms | 421.20 ms | 2.31× | 5.87 / 11.89 ms |

This is a material remaining source-fragmentation problem. The skewed word slowdown is concentrated in public descriptor/batching and the final opening. Dense chiplet occupancy alone does not establish load-balancing efficiency.

All 24 sampled complete proofs verify. Six separately traced proofs are byte-identical to their measured salt-1 proofs. Eighteen fresh complete proofs with a wrong ADD result, wrong AND result or wrong nonce reject. No compile or proof control failed.

## Exact scope and fixture

Both backends use the same accepted combined runtime, source `7780152c65e3ca9e463449ac5ff0710b1a0b9e7c`, including factored cubic arithmetic, row-grain fold, packed-primary fused M/T2 and reserved stack capacity. There is no library rebuild for this benchmark. The old backend uses the actual RCS/Rs64 Boolean prover; the word backend uses the current direct factored opening with its public basis selection. Both include primary packing, base commitment/OOD, permutation and the complete final opening. This is an arithmetic bag with an entry receipt, not EVM execution or an authenticated arithmetic call tree.

Every condition has 262,144 nonoverflowing u64 additions and 262,144 bitwise ANDs, with identical three-word frames `[a,b,result]`. The old ADD relation is the shared [old_new_add.rs definition](https://github.com/morgana-gpt/zoltraak/blob/e6407bba462194dc1b8d1a5fb9b40791c91cb4cb/benchmarks/word-chiplets/old_new_add.rs#L62-L67) with 65 Boolean rows, including the initial linear condition and final zero carry. Old AND has [exactly 64 bit-product equations](https://github.com/morgana-gpt/zoltraak/blob/e6407bba462194dc1b8d1a5fb9b40791c91cb4cb/benchmarks/word-chiplets/mixed_add_and.rs#L103-L112). The word ADD ports are `[a,b,sum,0,a XOR b XOR sum]`; word AND ports are `[a,b,a AND b]`. No FieldMul surrogate is used. The arithmetic relation has 33,816,576 Boolean row-instance conditions on either side; old per-component power-of-two row padding gives 50,331,648 padded row-instance positions. These are geometry counts, not separately measured operation costs.

There are 128 declared ADD components, 128 declared AND components and one entry in every condition. Entry remains component index 1, so both permutation arguments match exactly the tuple `[0,1,nonce]`. Canonical family/global invocation indices determine the inputs independently of source partition; all four salted logical checksums match across conditions.

| Distribution, per family | Visit counts | Arithmetic components with nonzero counts |
|---|---|---:|
| Few large | One × 262,144; 127 × zero | 2 total |
| Many small | 128 × 2,048 | 256 total |
| Skewed | One × 196,608; four × 517; 123 × 516 | 256 total |

Every condition commits 1,572,865 primary words. Both backends have a 2,097,152-word commitment domain; the word PCS writes 1,605,632 words. Word images have 2,097,154 live and 2,097,172 padded words in every condition. The arithmetic families are fully occupied at 262,144/262,144 each; the 18 extra image words are fixed padding for unvisited families/side tables. The mixed regression is not explained by a different dense chiplet population or large image padding.

## Opening and public-layout growth

| Condition | Primary tiles, both backends | Arithmetic T2 tiles | Additive source maps | PCS basis | Shared groups / scalar columns |
|---|---:|---:|---:|---|---:|
| Few large | 5 | 2 | 6 | Factored | 2 / 258 |
| Many small | 513 | 256 | 768 | Factored | 32 / 4,098 |
| Skewed | 1,041 | 520 | 1,560 | Identity | 0 / 32,769 |

Three source-word maps are produced per arithmetic visit tile. The identity basis caps the earlier basis explosion, but descriptor preparation and opening costs still grow sharply. It does not remove the composed verifier polynomial.

| Word phase, measured median | Few large | Many small | Skewed |
|---|---:|---:|---:|
| Primary packing | 9.21 ms | 5.91 ms | 7.80 ms |
| Fused M + T2 data generation | 2.93 ms | 3.99 ms | 3.89 ms |
| Commitment + OOD | 33.06 ms | 21.55 ms | 29.72 ms |
| Public batching / transpose | 0.10 ms | 10.76 ms | 86.15 ms |
| Complete final opening | 56.31 ms | 107.09 ms | 260.09 ms |

These independently aggregated medians must not be summed to reconstruct a sampled total. Full per-family arithmetic times and all old/word diagnostic phase paths are retained in the data. The M + T2 generation scope is not a T2-only proof cost; direct mode authenticates both tilings and the matrix in its composed final functional.

Old source/key preparation took approximately 15.3–15.7 / 127.9–128.7 ms; word source-plus-diagnostic-geometry/key preparation took 0.21–0.96 / 0.39–0.53 ms. These are single preparation observations outside proof timers, not warmed key-preparation medians. Each process retains both keys. Peak process RSS was 206.55 MiB few-large, 248.26 MiB many-small and 387.47 MiB skewed; these are combined-process peaks, not isolated backend peaks.

## Reproduction and limits

System allocator, four native workers and four Rayon workers were observed. The rate and grinding settings match on both sides, with 128-bit challenge fields and the pinned 125-bit round-by-round target. Each backend has one warmup and three fresh deterministic measured salts; order alternates per salt. Each distribution runs in a fresh process with a 24 GiB address-space cap. Key construction and shared frame generation are outside proof timers; primary packing and return-scope cleanup are inside both outer proof timers.

Use `mixed_add_and_run.py ACCEPTED_RUNTIME_MANIFEST FRESH_OUTPUT`. [manifest.json](manifest.json) freezes every linked library, source hash, command, proof hash and per-process RSS. [summary.json](summary.json) indexes all medians and geometry; [few_large.json](few_large.json), [many_small.json](many_small.json) and [skewed.json](skewed.json) retain the samples, exact counts and separately traced stage paths. Local binaries and proof bytes are under `/home/codex/work/evm-message-proof-artifacts/word-chiplets/mixed-add-and-v1`; they are not committed. A staged/composed comparison on this exact skewed fixture is the next bounded investigation; no further tuning or staged performance claim is included here.
