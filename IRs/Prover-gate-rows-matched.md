# Matched dense gate-row construction measurements

Ordered parallel construction reduces the median proving time of the retained
512-copy workload from 6,229.490 ms to 2,202.331 ms. This comparison uses the
frozen **fa9 dense backend**, not the current delayed packed-Boolean path.
There is no measured incremental packed-path speedup in this report.

## Configuration and independent checks

The [parallel profile source](https://github.com/morgana-gpt/zoltraak/blob/b53a3261ab85148be4ac11bf88c942b726bf8621/src/verifier/prover/layer.rs#L14-L48)
and [serial control](https://github.com/morgana-gpt/zoltraak/blob/e16ec9bde94c5254374f05747a09ed3016de7922/src/verifier/prover/layer.rs#L14-L40)
differ only in that constructor body. They use identical stage spans, resource
sampling, harness, verifier and parameters. Both use the production backend of
`fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd`, the ordinary Boolean profile,
protocol 14, inverse-rate log 1, 24 configured backend workers, and
`target-cpu=native` throughout their dependencies. The source program and key
are the same fixed 910-component admitted-message key.

The workload repeats one closed PermCS witness, retaining its original run and
allocator origins. It is not a batch of independently admitted transactions.
The public read-once addresses are distinct, and the single entry anchor is
not repeated. Both arms use three rotated rounds at 1, 64 and 512 copies,
preceded by a separate one-copy warm-up. Source compilation, key construction,
packing, packed-buffer cloning and verification are outside proving time.

The parent generated and verified ten proofs per arm and checked rejection of
each changed public statement. An independent artifact audit then compared all
ten paired proof files byte-for-byte, checked their SHA-256 hashes against the
original retained native baseline, and compared the actual statements and
headers. All match. No proof generation or verification was repeated by that
audit. The two actual executables also produced identical validation reports
on the same complete one-copy witness and independent claim.

The source oracle compares 320 cases, 96,235 ordered rows and 4,129,868 ABC
triples. Every index and value agrees with serial construction, including
constant, bit and field channels, missing columns, zero counts, partial words,
and low-instance strides through 16. Removing the serial control's identical
span recovers the original fa9 function byte-for-byte. The matched
program/key/profile fields and both executable hashes are checked separately.

## Actual wall times

All times below are milliseconds. Medians use the three warm samples, with
no outliers discarded. Warm-up times were 1,064.728 ms serial and 1,057.110 ms
parallel and are excluded from the medians.

| Copies | Serial proving median | Serial full range | Parallel proving median | Parallel full range | Serial gate-row median | Parallel gate-row median |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 347.032 | 342.991–356.148 | 339.755 | 339.679–345.020 | 7.156 | 1.023 |
| 64 | 1,005.058 | 680.507–1,041.548 | 621.875 | 588.999–651.511 | 451.169 | 28.133 |
| 512 | 6,229.490 | 6,190.317–7,252.085 | 2,202.331 | 2,130.044–2,379.331 | 4,601.938 | 482.740 |

The one-copy proving ranges overlap. The 64- and 512-copy median ratios are
1.616 and 2.829 respectively for this matched dense workload. These are not
asymptotic throughput estimates or measurements of the newer packed backend.

## Stage and process-resource observations

The construction change dominates the large-case wall-time improvement.
Other stages do not all become faster: at 512 copies, the inclusive Local
median rises from 69.371 ms serial to 187.438 ms parallel. These spans include
nested common-layer callbacks and must not be added as disjoint totals.

Resource samples are per-proof RUSAGE_SELF deltas covering all process
threads. At 512 copies, the serial minor-fault samples are 1,784,434,
1,746,378 and 1,737,664; parallel samples are 1,644,461, 606,078 and 390,971.
Every sample reports zero major faults. The first parallel 512-copy proof uses
9,851.116 ms of system CPU versus 5,584.757 ms serial, despite much lower wall
time. Later system-CPU samples also vary. All user/system CPU and context-switch
samples remain in the raw reports.

The serial 64-copy constructor samples are 491.326, 451.169 and 93.254 ms,
with whole-proof minor-fault counts 162,710, 157,887 and zero. These observations
support sensitivity to memory/page-fault behavior. They do not establish a
specific allocator cause; process-wide counters do not identify the exact
phase or ownership of each fault.

Both constructors materialize the same ABC payload: 7,214,063,616 bytes at
512 copies before allocation overhead. The parallel job list adds only index
metadata and no second ABC payload. There is no memory-footprint reduction
claim. The raw max_rss_kib fields are cumulative process high-water marks
including setup and earlier sizes, not fresh per-proof peaks.

## Evidence and scope of adoption

The [serial raw report](data/prover-gate-rows-serial-report.json),
[parallel raw report](data/prover-gate-rows-parallel-report.json),
[complete sample summary](data/prover-gate-rows-matched-summary.json),
[independent proof audit](data/prover-gate-rows-matched-audit.json),
[serial build manifest](data/prover-gate-rows-serial-build.json),
[parallel build manifest](data/prover-gate-rows-parallel-build.json),
[matched row oracle](data/prover-gate-rows-matched-oracle.json) and
[actual frame validation](data/prover-gate-rows-frame-validation.json)
preserve machine-local inputs, artifacts, hashes and counters.

The minimal implementation for review is the
[constructor-only change](https://github.com/morgana-gpt/zoltraak/blob/eda7e373fb4cfa10cc1e31fcce4390c4a54f3b2a/src/verifier/prover/layer.rs#L14-L42).
The current prover integrates that constructor in the dense fallback and keeps
delayed expansion for large ordinary Boolean workloads. Its
[current-library functional record](data/prover-current-library-integration.json)
checks exact previous success and rollback proof bytes after the integration.
These functional checks do not measure an incremental packed-path speedup;
the large-case timing comparison above remains scoped to the fa9 dense backend.
