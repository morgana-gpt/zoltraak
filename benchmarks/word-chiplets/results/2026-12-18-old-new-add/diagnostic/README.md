# Frozen large-addition phase diagnostic

This is a separate diagnostic, not a replacement for the [matched old/new comparison](../README.md). The comparison medians remain 39.59 ms old versus 54.93 ms word at 65,536 additions. No runtime, relation, security parameter or fixture was changed.

The diagnostic uses the same frozen source `829fda7e31cf7ec08c0e99d3152fb747b1ce71c3`, count 65,536 and salt 1. All four complete proofs, including one warmup, are byte-identical to the original retained salt-one proof and pass full verification. Its size is 164,464 bytes. The raw [profile.json](profile.json) and [manifest.json](manifest.json) record checksums, the exact proof hash, source hashes and build command. The driver shares the original fixture/key builders and changes only the public call to prove_profiled so its already-computed diagnostic fields are retained.

The following three observations exclude the warmup. They repeat one identical proof stream, including its grinding work; they are phase samples rather than medians over fresh salted workloads. Times are milliseconds.

| Stage | Sample 1 | Sample 2 | Sample 3 |
|---|---:|---:|---:|
| Complete outer prover | 55.685 | 56.390 | 56.550 |
| Primary packing | 0.524 | 0.565 | 0.551 |
| Commitment + OOD | 3.851 | 3.980 | 4.130 |
| Fused matrix + secondary gather | 1.082 | 1.352 | 1.477 |
| Permutation preparation | 0.007 | 0.007 | 0.009 |
| Permutation argument | 0.004 | 0.004 | 0.004 |
| Local Add64 check | 5.128 | 5.351 | 5.318 |
| Weights, batching + transpose | 10.140 | 9.101 | 9.087 |
| Final opening, total | 34.926 | 35.998 | 35.928 |
| ↳ Field table preparation | 5.485 | 5.600 | 5.061 |
| ↳ Product sumcheck | 3.321 | 3.327 | 3.325 |
| ↳ PCS opening | 24.950 | 25.980 | 26.191 |
| ↳ Opening cleanup | 1.168 | 1.089 | 1.348 |

The opening subtimes are contained within the final-opening total and must not be added to it again. Its remaining claim-preparation overhead is below 0.002 ms; layout compilation is approximately 0.002 ms. Return-scope cleanup beyond the internal prover total is 0.008 / 0.009 / 0.020 ms.

The largest current cost is the final opening, followed by weight construction/transpose. Local addition is about 5 ms; this fixture's one-receipt permutation is negligible. This localizes the new backend's cost, but no corresponding old internal phase profile was collected, so these observations do not assign an exact causal share of the old/new regression to each stage.

The primary table has 196,609 words, with 200,704 written PCS words in a 262,144-word domain. The closing sumcheck also has 262,144 positions and 18 rounds. Its two retained F128 tables have exactly 8,388,608 bytes of combined capacity. Live/padded images are 327,682 / 327,703 K64 words, matching the original comparison. These are measured payload capacities, not total process peak memory.

This ran with System allocation, four native workers and four Rayon workers after the EVM agent's short validation released the slot. Other agents held native builds and tests during the diagnostic; the slot was explicitly released afterward. No optimization or broad benchmark rerun followed this diagnostic.
