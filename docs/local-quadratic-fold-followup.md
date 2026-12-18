# Follow-up: batching the Rs64 word field fold

This checked fold-only change did not establish a material local quadratic
speedup in the paired follow-up. Its word-fold median falls about 1.3–1.5%, with
overlapping sample ranges, while the matched kernel total and full arithmetic
wrapper remain nearly unchanged. This report preserves the
[first experiment](local-quadratic-comparison.md) as historical evidence.

Two frozen native executables were used without rebuilding. Baseline source is
`74f7da4fa67f2c29d69c0b5fbdc71f8851c16675`; candidate source is
`91422bb98b90b2a01b6b97ba2683630ef8dac8d7`. The candidate's
[fold implementation](https://github.com/morgana-gpt/zoltraak/blob/4a3a56f086927f714adf476fcc36ac601c959eda/src/verifier/prover/rs64.rs#L363-L395)
groups consecutive small source rows into larger joined output jobs. It retains
the same table, field operations, row/pack mapping and output values. It changes
neither the message nor the cubic/Phi protocols. Its independent oracle and full
stream gates were already accepted before this performance run.

All values below are median milliseconds at 1,048,576 instances, with four
native workers, four Rayon workers, System allocation and the accepted
`-C target-cpu=native` settings. Actual executable and all 92 library hashes per
runtime were checked. Field, transcript, parallel and verifier library hashes
are identical between the two runtimes.

| Word local stage | AND baseline | AND candidate | ADD baseline | ADD candidate |
| --- | ---: | ---: | ---: | ---: |
| Field fold | 11.916 | 11.759 | 11.581 | 11.408 |
| Matched kernel total | 38.323 | 38.398 | 37.525 | 37.686 |
| Arithmetic wrapper | 43.533 | 43.597 | 42.538 | 42.631 |
| Complete conditional local prover | 49.675 | 49.299 | 54.833 | 54.062 |

The matched total is formed separately for every sample from the three
**disjoint** Rs64 message, field fold and remaining cubic spans, then summarized.
It is not a sum of nested inclusive timings. Complete local proving also
includes operand transforms, raw-port normalization and Phi/grind, as in the
first report. It excludes matrix transport, commitment, PCS and the separately
checked original-data endpoint oracle.

The old-RCS source path is unchanged and was measured as a control in every
process:

| Old-RCS control | AND baseline runtime | AND candidate runtime | ADD baseline runtime | ADD candidate runtime |
| --- | ---: | ---: | ---: | ---: |
| Field fold | 4.014 | 3.979 | 4.558 | 4.176 |
| Matched kernel total | 38.387 | 39.498 | 39.106 | 39.597 |
| Arithmetic wrapper | 38.525 | 39.631 | 39.267 | 39.756 |
| Complete conditional local prover | 43.349 | 44.598 | 44.148 | 44.621 |

These control movements and the overlapping word-fold samples caution against
interpreting the small complete-local decrease as a reliable gain. This bounded
test provides no full-prover speedup estimate and motivates no extrapolation to
EVM performance.

## Sampling and process boundary

The frozen CLI takes only an output directory and count. It cannot serve
attached requests while retaining workers across runtime versions. The
[source-only controller](../benchmarks/word-chiplets/run_fold_followup.py) therefore
ran four sequential process blocks: baseline, candidate, candidate, baseline.
They form two pairs with reversed order, with exactly one native request active
at a time. Every process runs its existing one warmup salt followed by four
measured salts, alternating old/word and AND/ADD order internally.

Each table cell contains **eight observations**, from two processes repeating
the same four deterministic measured salts. These are not eight distinct salts.
Workers remain warm within each process; this is not attached cross-version
alternation. No timing from an identity-only correctness gate is included.

## Proof and artifact checks

All 80 sampled local proofs and 16 additional positive control proofs accepted.
All 104 rejection controls passed, including 24 actual emitted false proofs;
eight separate invalid-relation scan guards rejected as well. Each proof hash
matches both its paired runtime and the historical native baseline. Source-data
and original-port data hashes also match between paired samples. Thus every
timed positive still has its complete transcript and original-data endpoint
checked. This remains a conditional local proof experiment, without PCS.

The [raw follow-up evidence](../benchmarks/word-chiplets/results/local-quadratic-fold-followup-v1.json)
contains per-sample timings, process IDs and reaping status, exact manifests,
data/proof hashes, all controls and the controller hash. Artifacts are retained
under `/home/codex/work/evm-message-proof-artifacts/word-chiplets/local-quadratic-fold-followup-v1/`.
All four children were explicitly waited/reaped before the native slot was
released. No further timing or implementation change is part of this follow-up.
