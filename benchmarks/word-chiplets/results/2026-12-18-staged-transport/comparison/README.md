# Warmed staged transport comparison

The staged prototype sharply reduces the fragmented verifier's composed-polynomial cost, but its additional proof passes make large homogeneous Add much slower. It is an opt-in experimental mode, not a new default.

| Fixture | Dense prover ms | Direct prover ms | Staged prover ms |
|---|---:|---:|---:|
| 1,048,576 additions + entry receipt | 601.09 [578.67–654.77] | 263.33 [257.22–320.85] | 799.06 [779.28–861.70] |
| Equal families, 65,536 each, few-big | 137.61 [135.98–138.34] | 76.63 [73.27–76.85] | 136.44 [116.79–138.00] |
| Equal families, 65,536 each, many-tiny | 148.67 [147.56–159.13] | 189.49 [181.58–189.96] | 152.36 [149.55–152.87] |
| Field-dominant, many-tiny | 131.59 [116.99–144.45] | 281.98 [258.54–283.28] | 140.72 [133.60–142.25] |

The matched old Boolean/Rs64 complete proof for 1,048,576 additions is **208.30 ms [205.31–244.69]**, with 4.59 ms median verification. Thus staged is 3.84× old prover time here; direct is 1.26×. These are complete proofs, including packing, commitment, matching of the identical entry receipt, and WHIR. Mixed fixtures have no bus plan in any compared mode; they use the same FieldMul/And/Add logical records, nonunit K coefficients, affine constants and actual final carry words. Field-dominant family counts are 172,032/12,288/12,288. This is not a complete EVM benchmark.

| Fixture | Dense verifier ms | Direct verifier ms | Staged verifier ms |
|---|---:|---:|---:|
| Matched addition | 5.21 | 4.57 | 5.67 |
| Equal few-big | 5.76 | 4.87 | 6.89 |
| Equal many-tiny | 235.98 | 48.64 | 7.88 |
| Field-dominant many-tiny | 568.85 | 93.83 | 10.11 |

Verification uses the actual complete verifier in the same native prover-enabled build for all modes. Staged avoids the composed 64-Frobenius-term-per-source-map polynomial. It still traverses its separate public plans; these results do not establish a logarithmic verifier.

## Settings and retained evidence

Each of thirteen conditions ran in its own process, with four native and four Rayon workers, System allocation, a 24 GiB address-space cap, one warmup and three fresh measured salts. Witness checksums match across modes for every fixture/salt. Outer prover wall time includes primary packing and return-scope cleanup; source/key and witness generation are outside it. All **52 sampled complete proofs verify**, and **13 generated complete false-result proofs reject**. No source tuning or rerun followed these results.

The same frozen runtime, fixed rate/security parameters, 128-bit challenge field and pinned 125-bit round-by-round target are used. The initial runtime/control source and its limitations are described in [the parent report](../README.md). This staged version finishes the old local protocols, then pays an additional local-word frontier sumcheck. It does not yet implement shared native/ring operation-checking rounds.

Source/key preparation is recorded per job. Canonical source setup includes constructing its fixture key; the subsequently timed key construction is another 1.53–2.00 ms outside proof/verification. The old key's separate preparation measurement is in `old_key_metadata`, rather than the generic word-key timer. Staged public-plan compilation, validation and terminal coefficient evaluation are still paid online in the proof/verifier; no preprocessing is silently amortized.

The [driver](https://github.com/morgana-gpt/zoltraak/blob/2d2c4d182a958da3f08bfd5d986f7dfd0b8ca010/benchmarks/word-chiplets/staged_compare.rs#L1-L137) and [isolated-process runner](https://github.com/morgana-gpt/zoltraak/blob/2d2c4d182a958da3f08bfd5d986f7dfd0b8ca010/benchmarks/word-chiplets/staged_compare_run.py#L1-L26) retain the exact procedure. Raw per-condition reports, [summary](summary.json), [manifest and exact library hashes](manifest.json), and [retained proof hashes](proof-hashes.json) accompany this report. Native artifacts remain at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/staged-comparison-v1`.

## Staged phase medians

Independent per-phase medians need not sum to the whole-proof median. The matrix row includes only its own small coefficient/contraction work; streaming source visit projection is listed separately.

| Phase, ms | Matched addition | Equal few | Equal many | Field many |
|---|---:|---:|---:|---:|
| Extra local-word frontier | 224.19 | 22.82 | 23.14 | 13.92 |
| Gather canonical images | 27.40 | 0.75 | 1.31 | 1.59 |
| T2 coefficient construction | 71.02 | 5.68 | 6.15 | 8.36 |
| T2 sumcheck | 47.81 | 7.45 | 45.11 | 33.71 |
| Source visit projection | 13.30 | 1.96 | 14.49 | 11.34 |
| M coefficient construction | 0.003 | 0.165 | 0.167 | 0.181 |
| M sumcheck | 0.007 | 0.279 | 0.276 | 0.269 |
| T1 coefficient construction | 52.88 | 4.10 | 3.90 | 3.24 |
| T1 sumcheck | 63.59 | 5.04 | 4.25 | 3.93 |
| Ordinary PCS opening | 108.08 | 36.86 | 25.56 | 32.35 |

Multiple proof phases currently dominate homogeneous proving. The extra frontier, dense coefficient materialization, canonical-image copy, and T1 reduction are substantial; calling M itself cheap does not make transport cheap. Fragmentation also increases the T2 prefix-table work and source-projection scheduling, even at identical equal-family totals. No causal claim assigns differences between independent protocol transcripts solely to these medians or to grinding luck.

## Memory and public geometry

Peak RSS below is measured separately for each native proof/verification process using `wait4`; it excludes driver compilation and includes warmup, all measured proofs and the generated false-proof control.

| Fixture | Dense MiB | Direct MiB | Staged MiB |
|---|---:|---:|---:|
| Matched addition | 465.9 | 356.6 | 386.4 |
| Equal few-big | 104.9 | 60.2 | 69.4 |
| Equal many-tiny | 105.4 | 147.2 | 73.4 |
| Field-dominant many-tiny | 101.6 | 167.0 | 71.0 |

Old matched Add peak RSS is 271.6 MiB. Staged Add has 5,242,882 canonical image words, seven frontier ports, three primary tiles, two secondary tiles and eight static matrix nonzeros (including the dynamic paired bus rows after γ). Mixed equal has 720,896 canonical image words and eleven ports. Few-big/many-tiny use 5/1,280 primary tiles and 3/768 secondary tiles. Ragged field-dominant has 614,400 canonical image words, 3,072 primary tiles and 1,792 secondary tiles. The mixed catalogue retains 3,328 matrix nonzeros and 2,560 projected source-column slots across its 768 declared components, including unvisited declarations; the first implementation has not pruned those small fixed buffers.

Initial live prefix capacities for the extra frontier and T2 are each 120.0 MiB for matched Add, 16.5 MiB for equal mixed, and 14.06 MiB for field-dominant. T1 initial capacities are 72.0/15.0/13.78 MiB respectively. These are explicit initial buffer capacities, not total peak memory: first word-to-E folds temporarily coexist with the K values, and witness/commitment/equality tables remain live. Actual process RSS above is authoritative. There is no C × maxVisits × maxRows/Cols allocation.
