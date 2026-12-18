# Controlled Boolean input bits and indexed rows: frozen Rs64

At fixed B = 1,572,864 ordinary source bits, full pack-plus-proof medians were **1,078.18 / 1,917.31 / 3,724.11 ms** for G = 524,288 / 1,048,576 / 2,097,152 indexed rows. The two adjacent marginal costs are **1.6005 / 1.7231 µs per added retained row pack** in this family. At fixed G, the first doubling of B was essentially flat and the second added 195.37 ms; the data do not establish one universal linear bit cost.

Five isolated cells ran in published order, each with one warmup, four fresh salted measurements and one separate same-salt traced replay. All 25 untraced valid proofs and five traced valid proofs verified. Ten actually emitted false-result/entry-nonce proofs and ten wrong-public/trailing-byte controls rejected. All five children and the controller exited successfully and were reaped before evidence extraction.

| Cell | B ordinary bits | G indexed rows | Full median ms [min, max] | Packing median ms | Valid verification median ms |
|---|---:|---:|---:|---:|---:|
| 0 | 786,432 | 1,048,576 | 1917.476 [1876.144, 1921.729] | 0.479 | 4.043 |
| 1 | 1,572,864 | 1,048,576 | 1917.310 [1887.663, 1954.191] | 0.760 | 4.032 |
| 2 | 3,145,728 | 1,048,576 | 2112.682 [2099.705, 2132.173] | 1.437 | 4.054 |
| 3 | 1,572,864 | 524,288 | 1078.179 [1072.016, 1084.827] | 0.765 | 4.085 |
| 4 | 1,572,864 | 2,097,152 | 3724.115 [3708.489, 3749.065] | 0.722 | 4.160 |

The full value is measured directly around pack_frames plus prove_owned; it is not a sum of separate medians. Source/key construction, serialization, witness generation, local validation, verification and output writes are outside that timer. The driver retains the full commitment, OOD, arithmetic/normalization, contraction, primary tiling and PCS path ([controlled_bg.rs:250–280](https://github.com/morgana-gpt/zoltraak/blob/44b28b2d24f3d0df20791d1f05d9bbe478d48c66/benchmarks/word-chiplets/controlled_bg.rs#L250-L280)). No stage, grinding schedule or security setting was changed.

## What the family fixes

C = 256 ordinary components, N = 1 visit each, plus one one-word public entry. Each frame contains three disjoint q-bit rails. Row j is a[j mod q] AND b[j mod q] = c[j mod q], with q dividing R. B = 3 C q, G = C R and Boolean matrix occurrences M = 3 G. Every source bit is referenced. There are C q distinct equations, repeated R/q times at separate row coordinates; G is formal indexed work, not the number of independent constraints. The raw RCS source keeps those coordinates instead of applying DSL row deduplication ([construction:47–81](https://github.com/morgana-gpt/zoltraak/blob/44b28b2d24f3d0df20791d1f05d9bbe478d48c66/benchmarks/word-chiplets/controlled_bg.rs#L47-L81)).

The deterministic varied witness has b = independently seeded word OR NOT a and c = a AND b, so a OR b is all ones. Every one of the G row packs is therefore retained, with only one live lane out of 64. These are valid constraints with varied data, not a retained-zero override. Ordinary resource/call ports are empty; the entry receipt is real. The entry contributes an extra 64 bits, one formal zero native row and two nonzero packet-matrix entries outside the B/G/M totals ([witness and statement:84–115](https://github.com/morgana-gpt/zoltraak/blob/44b28b2d24f3d0df20791d1f05d9bbe478d48c66/benchmarks/word-chiplets/controlled_bg.rs#L84-L115)). No EVM, heterogeneous-width or nontrivial-resource prediction follows automatically.

## Descriptive finite differences and model

At fixed B, the marginal full costs over G = 524,288 → 1,048,576 → 2,097,152 are 1.6005 and 1.7231 µs/row pack; the endpoint difference is 1.6822 µs/row pack. The corresponding differences of the separate inclusive IOP diagnostics are 1.5684 and 1.7314 µs/row pack. M changes with G, so this cannot identify separate gate and matrix-nonzero coefficients.

A three-parameter ordinary least-squares description of these five points, with B and G as the ordinary counts, is:

- Full untraced medians: T ≈ 0.05611 s + (0.08857 µs) B + (1.68245 µs) G; maximum absolute residual 42.29 ms.
- Separate traced postpack producer minus its own commitment/PCS roots: T ≈ 0.01852 s + (0.08934 µs) B + (1.67954 µs) G; maximum absolute residual 50.45 ms.

These fits are descriptive only: five points, three parameters, fixed C/N, M = 3 G, all rows retained and redundant indexed repetitions. There is no uncertainty estimate or claim of a universal law. The intercept is not a physical fixed-cost measurement and does not support extrapolation to B = 0. The nearly equal cell 0/1 medians remain visible rather than being replaced by the fitted bit coefficient. All observed values, fitted values and residuals are in summary.json.

## Separate same-salt diagnostic budget

This clock covers prove_owned after packing; packing is outside. The traced proof bytes exactly equal the untraced salt-1 proof, and the proof verifies ([replay and controls:284–318](https://github.com/morgana-gpt/zoltraak/blob/44b28b2d24f3d0df20791d1f05d9bbe478d48c66/benchmarks/word-chiplets/controlled_bg.rs#L284-L318)). Every row below is one diagnostic, not a median; it is never subtracted from the primary medians. All roots use exact singleton span paths, including initial OOD. The sum of all roots plus the residual equals the same traced wall clock.

| Cell | Scatter/maps | Common layer | Universal contraction | Primary tiling | Commitment | PCS | Unspanned residual | Whole after packing | Inclusive minus own commitment/PCS |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 0 | 205.873 | 1539.844 | 40.697 | 1.870 | 1.032 | 19.009 | 87.417 | 1895.759 | 1875.717 |
| 1 | 205.316 | 1467.435 | 107.570 | 1.939 | 1.430 | 13.292 | 87.455 | 1884.452 | 1869.730 |
| 2 | 224.214 | 1491.412 | 221.838 | 2.488 | 1.918 | 26.889 | 133.634 | 2102.413 | 2073.606 |
| 3 | 127.814 | 749.307 | 103.220 | 2.043 | 1.436 | 41.194 | 65.043 | 1090.074 | 1047.444 |
| 4 | 383.075 | 3022.320 | 104.680 | 2.012 | 1.428 | 16.717 | 173.120 | 3703.367 | 3685.222 |

The empty Mul256/Keccak roots and OOD are retained in the machine-readable ledger; the table omits only their tiny displayed columns, not their contribution. The common layer includes the original low-six normalization and all component/row cubic rounds. The selected five IOP-root sums, which omit scatter/maps and unspanned time, are also retained separately; they must not be relabeled as the inclusive IOP cost.

For cell 1 → 2 (B doubled at fixed G), the diagnostic whole rises 217.961 ms. Of that change, universal contraction accounts for +114.268 ms, residual +46.179 ms, common layer +23.978 ms, scatter/maps +18.898 ms, PCS +13.597 ms, commitment +0.487 ms and primary tiling +0.549 ms, with OOD/empty-root changes making up the remaining rounding. These disjoint changes sum to the same diagnostic difference. Inside contraction, the nested source-fold child rises 78.815 → 159.226 ms, active projections 14.751 → 34.968 ms and active matrices 9.450 → 19.275 ms. Those child times are included in contraction and are not added again. The residual is unassigned; this evidence does not establish copies, allocation or cache effects as its cause.

## Geometry and setup

All cells have z = 9, instance axis y = 6, 513 public primary tiles and minimum PCS log 16/domain 65,536 words. The proof lane trailer agrees with the actual written words. The witness payload for A/B/C is exactly 24 G bytes before folding; this is not the process peak.

| Cell | Row bits | Input bits | Live primary words | Written words/lanes | Retained proof bytes | Key build ms (outside proof) | Whole child peak MiB |
|---|---:|---:|---:|---:|---:|---:|---:|
| 0 | 12 | 12 | 12,289 | 13,312 / 13 | 88,737 | 4056.140 | 1180.8 |
| 1 | 12 | 13 | 24,577 | 25,600 / 25 | 110,169 | 4088.944 | 1207.7 |
| 2 | 12 | 14 | 49,153 | 50,176 / 49 | 153,065 | 4162.433 | 1323.0 |
| 3 | 11 | 13 | 24,577 | 25,600 / 25 | 111,089 | 1964.564 | 700.6 |
| 4 | 13 | 13 | 24,577 | 25,600 / 25 | 110,049 | 8512.859 | 2166.1 |

Peak RSS is for the entire isolated child, including source/key setup, checks and proofs; it is not an exclusive prover-memory measurement. Key building, source serialization and all other setup measurements are published per cell. The fixed PCS domain does not mean identical written-lane count or proof size.

## Reproduction and retained evidence

Compiled library source: 74f7da4fa67f2c29d69c0b5fbdc71f8851c16675. Measured driver/controller source: 44b28b2d24f3d0df20791d1f05d9bbe478d48c66. The runner checked all 92 frozen library hashes and actual native/PCLMUL settings, then compiled only the standalone driver, with four backend/four Rayon workers, System allocation and a 24 GiB cap ([controller:86–166](https://github.com/morgana-gpt/zoltraak/blob/44b28b2d24f3d0df20791d1f05d9bbe478d48c66/benchmarks/word-chiplets/controlled_bg_run.py#L86-L166)). No backend rebuild or new protocol was used.

Artifacts: /home/codex/work/evm-message-proof-artifacts/word-chiplets/controlled-bg-v1. Native controller session 63406 exited 0; all five child returns are 0. Proof/frame/header blobs stay outside Git. Published cell JSON files retain raw sample values, diagnostic span paths/fields, exact root budgets, setup and every retained blob hash. To avoid duplicating a 513-tile header in every sample, each published geometry references the checked retained header hash; all five raw sample headers were checked equal. The summary and extraction script verify every recorded result hash and both accounting identities. run-manifest.json retains commands, native settings, per-process RSS and hashes. No additional proof or timing run was used for extraction.
