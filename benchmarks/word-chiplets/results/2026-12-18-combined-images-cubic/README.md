# Current matched ADD comparison: old Rs64 versus secondary tiling

The combined packed-primary image evaluator and factored cubic reducer give **230.24 ms** complete word proving versus **211.55 ms** for old Rs64 without chiplet secondary tiling on the same frozen runtime. The remaining median gap is **8.8%** on this fixture; ranges overlap.

| Complete prover path | Secondary tiling | Prover median ms [min, max] | Verifier median ms |
|---|---|---:|---:|
| Old Boolean R1CS, Rs64 | No | 211.55 [200.48, 230.32] | 4.56 |
| Current word direct, both optimizations | Yes | 230.24 [215.37, 271.27] | 4.51 |

The workload is 1,048,576 nonoverflowing u64 additions plus the same actual public entry receipt. This is an isolated arithmetic fixture, not full EVM or transaction validation. Four native and four Rayon workers, the System allocator and identical security/grinding settings are used. Each backend has one warmup and three measured salts. Proving includes primary packing, commitment/OOD, local protocols, the receipt argument and final WHIR opening. Witness generation and key/source preparation are outside the timer.

All eight warmup/measured proofs and two additional diagnostic proofs verify. Both generated complete false-result proofs reject. All eight old/word proof streams for salts zero through three are byte-identical to the prior packed-image runtime, including the retained salt-one anchors. The combined runtime also passes the seven exact affine-image/reference cases. No key, transcript, protocol stage, verifier hint or proof format is removed or changed.

The fused matrix/secondary data-generation median is 4.56 ms. The evaluator reads contiguous already-packed primary columns. The cubic reducer retains three fields per record and tracks the public affine weight tensor separately, while emitting the same four polynomial coefficients. The independent general-field polynomial and Add/AND/Mask controls for that reducer are retained in [its report](https://github.com/morgana-gpt/zoltraak/blob/74f5586b0920fe2aa89df9b4671fc1969ac4659c/benchmarks/word-chiplets/results/2026-12-18-factored-cubic/README.md#L3-L38).

The earlier exact-runtime report measured 207.34 versus 268.65 ms before these optimizations. Separate attribution runs measured image generation at 20.51 versus 4.96 ms, with complete word proving at 260.32 versus 244.96 ms, and the arithmetic-only candidate at 243.96 ms versus its 211.64 ms old control. Those are separate experiments; their gains must not be added. This report measures both accepted changes together.

Further work remains: the new flat RS64 fold has a measured regression against the older row-grain loop in the arithmetic-only trace, and commitment preparation still needs narrower spans before assigning its remaining cost. Neither proposed follow-up is included here. No mixed-workload, EVM, peak-RSS or asymptotic verifier improvement is claimed.

`report.json` includes every measured sample and both diagnostic traces; `summary.json` contains medians and exact proof hashes. `runtime-manifest.json` binds the optimized libraries and commands to source commit 29332d5301f3965b969ab9dcb996ca79b67cfba3. Proof bytes, compiler logs and frozen libraries are retained outside Git at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/combined-images-cubic-v1`.
