# Staged transport with implicit T1/T2 kernels

The implicit equality-piece kernels reduce the warmed 1,048,576-addition staged prover from **743.04 to 565.97 ms (23.8%)**, with every sampled proof stream unchanged. They remove substantial phase allocations and preserve the cheap staged verifier. The extra local-word frontier remains a major bottleneck; this has not reached old-Rs64 or direct-opening prover parity.

Both columns below use the **same staged protocol and proof format**. The reference materializes T1/T2 coefficients and a canonical K image copy; the candidate uses implicit pieces and first-response K binding. This is not a comparison against the older default dense-closing protocol.

| Fixture | Reference prover ms, median [min–max] | Implicit T1/T2 prover ms, median [min–max] |
|---|---:|---:|
| 1,048,576 additions plus receipt | 743.04 [730.19–816.50] | 565.97 [536.11–627.47] |
| Equal families, few-big | 138.81 [120.15–140.13] | 116.17 [105.50–123.89] |
| Equal families, many-tiny | 147.40 [146.71–152.30] | 137.63 [133.59–140.40] |
| Field-dominant, many-tiny | 142.06 [138.47–145.19] | 133.38 [128.14–134.74] |

Mixed equal fixtures contain 65,536 calls each of FieldMul/And/Add; field-dominant counts are 172,032/12,288/12,288. Nonunit K coefficients, affine constants and actual final carries are unchanged. The addition fixture has the same entry receipt and full permutation/commitment/WHIR scope. Mixed fixtures have no bus plan in either column. The earlier complete old-Rs64/direct results of about 208/263 ms for the same addition workload were measured separately and were not rerun here.

## Exact experiment

Eight isolated processes use four native/four Rayon workers, System allocation and a 24 GiB cap. Each process runs one warmup, three fresh measured salts and one generated false-result proof. All **32 sampled complete proofs verify**, all **eight generated complete false proofs reject**, and all **16 paired sampled streams are byte-identical**, including the warmups. Witness checksums and public keys match across libraries. Outer prover timers include primary packing and return-scope cleanup; source/key and witness generation remain outside the timer.

The same pinned security/rate settings are used, with a 128-bit challenge field and 125-bit round-by-round target. There is no transcript, challenge-order, matrix relation, verifier-polynomial or hint change. Identical proof streams also fix Fiat–Shamir/grinding messages and nonce work; observed differences in unchanged phase times are not different grinding luck. No tuning or rerun followed the measured results.

The [frozen-library/isolated-process runner](https://github.com/morgana-gpt/zoltraak/blob/9339c1796e113163d53ddaee610672a78b22cb90/benchmarks/word-chiplets/implicit_tiles_bench_run.py#L1-L85) and [full-proof driver](https://github.com/morgana-gpt/zoltraak/blob/9339c1796e113163d53ddaee610672a78b22cb90/benchmarks/word-chiplets/staged_compare.rs#L1-L135) retain the procedure. Raw per-condition reports, [phase/whole summaries](summary.json), and [actual libraries, commands, per-process RSS and proof hashes](manifest.json) accompany this report. Native artifacts remain at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/implicit-tiles-comparison-v1`.

## Phase medians

Independent phase medians need not sum to whole-proof medians. Each cell is reference → candidate, in milliseconds.

| Phase | Matched addition | Equal few | Equal many | Field many |
|---|---:|---:|---:|---:|
| Extra local-word frontier | 213.98 → 227.10 | 24.13 → 24.51 | 22.99 → 23.06 | 15.28 → 15.17 |
| Canonical copy / segment views | 26.69 → 0.003 | 0.76 → 0.05 | 1.27 → 0.63 | 1.57 → 0.98 |
| T2 coefficients / piece metadata | 70.58 → 0.003 | 5.62 → 0.05 | 6.21 → 0.72 | 8.43 → 1.51 |
| T2 rounds | 39.63 → 35.39 | 7.52 → 6.33 | 43.10 → 36.24 | 35.13 → 31.63 |
| T1 coefficients / piece metadata | 50.70 → 0.002 | 4.21 → 0.002 | 3.33 → 0.16 | 3.24 → 0.46 |
| T1 rounds | 56.40 → 11.71 | 5.07 → 2.71 | 4.15 → 3.86 | 4.39 → 5.21 |

The homogeneous coefficient construction and image copy are largely removed. Field-dominant T1 rounds regress by about 0.82 ms; that is retained rather than hidden in the total improvement. The unchanged extra frontier still costs about 227 ms on the large addition fixture. Matrix arithmetic and grinding/security were not tuned.

## Verifier and actual peak memory

| Fixture | Verifier ms, reference → candidate | Process peak MiB, reference → candidate |
|---|---:|---:|
| Matched addition | 5.65 → 5.63 | 384.43 → 388.28 |
| Equal few-big | 6.83 → 6.84 | 69.28 → 69.18 |
| Equal many-tiny | 7.97 → 7.85 | 69.67 → 68.37 |
| Field-dominant many-tiny | 10.06 → 10.00 | 71.99 → 71.53 |

Verifier timings include the same online public-plan construction/evaluation in the native prover-enabled build. The source/key preparation measurements remain separate in the raw reports. Peak RSS comes from `wait4` for each proof/verification process, excludes compilation, and includes warmup, measured calls and the false-proof control.

**The homogeneous process peak does not improve.** The unchanged frontier's initial payload is still 120 MiB, and allocator/other live buffers determine process RSS. Removing phase-specific tables therefore is not a measured whole-process peak-memory saving.

Exact removed allocations on large addition are 83,886,112 bytes of T2 coefficients, 41,943,056 bytes of canonical K image copy and 50,331,664 bytes of T1 coefficients: approximately 168 MiB across phases, not all simultaneously live. Equal mixed removes 11 + 5.5 + 10 = 26.5 MiB; field-dominant removes 9.375 + 4.6875 + 9.1875 = 23.25 MiB. Large addition now retains about 40 MiB of first-fold T2 E data with a 60 MiB data-plus-scratch bound, and a 36 MiB T1 first-data-plus-scratch bound. Descriptor/point metadata, commitment data and input frames are separate. The reports retain those capacities and all public tile/row counts.
