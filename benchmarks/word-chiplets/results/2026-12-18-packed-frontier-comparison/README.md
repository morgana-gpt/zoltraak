# Packed first frontier: incremental staged comparison

The packed first frontier reduces the one-million-addition outer prover median from **561.93 to 456.26 ms (18.8%)**, with byte-identical proofs. Its local frontier phase falls from 227.70 to 122.25 ms. This incremental comparison uses the already implicit T1/T2 implementation as reference; it does not rerun the older RCS backend or establish parity with it.

| Fixture | Reference prover ms, median [min, max] | Packed frontier ms, median [min, max] | Reference / packed verifier ms | Process peak RSS MiB, reference / packed |
|---|---:|---:|---:|---:|
| 1,048,576 additions plus matching entry receipt | 561.93 [547.82, 630.17] | 456.26 [434.44, 518.25] | 5.62 / 5.62 | 388.33 / 354.92 |
| Equal Field/And/Add, few live source components | 113.42 [102.30, 120.03] | 106.74 [98.20, 116.44] | 6.74 / 6.77 | 69.19 / 63.98 |
| Same logical records, many equal source components | 131.96 [128.76, 138.28] | 128.73 [125.69, 133.37] | 7.90 / 7.83 | 69.36 / 64.13 |
| Field-dominant, ragged source components | 137.22 [129.23, 137.39] | 129.40 [123.50, 135.73] | 9.99 / 10.04 | 66.94 / 60.55 |

The smaller-fixture timing ranges overlap. These are three measured salts after one warmup per isolated process, not confidence intervals. All 32 sampled complete proofs verify, all eight generated complete false proofs reject, and all 16 matched proof streams are byte-identical. Each process observes four native and four Rayon workers, uses the System allocator and a 24 GiB address-space cap. Outer prover timing includes primary packing and return cleanup; key construction and witness generation are separate. Matching parameters retain the pinned 125-bit round-by-round target and the same transcript grinding.

The mixed fixtures preserve 65,536 invocations of each family between few/many partitions, with 655,360 primary words and 720,896 live image words. The ragged field fixture has 172,032 FieldMul, 12,288 And and 12,288 Add invocations, 602,112 primary words and 614,400 live image words. The addition fixture has 3,145,729 primary words and 5,242,882 live images, including its two receipt images. The mixed fixtures are arithmetic/load-distribution controls without that receipt; they are not full-EVM benchmarks.

| Phase or allocation | 1M Add reference | 1M Add packed |
|---|---:|---:|
| Extra local frontier, ms | 227.70 | 122.25 |
| T2 sumcheck, ms | 34.81 | 33.08 |
| Visit projection, ms | 17.49 | 17.26 |
| Matrix sumcheck, ms | 0.006 | 0.007 |
| T1 sumcheck, ms | 11.12 | 9.96 |
| Commitment plus OOD, ms | 67.46 | 67.23 |
| Final opening, ms | 88.55 | 88.07 |
| Frontier prefix allocation, bytes | 125,829,168 | 83,886,208 |
| Separate K-word frontier copy removed, bytes | 0 | 41,943,056 |

Phase entries are individual medians and must not be added to reconstruct an outer median. The change directly targets the frontier; movements in unchanged stages are incidental measurements. Peak RSS is the maximum of the whole process, including all four salts and false-proof generation. It is not the sum of per-phase payload counters. For equal mixes the frontier prefix drops from 17,301,504 to 11,534,336 bytes; for the ragged field mix it drops from 14,745,600 to 9,830,400 bytes.

The first response reads packed K words, applies all original high selectors and input scales inside Φ, and then creates half-sized field tables after its challenge. The remaining frontier rounds, T2/M/T1 phases, verifier and proof format stay unchanged. It does not fuse native chiplet rounds with ring-switch rounds. Scalar handoffs are bounded, but evaluation still traverses the public plans; no hint or logarithmic-verifier claim is introduced.

Exact implementation: [packed first response and binding](https://github.com/morgana-gpt/zoltraak/blob/196acb00400b82918b10c7717413be398cbc4d92/src/word_chiplets/packed_frontier.rs#L136-L268), [staged hook](https://github.com/morgana-gpt/zoltraak/blob/196acb00400b82918b10c7717413be398cbc4d92/src/word_chiplets/staged.rs#L429-L470). The [complete-proof control report](https://github.com/morgana-gpt/zoltraak/blob/394548b674bbf58943a3f2f5b95c2a989ddead7b/benchmarks/word-chiplets/results/2026-12-18-packed-frontier-checks/README.md#L3-L13) includes odd prefixes, long original Φ points and paired-E permutation cases.

`manifest.json` retains exact runtime hashes, compiler/process commands, per-process RSS and every proof hash. The eight raw report files retain every sample and phase. `summary.json` records the extracted medians. The frozen artifact is `/home/codex/work/evm-message-proof-artifacts/word-chiplets/packed-frontier-comparison-v1`.

Reproduction from the published task source:

```sh
python3 benchmarks/word-chiplets/implicit_tiles_bench_run.py OUTPUT \
  --reference-manifest /home/codex/work/evm-message-proof-artifacts/word-chiplets/implicit-t2-v1/runtime-manifest.json \
  --candidate-manifest /home/codex/work/evm-message-proof-artifacts/word-chiplets/packed-frontier-v1/runtime-manifest.json \
  --scope 'same staged proof format, implicit T1/T2 baseline versus packed first local-word frontier'
```
