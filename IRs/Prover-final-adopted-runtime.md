# Final adopted EVM prover runtime

The maintained CLI at `2a06296d689ffed7d0a67c21280786a73e9f8431` runs its first proving phase in **197.1 ms after source/key setup**, verifies against the independent typed claim in a separate process, and preserves the earlier proof bytes. On that same adopted source, post-initialization medians are **0.751 / 1.346 / 2.064 / 2.712 s** for 512 / 1,024 / 1,536 / 2,048 copies. All thirteen scaling proofs verify and reject the changed public coordinate; every saved proof matches the earlier integrated build exactly.

## Adopted implementation

The integrated path combines native field evaluation, sparse sibling folds, cached normalized support ranges, delayed Boolean expansion, the first packed Boolean message, fixed eight-lane source products, guarded weighted row scheduling, and parallel Boolean graph dependency levels. The final addition prepares immutable static maps only when a component is used. It compiles exactly the same channel rows, constants and ordered terms from the same key's normalized support. Later workloads can activate new components. No evaluated witness/challenge value is cached.

Production changes in the last slice are [map construction/access](https://github.com/morgana-gpt/zoltraak/blob/2a06296d689ffed7d0a67c21280786a73e9f8431/src/verifier/prover/tables.rs#L225-L263) and [fingerprint access](https://github.com/morgana-gpt/zoltraak/blob/2a06296d689ffed7d0a67c21280786a73e9f8431/src/verifier/prover/layer.rs#L273-L318). Both files exactly match independently reviewed core `f5a0db850380963e807107a6d73152caa1002ab4`; the seven other algorithm/oracle files exactly match the previous `1bb3017` integrated source. Public key identity, equations, transcript and parameters remain unchanged. Required inactive matrix recovery is retained. The EVM CLI selects parallel matrix levels; the generic Verifier default remains selected roots.

The [separate paired startup comparison](https://github.com/morgana-gpt/zoltraak/blob/6c8fb6ec2c1207737275e40fee97bffbedb67d20/IRs/Prover-lazy-component-maps-runtime.md#L15-L110) has 52 accepted proofs and 26 identical pairs. Cold 1× is 851.817 → 209.616 ms; cold 512× is 1,896.368 → 899.758 ms. Warm effects are mixed: original-panel 512× is **+4.71%**, while all five matched-gas medians decrease in their separate cohort. Those panels are not pooled or used to claim a uniform warm improvement. First measured storage rounds retain their incremental map-compilation costs.

## Maintained CLI check

The actual CLI uses its default matrix mode: `RCS_BOOLEAN_MATRIX_EVALUATION` is unset. It prepares 120 of 998 component maps. The scatter/map span is 58.4 ms, inside the 197.1 ms first proof. The earlier pre-lazy CLI smoke was 820.1 ms with a 676.0 ms scatter/map span. These are individual cold smoke samples; the separate paired candidate comparison above supplies controlled evidence.

Source compilation is 5.31 s and key preparation is 20.13 s, separate reusable setup costs. Inclusive spans are not added. The CLI's own verification is 224.6 ms; separate independent-claim verification is 210.8 ms. These verification timers also exclude their process's setup. Proof SHA256 is `4606a26707ba7a4beb254a51d20c8aab56495fda5e3b6c4aeeabdc938e1261ad`. The build is native release across dependencies, with 24 backend workers and 48 Rayon threads. Native tool build and all-target BitZ checks pass.

## Scaling on the final adopted build

A new native executable links the frozen final library and the unchanged [cap-only caller](https://github.com/morgana-gpt/zoltraak/blob/3859db5cbc99547bf17c48fd2698c93284e207cb/benchmarks/workload-scaling-large/evm_workload_scaling.rs#L166-L198). One cold 1× invocation precedes three rotated measured samples per size. These are actual proofs, not an extrapolation from row counts.

| Copies | Summed execution gas | Median seconds | Full range | Relative to 512 | PCS log |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 512 | 7,551,488 | 0.751 | 0.742–0.870 | 1.000× | 23 |
| 1,024 | 15,102,976 | 1.346 | 1.313–1.446 | 1.793× | 24 |
| 1,536 | 22,654,464 | 2.064 | 1.963–2.098 | 2.749× | 25 |
| 2,048 | 30,205,952 | 2.712 | 2.706–2.722 | 3.612× | 25 |

Twice, three times and four times the work take 1.793× / 2.749× / 3.612× the time. Matrix-evaluation medians stay 35.4–36.4 ms, with all samples 35.1–36.6 ms. This establishes the observed substantial-work scaling on this fixed program; four points are not a universal asymptotic guarantee. PCS-domain steps and the non-power-of-two case remain explicit. Compared with the separate previous large run, warm median changes are +5.56% / +1.91% / −2.16% / −1.14%; no uniform warm gain or cause is assigned.

The process runs alone under a 24 GiB address-space ceiling, after checking at least 32 GiB host memory is available. Peak RSS is 7.55 GiB, a cumulative process high-water mark with all four packed workloads retained, not a separate peak for each case. The [previous 1bb scaling run](https://github.com/morgana-gpt/zoltraak/blob/5a1731f52ec5ef2aad57487736e9b25460174a69/IRs/Prover-final-large-scaling-measured.md#L1-L42) remains separate and is not relabelled as final-source data.

## Meaning and limits

A copy is the same admitted closed workload with reset private state, run/allocator origins and EVM warmth, and distinct public row addresses. One base message has 445 source visits, 17 Keccak permutations, 35 public rows and 14,749 execution gas. This is not a transaction batch, one larger EVM message or a block. Signed-transaction admission is excluded. Storage controls vary storage-key count while keeping a two-account world; they do not model a mainnet-sized account trie.

Source/key/profile/parameters remain fixed: 985 source components plus thirteen typed adapters, protocol 14, Ordinary Boolean, chunk 8, x/y maxima 24, z maximum 16, inverse-rate log 1. Input/output axes are 14/13. The old driver `baseline_commit` literal is historical metadata; actual runtime authority is the frozen build manifest and hashes, not that literal.

The known large fixed prover costs have been reduced: native dependencies recover the expected Keccak path, packed representations avoid dense Boolean expansion, balanced work ranges reduce long-component concentration, matrix levels lower the per-proof fixed matrix work to roughly 35 ms, and lazy static maps remove eager all-component first-proof compilation. Reusable key setup still costs about 20 s. Further RCS/opcode work remains shelved; this pass makes no new Lean EVM-equivalence claim.

## Retained evidence

[Summary and comparisons](data/prover-final-adopted/summary.json), [build hashes and link command](data/prover-final-adopted/build.json), [CLI manifest](data/prover-final-adopted/cli-root-manifest.json), [CLI report](data/prover-final-adopted/cli-report.json), [independent verification](data/prover-final-adopted/cli-independent-verify.json), [scaling command/resource cap](data/prover-final-adopted/large-root-manifest.json), and [all scaling records](data/prover-final-adopted/large-report.json) retain raw values and provenance. All thirteen old/new proof comparisons and eight header/statement comparisons pass. No binaries, generated circuit/witness files or proofs are committed; their original local files and all historical builds remain preserved.

The independent [final source/artifact review](data/prover-final-adopted/independent-audit/review.md) reproduces the numerical summaries, checks all frozen build hashes, reconstructs typed counts and compares saved proof/header/statement bytes. It runs no new prover or verifier; acceptance flags are the actual parent execution results. Its [audit data](data/prover-final-adopted/independent-audit/audit.json) and CSVs preserve that scope. The negative check changes public tag 89 to 88; it is not an additional semantic root/output mutation.
