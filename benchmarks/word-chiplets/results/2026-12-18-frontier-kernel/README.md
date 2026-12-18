# Exact shared-prefix and parallel frontier kernel

The measured skewed staged frontier improves from **52.85 ms to 28.29 ms** without changing proof bytes. Equality prefixes are shared under exact high-point/length identity; each updated map and input scale remains independent. Complete proof medians in this run are 228.62 / 167.46 ms, but unrelated phases also run faster in the candidate process. **The full 61.16 ms outer difference must not be attributed entirely to this kernel.** The directly localized frontier reduction is 24.56 ms. There is no new matched old-RCS parity claim.

| Complete skewed staged proof | Parent | Candidate |
|---|---:|---:|
| Median outer time | 228.62 ms | 167.46 ms |
| Range | 216.82–231.17 ms | 163.28–184.08 ms |
| Median verification | 8.16 ms | 8.11 ms |
| Median extra frontier | 52.85 ms | 28.29 ms |
| Per-process peak RSS | 148,788 KiB | 149,024 KiB |

The two independent processes each use one warmup and three fresh identical salts. All eight sampled complete proofs verify, all four parent/candidate streams are identical, and both warmed diagnostic streams match their sampled proofs. Inputs, keys, transcript, security, both tilings, matrix and final ordinary PCS point are unchanged. This remains the exact 262,144 ADD +262,144 AND skewed fixture, with its real nonce receipt; no EVM or call-tree claim.

## Directly measured kernel scopes

| Warmed diagnostic | Parent | Candidate |
|---|---:|---:|
| First packed response | 8.48 ms | 8.45 ms |
| First binding, inclusive | 35.74 ms | 10.93 ms |
| Equality-prefix construction/lookups | 13.38 ms | 3.15 ms |
| Weight-map application | 14.54 ms | 4.14 ms |
| Weight allocation/initialization | 6.06 ms | 2.33 ms |
| Value materialization | 1.63 ms | 1.18 ms |
| Later quadratic rounds | 8.92 ms | 7.77 ms |

The first-binding children overlap its inclusive scope. Six prefix hits and two misses are observed, with peak retained prefix payload of 2 MiB. The public payload budget is 16 MiB. Unique prefixes stay temporary; cached tables are evicted on their last consumer. A full or disabled cache computes the original prefix and never rejects a program or changes the proof. Weight updates use disjoint 4,096-element blocks. Zero siblings, odd corrections and globally folded data are unchanged. [Exact key, repeated-use planning, fallback and eviction](https://github.com/morgana-gpt/zoltraak/blob/6ebbf9d3e29db9dce07c3caa538c564386880526/src/word_chiplets/packed_frontier.rs#L139-L210), [disjoint weight updates](https://github.com/morgana-gpt/zoltraak/blob/6ebbf9d3e29db9dce07c3caa538c564386880526/src/word_chiplets/packed_frontier.rs#L212-L222).

The retained prefixes are prover scratch only. They are not a verifier hint, additional witness commitment or mode/default selection. The cache/memory policy never changes acceptance. Allocation timing changes are visible above; their detailed allocator cause was not isolated.

## Exact validation and limits

The actual binder source is compared with independently evaluated dense Boolean-address weights in 26 geometries: 312 bound-array comparisons and their next dense quadratic polynomials, using cache budgets zero, 64 bytes and 16 MiB. Coverage includes zero/one/odd prefixes, virtual high selectors, mixed ordinary/additive terms, different input scales/maps, unequal lengths and 16K records. There are 69 observed shared-prefix hits. The unchanged first packed response is covered by retained complete proof streams rather than a replacement mock kernel.

Twenty short and four large staged streams and two legacy anchors remain identical. Eight long-selector/mixed-term streams also remain identical, with 24 false-claim/trailing controls per library. The exact skewed staged and direct anchors remain identical; three fresh false proofs and two trailing controls reject. No mathematical or proof control failed. The first compile-only standalone harness needed explicit tracing linkage and the private native weight helper included by path; those preflight logs are retained.

Compiled candidate source is `86caf2041c0b8350b341576876c2486d1685307e`; production kernel leaf is `6ebbf9d3e29db9dce07c3caa538c564386880526`. Parent is the frozen diagnostic-only source `32f0020`, itself based on the accepted combined runtime. Both builds use the System allocator, observed four native/four Rayon workers, native CPU code generation, unchanged rate/grinding and the pinned 125-bit round-by-round target. No protocol or verifier source change is included.

Unmodified packing, commitment and PCS phases are also faster in the candidate process (for example commitment medians 32.48 /22.33 ms and final-opening medians 53.98 /43.89 ms). Their changes are not directly assigned to the weight-map kernel. The separately traced whole-proof times are 231.63 /163.38 ms, not the sampled medians. Do not add independent phase medians or compare this 167.46 ms directly with an old-RCS number from a different run to claim parity.

[summary.json](summary.json) indexes samples and phase medians. [reference.json](reference.json) and [candidate.json](candidate.json) retain full profiles, capacities and nested diagnostics. [comparison-manifest.json](comparison-manifest.json), [runtime-manifest.json](runtime-manifest.json), [math-manifest.json](math-manifest.json) and the retained/long-selector manifests record exact source/library/command/proof hashes. Artifacts are `/home/codex/work/evm-message-proof-artifacts/word-chiplets/frontier-kernel-v1`; binaries and proofs are not committed. No fused frontier/T2 relation or automatic schedule is implemented.
