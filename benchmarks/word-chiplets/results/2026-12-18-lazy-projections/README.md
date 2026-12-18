# Projection images after public direct-basis selection

Deferring unused coordinate images improves the fragmented identity-basis medians modestly. It does not close the direct-versus-staged gap. Both compared versions already include T₁, the field-linear matrix and T₂. This is a prover construction change: no hint, new proof message, selection rule or verifier equation is introduced.

| Fixture | Selected basis | Word direct before deferral ms, median [min, max] | Word direct after deferral ms, median [min, max] | Preparation ms, before / after |
|---|---|---:|---:|---:|
| addition | factored | 258.33 [256.87, 321.02] | 261.46 [258.55, 324.85] | 0.06 / 0.07 |
| equal_few | factored | 74.95 [73.46, 81.07] | 74.28 [73.35, 77.62] | 0.11 / 0.12 |
| equal_many | identity | 190.44 [187.98, 199.96] | 180.94 [177.72, 190.15] | 33.69 / 22.80 |
| field_many | identity | 275.81 [253.57, 278.11] | 255.44 [237.02, 258.81] | 97.21 / 78.31 |

Ranges overlap for the homogeneous and few-component cases. Their small movements are not evidence of a gain or regression from this change. For identity selections the directly affected batching/transpose preparation falls from 33.69 to 22.80 ms and 97.21 to 78.32 ms. Whole-process peak memory is effectively unchanged; raw RSS and verifier samples are retained in the adjacent reports. Verification is the same grouped implementation in both runtimes, and no verifier improvement is attributed here.

The parent runtime is built from 1dc777ee0db9efcd3f3560644c9511227041917f and candidate from 959a16f84aeaf8bedc08e7632c4390a9f1cfccc4, using the same release flags, features and PCS revision. Every dependency is frozen and hashed. Four native/four Rayon workers, System allocation, a 24 GiB cap, one warmup and three fresh measured salts are used in each isolated process. Outer proving includes packing and return cleanup; key construction and witness generation are outside the timer. The complete commitment/permutation/WHIR scope of the addition fixture is unchanged. Mixed arithmetic fixtures have no bus plan in either runtime and are not full-EVM benchmarks.

All 32 sampled complete proofs verify, eight generated complete false proofs reject, and all 16 paired streams are byte-identical. Before timing, six retained direct proofs and one legacy proof also match exactly; the coefficient checks pass 729 mathematical/full checks and 22 rejection controls. These are executable cryptographic checks, not formal Lean theorems. The proof format, targets, public geometry choice and grinding settings are unchanged.

The [construction description](../../../../docs/word-chiplets-lazy-projections.md) explains the sparse-case duplicate traversal and retained array allocation. Exact commands, library hashes, actual process RSS and proof hashes are in `manifest.json`; every raw sample and the retained-proof checks accompany this report. Native artifacts remain at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/lazy-projections-v1` and `/home/codex/work/evm-message-proof-artifacts/word-chiplets/lazy-projections-comparison-v1`.

Reproduce with the maintained comparison runner, selecting `--opening-mode direct` and the two frozen manifests in those artifact directories. The staged default remains unchanged.
