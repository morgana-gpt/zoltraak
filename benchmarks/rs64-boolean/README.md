# RS64, RMFE16 and two Boolean reduction orders

This repeats the earlier isolated nonlinear benchmark on the RS64 cherry-pick branch. It compares the evaluated ABC reduction and the same reduction plus input scatter and Boolean affine maps. It is not a whole-EVM proof-time measurement.

The branch starts at the existing published benchmark commit `4bfb3e4141d7381c7c7e52d2315a2b10f19b882e`. It cherry-picks the RS64 feature commits `66f304835f29ded3ff1fc1cf59722bd085d654c4` and `42495f626ca41c081457e4bf3ece6c9c7994f260`. The later shared-prover optimization commits and optional GFNI kernel are excluded. The existing EVM cubic arithmetic, delayed Boolean expansion and sparse component handling are retained. This is therefore a comparison of the selected RS64 implementation on this branch, not a measurement of master's later optimized RS64 backend.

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
