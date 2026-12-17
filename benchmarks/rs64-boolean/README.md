# RS64, RMFE16 and two Boolean reduction orders

This repeats the earlier isolated nonlinear benchmark on the RS64 cherry-pick branch. It compares the evaluated ABC reduction and the same reduction plus input scatter and Boolean affine maps. It is not a whole-EVM proof-time measurement.

The subsequent [complete-proof and allocator audit](../rs64-audit/README.md) finds no omitted RS64 reduction stage, but measures about 2× for complete proofs on the 600M cyclic-AND control and 1.2–1.6× on the reference mixer. The large regroup/release gap in this isolated result is configuration-sensitive. The original measurements below are preserved.

The branch starts at the existing published benchmark commit `4bfb3e4141d7381c7c7e52d2315a2b10f19b882e`. It cherry-picks the RS64 feature commits `66f304835f29ded3ff1fc1cf59722bd085d654c4` and `42495f626ca41c081457e4bf3ece6c9c7994f260`. The later shared-prover optimization commits and optional GFNI kernel are excluded. The existing EVM cubic arithmetic, delayed Boolean expansion and sparse component handling are retained. This is therefore a comparison of the selected RS64 implementation on this branch, not a measurement of master's later optimized RS64 backend.

The [benchmark adapter](https://github.com/morgana-gpt/zoltraak/blob/b5ae0f560da8378d4411439838555d218e5a891b/src/verifier/prover/axis_bench.rs#L474) uses the shared kernels and cubic reducer. RMFE product-projection jobs are tiled in this harness; this is a single-component specialization, not a timing of the full production common layer. The [generic RS64 interpolation](https://github.com/morgana-gpt/zoltraak/blob/b5ae0f560da8378d4411439838555d218e5a891b/src/verifier/rs64.rs#L90-L121) uses polynomial Lagrange weights with a public constant denominator, preserving verifier extraction and evaluation at interpolation nodes.

## Compared algorithms

- `ordinary-current`: current Boolean constructor, binding visit coordinates before constraint-row coordinates.
- `ordinary`: the earlier row-first Boolean control, binding constraint-row coordinates before visit coordinates.
- `rmfe16`: sixteen visits per polynomial embedding, the current product projection and field evaluation, then visit-first cubic reduction and four-coordinate normalization.
- `rs64`: sixty-four visits interpolated on the 64-point subspace, the current RS64 product message and field fold, then visit-first cubic reduction and six-coordinate normalization.

Unlike the earlier experimental y-RMFE row-first schedule, `rmfe16` here follows the existing profile's visit-first order. The row-first Boolean control remains explicit. The component axis is a singleton in these isolated measurements. Bus, Keccak, matrix/witness consistency, commitments, PCS openings, Fiat–Shamir and verifier time are outside these kernel timers.

The five real component families are copy-fragment, single-cell scratch declaration, memory growth, PUSH and trie child-reference decoding. Complete local frames come from the same retained nested-success fixture; repeats cycle complete frames. The cyclic-AND control has the same 8,192 rows and deterministic generator as before. Its large areas remain 150,061,056 / 300,130,304 / 600,260,608 row-visits.

The visit sweep is 1, 2, 4, 8, 15, 16, 17, 32, 63, 64, 65, 256 and 1,024: the earlier grid plus two points around RS64's 64-visit boundary. The first three algorithms retain the earlier benchmark's minimum 16-position visit cube; RS64 needs at least 64 positions. Missing positions are zero. Outside the timers, terminal values are multiplied by the known zero-padding equality factor to compare all algorithms at a common coordinate dimension. No division or zero challenges are introduced. These envelopes and the single-component layout limit conclusions about tiny components in a full mixed program.

## Costs and checks

`from_abc_ms` includes encoding/layout or RS64 message setup, product-message work, field table construction, all cubic messages/binds, axis regrouping/buffer release, and original-table low-coordinate normalization. `from_w_ms` additionally includes measured scatter and direct packed-Boolean affine maps. Generation and input adaptation to the benchmark's owned Part container are outside both. Front-end maps use direct XORs; production v-spark graph evaluation is outside this experiment.

Each case warms every algorithm once, then rotates algorithm order across seven samples for the visit sweep or three for dense area. All timed work runs serially, after builds/proof checks. Native release flags apply throughout dependencies, with 24 backend workers and 48 Rayon threads. The runner requires 32 GiB available host memory and caps address space at 24 GiB. Preflights are separate and excluded.

Every reduction checks cubic boundary and terminal equations, and packed modes check normalization against original bit planes. RMFE16 also checks product projection; RS64 compares its interpolated zero-on-subspace message with the actual folded product sum through the sumcheck boundaries. Small cases additionally compare the final original ABC value with an independent direct Boolean oracle. All algorithms must agree on the final padded original ABC evaluation. Deliberately incorrect product witnesses must fail reduction boundaries with local-equation prechecks disabled. These executable arithmetic checks do not constitute a new soundness theorem or verifier acceptance of an isolated benchmark transcript.

Build the `axis-rmfe-profile` Cargo target and retain compiler JSON at `.local/rs64-benchmark-build.jsonl`. `run.py` freezes the exact reported executable/library, records input hashes and runs both cohorts; `summarize.py` retains every sample and computes medians/ranges. The old benchmark artifacts remain associated with their original source and binary.


## Results

The final cohort has 2,220 timed reductions, 324 untimed warm-ups and eight incorrect-product controls. Every timed reduction passes its arithmetic checks and every incorrect-product control rejects. 2,016 timed small-case reductions also pass the independent original-table opening oracle. All four algorithms agree on their final original ABC value after zero-padding accounting.

Medians from evaluated ABC, in milliseconds, including encoding/message preparation, all reduction rounds and normalization:

| Workload | Visits | RS64 | RMFE16 | Current Boolean | Row-first Boolean |
| --- | ---: | ---: | ---: | ---: | ---: |
| Declare one scratch cell, 257 rows | 1 | 0.399 | 0.235 | 0.256 | 0.041 |
| Declare one scratch cell, 257 rows | 64 | 0.511 | 0.322 | 0.429 | 0.416 |
| Memory growth, 1,967 rows | 16 | 0.838 | 0.480 | 1.357 | 1.121 |
| Memory growth, 1,967 rows | 64 | 0.851 | 0.605 | 2.406 | 2.322 |
| Memory growth, 1,967 rows | 1,024 | 1.021 | 0.906 | 7.213 | 6.885 |
| Cyclic AND, 8,192 rows | 1,024 | 9.510 | 12.602 | 29.085 | 22.379 |
| Cyclic AND, 150M row-visits | 18,318 | 52.7 | 175.1 | 445.2 | 467.8 |
| Cyclic AND, 300M row-visits | 36,637 | 67.2 | 327.3 | 843.7 | 890.4 |
| Cyclic AND, 600M row-visits | 73,274 | 121.8 | 607.7 | 1642.2 | 1862.0 |

The unencoded row-first control wins the one-visit scratch case. RMFE16 wins several low-visit cases, including memory growth through 1,024 visits in this sweep. RS64 wins the larger dense controls and overtakes RMFE16 for cyclic AND by 1,024 visits. There is no universal visit-count cutoff: row count, packing occupancy, representation and normalization cost all matter. A component-level policy needs measurements on the mixed program as well.

For the large controls, medians including input scatter and Boolean affine maps are:

| Logical area | RS64 ms | RMFE16 ms | Current Boolean ms | Row-first Boolean ms |
| --- | ---: | ---: | ---: | ---: |
| 150M | 72.5 | 196.1 | 465.9 | 488.5 |
| 300M | 102.0 | 362.0 | 881.2 | 926.1 |
| 600M | 229.7 | 714.6 | 1749.1 | 1969.9 |

At 600M row-visits, RS64 is about 5.0× faster than RMFE16 for the inclusive reduction from ABC and 3.1× faster when these scatter/map costs are added. These ratios do not include commitment, PCS opening, bus or Keccak proving, so they are not whole-EVM prover speedups. Scatter plus direct Boolean maps costs about 108 ms here and becomes a substantial part of the RS64 total.

## Phase breakdown at 600M row-visits

The medians below are computed independently, so their sum need not equal the median parent. “Regroup/release” includes grouping/moving data and buffer release; this measurement does not identify an allocator-level cause.

| Phase, milliseconds | RS64 | RMFE16 |
| --- | ---: | ---: |
| Input/layout setup or ABC encoding | 0.59 | 15.46 |
| Product message/projection | 40.46 | 107.27 |
| Field fold/table construction | 19.01 | 74.30 |
| RS64 message interpolation | 0.06 | 0.00 |
| Cubic messages | 29.89 | 115.11 |
| Cubic binds | 21.22 | 72.93 |
| Axis regrouping and buffer release | 2.52 | 205.10 |
| Original-table low-coordinate normalization | 9.39 | 14.29 |

The large advantage includes both less arithmetic and a large difference in regroup/release time. At this size the initial RS64 field table has 9,379,840 ABC triples, versus 37,519,360 for RMFE16: 450,232,320 versus 1,800,929,280 bytes of triple payload, excluding vector metadata and other live tables. Those counts are derived from this rectangular fixture, not measured peak RSS. RS64's 64-visit grouping reduces this payload by four while also avoiding the separate RMFE polynomial-to-field table pass.

All sample ranges, rather than just medians, are retained in [result.json](result.json); every sample and phase counter is in [samples.csv](samples.csv). The input/binary/library hashes, compiler-artifact records and execution commands are in [manifest.json](manifest.json). Large RS64 core sample ranges are retained alongside its medians; the small control has no claim to represent every EVM matrix shape.

## Cherry-pick validation

The existing RS64 checks pass after adapting them to this branch's Boolean verifier API and source-component metadata: seven unit checks, seven RS64 integration checks, one direct/recursive-child check and fourteen tiled-verifier checks. One fixture-export test is intentionally ignored. Native checks cover ragged sizes, malformed gates, compensating errors, changed public data, cross-profile rejection, and Keccak/RS64 scheduling. Recursive checks include interpolation at nodes and off-domain and rejection of a corrupted RS64 claim. The recursive gate also handles narrower common row domains during application-key construction.

A new full Ordinary EVM proof for the retained nested-success message verifies. Its 115,105 proof bytes, header, statement, metadata and claim are byte-identical to the frozen pre-cherry-pick artifacts. [validation.json](validation.json) records those comparisons and the validation-log hashes. This protects the existing Ordinary control; it is not a full-EVM RS64 performance result.

The published branch contains the two RS64 feature cherry-picks, compatibility fixes and this benchmark. The old benchmark branch and its frozen results are preserved. The broader attempted rebase was not published.
