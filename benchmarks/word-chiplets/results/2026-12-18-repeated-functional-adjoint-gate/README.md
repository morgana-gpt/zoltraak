# Direct repeated functional adjoint: initial gate

The row-stream implementation passes the complete existing small gate and preserves all retained proof streams checked here. **No timing, architecture-selection or adoption claim is made.** The compiled source is `6e76228a60c9d9e8301d9d367de0d2d4b3a33788`; the implementation leaf is `0b4cd01def88ebd6ce7922b964c4f2c6547b5ca8`.

The new path allocates one exact primary coefficient vector plus at most **4,096 E cells (64 KiB)** of scratch. It does not construct a full `DenseWeights` table or flatten it into a native F128 image vector. Every term's family, port and cube dimensions are checked before row elision. Zero image rows generate no weights. Nonzero affine constants use the exact mass of their live interval, including fixed high selectors. Other rows stream weights directly into the shared primary coefficient table. K row coefficients and outer batching scales remain outside Phi. There is no unit grouping. See [admission](https://github.com/morgana-gpt/zoltraak/blob/0b4cd01def88ebd6ce7922b964c4f2c6547b5ca8/src/word_chiplets/repeated_adjoint.rs#L97-L154) and [zero/constant/streaming handling](https://github.com/morgana-gpt/zoltraak/blob/0b4cd01def88ebd6ce7922b964c4f2c6547b5ca8/src/word_chiplets/repeated_adjoint.rs#L190-L268).

Whole local targets, all 75 Keccak ports and hidden midpoint words, paired-K gamma projections, counts, key/domain, transcript schedule and final word closing are unchanged. The dense coefficient table used by the existing final closing still exists. The [profile fields](https://github.com/morgana-gpt/zoltraak/blob/0b4cd01def88ebd6ce7922b964c4f2c6547b5ca8/src/word_chiplets/repeated_adjoint.rs#L25-L44) separate plan time, output/scratch allocation, weight generation, affine mass and transpose, with byte/count telemetry. The optional profile stays `None` in old modes; profile JSON may change while proof bytes remain unchanged.

| Gate | Result |
| --- | --- |
| Existing repeated complete proofs | 28 accepted |
| Generated false proofs | 14 rejected |
| Malformed / cross-mode / incompatible-selector / changed-key controls | 100 / 2 / 5 / 4 rejected |
| Retained repeated valid and false streams | All 42 byte-identical to frozen map candidate |
| Retained staged short / large / legacy anchors | 20 / 4 / 2 byte-identical |
| Retained fused / BE / LE and side-17 streams | 63 / 18 / 12 byte-identical |
| Verifier-only consumer feature check | Passed, 7.78 seconds |
| Independent native and portable range oracles | Both passed |

The complete fixtures cover nonunit coefficients, affine offsets, constant-only zero-width sources, zero and odd counts, exact tuple arity, empty/unequal permutation sides and both LE/BE Keccak endpoints. The small canonical mixed fixture stores a real carry word. Root's separate **60 current large comparison streams**, which also exercise matched ADD's literal-zero outgoing image, remain a required gate before timing and are **not claimed as completed in this leaf**.

The helper oracle checks 1,984 equality/Rank1 intervals and 7,936 WordFunctional intervals per configuration, plus 160 partitions and seven invalid-range controls, high addresses and high zero selectors. It includes zero/one/alternating/full-E Phi challenges. The [independent oracle source](https://github.com/morgana-gpt/zoltraak/blob/6e76228a60c9d9e8301d9d367de0d2d4b3a33788/benchmarks/word-chiplets/functional_ranges_check.rs#L1-L274) and exact source hashes are retained separately. The verifier-only result is compilation, not portable full-proof execution.

Canonical local artifacts: `/home/codex/work/evm-message-proof-artifacts/word-chiplets/repeated-functional-adjoint-v1`. [runtime-manifest.json](runtime-manifest.json) binds all 92 actual frozen libraries; [controls.json](controls.json) records complete-proof commands and hashes; [validation.json](validation.json) records the feature/helper checks, compatibility counts and pending large gate. The same [published gate controller](https://github.com/morgana-gpt/zoltraak/blob/eab13044470145e7543aa366c832547135fbb80b/benchmarks/word-chiplets/repeated_blocks_check_run.py#L1-L100) was reused. Proofs and executables remain outside Git. Native controls used four backend and four Rayon workers, System allocation and a 24 GiB address-space cap.
