# Storage controls at matched summed execution gas

At approximately 7.55 million summed execution gas, the tested storage
workloads take longer than the original nested-message workload. The small
proofs' milliseconds per gas hid this ordering behind fixed costs.

All five cases use one native executable, program, key and profile. Storage
contains either 32 or 4,096 keys; the account trie has two fixed accounts.
These are **repeated closed PermCS workloads**, with repeated run and allocator
origins and fresh public-row addresses. They are not one larger EVM message,
a transaction batch or a block. Each copy starts from its original state.

## Actual results

One cold warm-up of the original 512-copy case precedes three rotated rounds
over all five cases. The table retains every measured sample through its
minimum and maximum; no sample is discarded. Source/key setup, fixture
validation, exact cloning, tuple-balance checks, packing, packed-buffer cloning
and verification are outside proving time.

| Workload | Copies | Summed execution gas | Median seconds | Full range, seconds | Ratio to original |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original nested message | 512 | 7,551,488 | 1.242 | 1.221–1.416 | 1.00 |
| SLOAD, 32 storage keys | 448 | 7,550,144 | 2.197 | 2.195–2.398 | 1.77 |
| SSTORE, 32 storage keys | 188 | 7,551,208 | 1.973 | 1.913–2.056 | 1.59 |
| SLOAD, 4,096 storage keys | 448 | 7,550,144 | 4.049 | 4.048–4.356 | 3.26 |
| SSTORE, 4,096 storage keys | 188 | 7,551,208 | 3.455 | 3.448–3.583 | 2.78 |

Each storage copy accesses eight distinct initially cold slots. Writes change
the nonzero original value 5 to 9, followed by a warm output read. Full gas per
copy is 14,749 / 16,853 / 40,166 for the original / read / write cases. Summed
gas differs by at most 0.018%. Signed transaction admission, intrinsic gas,
fees and block integration are outside this admitted-message program.

All sixteen actual proofs verify and reject the tested changed public
coordinate. Each case's three measured proof byte strings are identical;
the warm-up matches its case too. The original 512-copy proof is also
byte-identical to the earlier current-key scaling proof, SHA256
`b90bf6ddbf712211d8529b2c3f2c19d4da574762c90cf621f4a10be53853163d`.

Source compilation takes 5.274 s and shared key preparation 19.405 s. The
separate cold warm-up takes 2.468 s. Peak process RSS is 6,680,636 KiB
(6.37 GiB), a cumulative high-water mark including setup and preceding cases.
It is not a fresh memory peak for each workload.

## Where the work goes

The common quadratic stage accounts for most of the difference. It includes
ordinary constraint reductions, the native final base and interleaved common
callbacks; its spans must not be added to their nested subspans.

| Workload | Common quadratic, s | Universal contraction, s | Paired Keccak prefix, ms | PCS opening, ms |
| --- | ---: | ---: | ---: | ---: |
| Original | 0.867 | 0.104 | 36.304 | 98.899 |
| SLOAD, 32 keys | 1.751 | 0.110 | 40.823 | 146.240 |
| SSTORE, 32 keys | 1.549 | 0.111 | 36.649 | 127.249 |
| SLOAD, 4,096 keys | 3.378 | 0.115 | 63.497 | 229.886 |
| SSTORE, 4,096 keys | 2.841 | 0.109 | 53.086 | 230.524 |

The fixed matrix cost remains near 0.1 s and does not explain the larger
differences. Gas is not a uniform unit of backend work:

| Workload | Boolean row instances, millions | Keccak calls | 256-call blocks | Explicit source port words, millions | Packed words, millions | PCS log |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Original | 150.066 | 8,704 | 34 | 16.205 | 8.014 | 23 |
| SLOAD, 32 keys | 184.104 | 15,680 | 62 | 23.192 | 11.270 | 24 |
| SSTORE, 32 keys | 149.229 | 11,092 | 44 | 20.087 | 9.547 | 24 |
| SLOAD, 4,096 keys | 309.948 | 36,736 | 144 | 41.252 | 20.598 | 25 |
| SSTORE, 4,096 keys | 254.679 | 28,764 | 113 | 37.471 | 18.145 | 25 |

Source port counts are explicit words on both sides before backend padding;
they exclude the fixed public-boundary adapters. Keccak prefix times describe
only that protocol stage, not raw permutation or whole-proof throughput.
The differing PCS domains also contribute to total time.

Equal weighted row counts do not ensure equal prover cost. For example,
32-key SSTORE has fewer active static Boolean rows than the original
(68,978 versus 79,939) and essentially the same post-three-bind ABC payload.
Its instance axis is larger, and 737 child-reference-decoder rows hold 32.66%
of weighted Boolean work versus 16.09% in the original. Their longer vectors
increase working-set size and can interact with contiguous guided scheduling.
The [exact shape analysis](analysis/analysis.md) rules out simple padding and
row-count explanations. Cache and load imbalance remain hypotheses; these
measurements do not establish a cause for the entire common-stage gap.

## Construction, validation and reproduction

The [repetition and integer-balance implementation](https://github.com/morgana-gpt/zoltraak/blob/e86e4cf173207cf165eb6d4d465f48829bcce10d/benchmarks/storage-control/storage_control.rs#L30-L151)
keeps one entry anchor, clones every original source frame, and maps public
address a in copy k to a + kR, where R is the original public-row count.
The driver checks original local equations, exact source clones, adapter
addresses, multiplied counts and full padded integer tuple balance. Adapters
must have no local equations. No repeated witness file is written to disk.

The [independent review](review/review.md) verifies this construction and its
reset-state scope. The [artifact audit](independent-audit/audit-memo.md) separately
reconstructs all five complete statements from independent claims and base
frame counts, replays deterministic packing with the retained header's view
partition, and checks all saved proof lengths, lane footers and byte parity.
It checks saved acceptance records rather than rerunning a verifier. The
negative changes packet tag 89 to 88; it does not mutate a semantic root/output
claim separately. The audit's note that e86e4cf was unpublished describes its
state when written; that exact source is now published in the link above.

The build uses `target-cpu=native`, Ordinary Boolean profile, protocol 14,
inverse-rate log 1, 24 backend workers and `RAYON_NUM_THREADS=48` on the same
EPYC host. This is a fresh build for this cohort: the RCS and serde_json rlib
bytes differ from the older small-control build. All five cases here use
the same frozen new executable/libraries, so no cross-build ratio is used.
There is no topology-cache or experimental kernel change in this build.

The [small-control study](https://github.com/morgana-gpt/zoltraak/blob/1ba0b35ba20d0d95f9380510bc845b3a97188a8e/benchmarks/evm/storage-access/README.md#L1-L76)
contains the canonical trie generator, independent claims, finite recipes,
actual opened-subtree counts and package versions. Regenerate those witnesses
and the current original nested witness, then use the five labels, factors and
independent claims recorded in [cases.json](cases.json). Its retained absolute
paths document the measured host; adapt paths for a new checkout.

```sh
benchmarks/storage-control/build.sh /path/on/hdd/storage-matched-gas
/path/on/hdd/storage-matched-gas/storage-control-native \
  SOURCE.json CASES.json VALIDATION_DIRECTORY validate
RAYON_NUM_THREADS=48 /path/on/hdd/storage-matched-gas/storage-control-native \
  SOURCE.json CASES.json PROOF_DIRECTORY prove 3
```

Raw [report](measured-report.json), [summary CSV](summary.csv),
[summary JSON](summary.json), [proof hashes](proof-hashes.json),
[build manifest](build-manifest.json) and [input hashes](input-hashes.json)
retain every sample and exact artifact identity. Generated binaries, source
exports, witnesses and proofs remain on HDD, outside Git. The shape extractor's
source and build command are included; its generated `catalogue` executable is
omitted, while its original artifact hash remains in the analysis records.
Published CSVs use LF line endings and the audit script has one final newline.
The [normalization map](publication-normalization.json) and `HDD-SHA256SUMS`
files preserve the original audited hashes; measured HDD artifacts are untouched.
