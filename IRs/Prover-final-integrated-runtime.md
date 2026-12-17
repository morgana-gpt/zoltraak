# Integrated prover: paired results and cold CLI boundary

The combined prover improves every measured whole-proof median in the retained original and matched-gas storage panels. One-copy warmed proving falls from 199.595 to 134.042 ms; 512 copies from 1,012.882 to 804.171 ms. Matched-gas storage cases improve by 34.8–37.5%. The separate cold maintained CLI proof takes 820.096 ms, with a 675.975 ms scatter/linear-map span; warmed medians do not represent that first-proof cost. Source preparation, roughly 20-second key setup and verification remain separate.

The saved-result audit confirms **70 distinct paired-panel proof-generation runs, 35 exact proof comparisons**, all reported acceptance/changed-statement rejection, and matching headers/statements. A separate maintained CLI proof is an additional generation run; its saved independent-claim verification accepts and its proof bytes equal the paired one-copy proof. This audit invokes no build, key setup, oracle or cryptographic verification; acceptance comes from the retained executions.

## What is combined

[Published integration 1bb3017](https://github.com/morgana-gpt/zoltraak/blob/1bb30176777c0132a928adb5bb238407be60c51b/src/verifier/prover/cubic/ranges.rs#L1-L19) combines guarded cumulative-work row scheduling with Boolean matrix evaluation by dependency levels. The previously integrated first Boolean message and fixed-XOR kernel remain. Seven `src` files match the exact reviewed payloads `72af8491aadb73ab1395bf9c7b0c84b1041508bc` and `c4866c7a3340a58bc097fb5550394b446358d642` (five production files and two test files); the [source hash table](data/final-integrated-prover/source-payloads.csv) records the byte comparisons.

The generic Verifier still defaults to selected-root traversal. The [maintained EVM CLI](https://github.com/morgana-gpt/zoltraak/blob/1bb30176777c0132a928adb5bb238407be60c51b/tools/evm-message-proof/src/main.rs#L173-L201) explicitly selects parallel Boolean levels by default, with `RCS_BOOLEAN_MATRIX_EVALUATION=selected|serial|parallel` overrides. Serialized keys, equations, program identity, transcript and proof/security parameters are unchanged. This is a combined comparison, not an attribution of every gain to either individual change. The [same-binary node-only study](https://github.com/morgana-gpt/zoltraak/blob/0a14a1752cfd5759242c362e8455933e69051c96/IRs/Prover-boolean-matrix-levels-runtime.md#L23-L65) supplies a separate scheduling/cache control.

Baseline is the frozen main build from `0875ad40dcae83a942dd0697ea0762fed63a175c`, which already includes the Boolean first-message and fixed-XOR changes. Both builds use the same 985-component source and 998-component typed-boundary key, ID `404627eb1e0ca3a9d2a62dc3fd4a17d915c8bea74ed5e8ebb57cdd598a6d911f`. They use native CPU compilation, 24 backend workers, `RAYON_NUM_THREADS=48`, Ordinary profile `(24,24,16,8)`, inverse rate log 1 and protocol 14. Input/output axes remain 14/13, with 56-word physical tuples.

Original and storage panels each use separate baseline/candidate processes. Every process has one warmup and three measured rounds, with the starting case rotated. Thus the original panel has 38 runs/19 comparisons and storage 32/16, including four warmups overall. Tables exclude warmups; three-sample ranges are descriptive, not confidence bounds. The scope is repeated closed PermCS work with reset run/state/allocator origins and fresh public-row addresses, not a block, transaction batch or one larger message. Source/opcode semantics, claims and resource endpoints are unchanged.

## Warm original workload

Times are milliseconds, median [minimum, maximum]. Each copy has 445 source visits and 17 native Keccak permutations. The singleton backend anchor is not repeated.

| Copies | Frozen baseline | Combined | Change |
| ---: | ---: | ---: | ---: |
| 1 | 199.595 [198.501, 205.914] | 134.042 [128.119, 142.469] | −32.84% |
| 2 | 212.040 [211.808, 219.432] | 145.855 [142.099, 157.379] | −31.21% |
| 3 | 220.801 [214.549, 222.210] | 150.685 [149.124, 156.565] | −31.76% |
| 4 | 218.539 [212.442, 228.078] | 154.286 [153.327, 164.868] | −29.40% |
| 64 | 348.478 [346.607, 363.063] | 261.829 [251.249, 282.738] | −24.86% |
| 512 | 1,012.882 [977.275, 1027.468] | 804.171 [783.208, 857.134] | −20.61% |

The inactive-matrix medians change from 87.368–95.401 ms to 35.310–36.952 ms. At 512 copies, common-layer medians are 632.513→476.520 ms, while source folds remain 8.636→8.721 ms. Differences of separate phase medians are not an additive decomposition of whole-proof differences.

Verification is outside proving: one-copy medians are baseline/combined 188.351/205.638 ms, and 512-copy medians 270.633/266.049 ms. The smaller workload's verification increase remains visible; no timing cause is established. The [full ranges](data/final-integrated-prover/ranges.csv) include verification, resources and every retained phase.

## Warm matched-gas controls

The five existing controls repeat approximately 7.55 million execution gas: original ×512 totals 7,551,488, SLOAD ×448 totals 7,550,144, and SSTORE ×188 totals 7,551,208. Storage cases access eight distinct initially cold slots in logical tries with 32 or 4,096 populated keys. Logical fixture size is not the number of nodes opened in the proof. Case construction and its distinct opened-subtree counts are documented in the [published storage study](https://github.com/morgana-gpt/zoltraak/blob/1ba0b35ba20d0d95f9380510bc845b3a97188a8e/benchmarks/evm/storage-access/README.md#L1-L30).

| Case | Frozen baseline median [min, max] ms | Combined median [min, max] ms | Change |
| --- | ---: | ---: | ---: |
| Original ×512 | 912.456 [902.972, 971.287] | 746.963 [745.930, 782.316] | −18.14% |
| 32-key SLOAD ×448 | 1,517.275 [1500.166, 1592.285] | 989.076 [976.923, 1054.823] | −34.81% |
| 32-key SSTORE ×188 | 1,343.803 [1335.233, 1359.692] | 852.743 [852.244, 878.695] | −36.54% |
| 4,096-key SLOAD ×448 | 2,749.579 [2729.845, 2766.295] | 1,761.008 [1725.010, 1787.208] | −35.95% |
| 4,096-key SSTORE ×188 | 2,347.847 [2347.120, 2381.598] | 1,467.507 [1467.310, 1521.023] | −37.50% |

Matrix medians change from 87.010–89.488 ms to 34.744–36.474 ms. SLOAD common-layer medians change from 1049.966→572.572 ms at 32 keys and 2057.968→1117.865 ms at 4,096; SSTORE from 921.821→503.685 and 1694.738→881.155 ms. These observations support the combined result but do not isolate individual mechanisms or establish general throughput for other programs/masks. All samples, controls and phase ranges are retained in [runs](data/final-integrated-prover/runs.csv) and [summary](data/final-integrated-prover/summary.csv).

## Cold proof, setup and verification

| Run | Source prepare ms | Key/setup ms | First proving ms | First scatter/maps span ms |
| --- | ---: | ---: | ---: | ---: |
| Original baseline warmup | 5,267.324 | 19,814.874 | 894.945 | 699.401 |
| Original combined warmup | 5,570.495 | 20,186.611 | 845.299 | 708.051 |
| Gas baseline warmup (512 copies) | 5,258.279 | 19,342.733 | 2,053.260 | 978.310 |
| Gas combined warmup (512 copies) | 5,253.969 | 19,753.550 | 1,898.347 | 976.799 |
| Separate maintained CLI (one copy) | 5,269.542 | 20,249.936 | 820.096 | 675.975 |

The CLI's total prepare phase is 20,372.636 ms, including its key/setup phase. Its in-process verification is another 200.466 ms. A fresh independent-claim CLI verification reports 190.881 ms for verification, excluding its own source preparation (5,275.919 ms) and key creation; the latter is not separately timed in that report. These figures are individual retained runs, not a cold-time median or a single all-in process timer.

The cold scatter/maps span includes first-use eager map preparation and application; it is not an isolated map-compilation measurement. The much smaller warmed 134 ms proof must not be presented as first-proof latency. Original combined plan construction is 115.511 ms and gas combined 99.748 ms, inside setup, with 14,600,176-byte structural capacity. Fresh numeric factors/values remain per-call. Packing, witness validation, packed clones, setup and verification are outside the repeated proving timers.

Process lifetime peak RSS is original baseline/combined 4,003,264/4,033,908 KiB and gas 6,683,116/6,699,808 KiB. These include setup and the whole ordered sequence; they are not per-proof allocation measurements. Profile spans nest and must not be summed as independent wall time.

## Independent saved-result audit and provenance

The [audit](data/final-integrated-prover/audit.json) and [read-only audit source](data/final-integrated-prover/audit.py) check:

- All 70 paired-panel flags and proof files, repeated bytes within each case, 35 exact cross-build comparisons, schedules and both parent parity records.
- Exact statement/header equality with the separately independently audited node panels, whose literal public packets and source counts were reconstructed from typed claims. Count/PCS metadata is replayed; no fresh compiled-key full-header validation is claimed.
- The separate CLI statement reconstructed again from the independent typed claim and actual source-frame counts, exact count metadata, fixed public boundary, and byte equality with the paired one-copy proof. Its saved separate verification report accepts.
- Frozen executables, libraries, probe sources and dependency files; all runtime fingerprint metadata fields, including dependency fingerprints, match between the two builds. This metadata equality does not mean the implementations or binaries are identical: their actual hashes differ.
- All seven integrated source payloads against reviewed commits, and the baseline source snapshots against immutable copies and pinned Git blobs.

The [baseline manifest](data/final-integrated-prover/root-manifest.json) preserves build-time paths to main's old `cubic.rs` and `sumcheck.rs`. Those live paths legitimately evolved. The audit resolves the immutable `source-snapshot` copies and their `0875ad4` Git blobs instead of mislabeling current source as the old build. Probe caller source changes explicitly add mode activation/reporting. The inherited `baseline_commit` report literal is historical; the manifest's frozen source revision and binary/library hashes identify each build.

| Frozen artifact | SHA256 |
| --- | --- |
| Baseline native library | `6f0d7b7d4999731fd0eb17fc366ce44f452a01f11ad6c5b29dfa06ba6fd08705` |
| Combined native library | `66799ebec6f0d48bf73d739f7f0de8a1915234ea87fdd080e6dc2200e7ffdd92` |
| Combined original probe | `7cb305d523f5f0fa98766fa1d757e448c89e296180399629d29ee43ac324fcc0` |
| Combined storage probe | `d6552f9f748c2a39291db2806b153e579b0e2cb9c291eb52f0f1f55c5fabdb0c` |
| Maintained native CLI | `9faf24df1c753e0ff9c55aff4517b5a1bb914df18301755b38bb2e06e2ef8650` |
| CLI proof (115,105 bytes) | `4606a26707ba7a4beb254a51d20c8aab56495fda5e3b6c4aeeabdc938e1261ad` |

The negative paired check changes public tag 89→88, not a separately mutated semantic root/output. Acceptance is the retained harness decision; this auditor does not rerun crypto verification. The CLI's [independent-claim verification path](https://github.com/morgana-gpt/zoltraak/blob/1bb30176777c0132a928adb5bb238407be60c51b/tools/evm-message-proof/src/main.rs#L126-L144) reconstructs the statement from typed inputs and source-count metadata, rather than trusting the saved statement as public advice.

[Original baseline](data/final-integrated-prover/original-baseline-report.json), [original combined](data/final-integrated-prover/original-candidate-report.json), [gas baseline](data/final-integrated-prover/gas-baseline-report.json), [gas combined](data/final-integrated-prover/gas-candidate-report.json), [CLI prove](data/final-integrated-prover/cli-prove.stdout.json), [separate verify](data/final-integrated-prover/cli-verify.stdout.json), [proof hashes](data/final-integrated-prover/proof-files.csv), [file hashes](data/final-integrated-prover/artifact-files.csv) and [setup](data/final-integrated-prover/setup.csv) retain the evidence. Large sources, binaries and proofs remain on HDD under `/home/codex/work/evm-message-proof-artifacts/final-integrated-prover/` and the manifest's frozen build directories, not in Git.
