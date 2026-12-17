# Parallel evaluation of matrix row-point groups

Status: **hold adoption**. The inactive-matrix wall stage improves by about 15–25 ms, but complete proof results are mixed and the 512-copy candidate is 2.98% slower in this panel. All 19 matched proof pairs are byte-identical. The experiment changes only the scheduling of required inactive-component matrix evaluations and remains isolated from the Boolean first-message, weighted-row, fixed-XOR and topology-cache experiments.

## Mathematical result preserved

For every selected component i, the source contraction is the sum of its native, Boolean and slot matrix terms. Write these partial sums as M₀(i), M₁(i), M₂(i). The returned value remains M(i) = M₀(i) + M₁(i) + M₂(i). Each term uses the original root, source point and channel scale. Slot terms retain their gamma and slot-tail factors. No matrix is omitted merely because its component has no witness visits: those values are required off the Boolean cube by the existing component-axis product.

The three groups use different row-point coordinates. Their graph values, reachability vectors and factor caches are local to each evaluation. Evaluating those independent groups concurrently therefore preserves each partial result. Ordered collection and reduction retain group order and the earliest group error. Field addition is exact, so the regrouping introduces no numerical approximation.

The existing normalized support, graph, key serialization, verifier relation, source program and proof parameters are unchanged. Input selection dimensions and prepared root groups are checked before dispatch. Root evaluation keeps its existing validation.

## Scheduling and limitations

Only three group jobs are submitted to the existing donor pool. Each graph evaluation remains sequential. The current caller is at the top level of the proof; neither it nor the graph evaluator may introduce a nested donor-pool dispatch. The pool rejects nesting rather than silently running it sequentially.

The tracing dispatcher and parent span are captured on the caller and restored within each job. Group-specific spans distinguish native, Boolean and slot work. Durations of simultaneous child spans overlap and must not be added to recover wall time.

Three tasks cap the available parallelism. If one group dominates, the reduction may be small. Concurrent graph evaluation increases simultaneous scratch allocation and can compete for memory bandwidth/cache. These effects require actual measurements, including small and storage-heavy workloads, before adoption.

## Validation status

Source and mathematical review found no blocker. The native maintained-tool release build passes. The existing arbitrary off-cube contraction oracle passes against both portable and sparse-entry references for Ordinary/Rmfe16 and bit/word source compilation. Native all-target and no-prover library checks pass. The [build manifest](data/parallel-matrix-groups-build.json) and [validation record](data/parallel-matrix-groups-validation.json) retain commands and artifact hashes. Root subsequently completed the matched proof pair below. No new build, oracle, verifier, key setup or proof was invoked for this independent report. This document records an experiment, not an integrated runtime change.

The isolated [implementation](https://github.com/morgana-gpt/zoltraak/blob/bdc1a9bdc633fb58b6d489284f7b7582f0fad74e/src/verifier/matrices.rs#L329-L390) is published for review.

## Actual paired results

Root ran one warmup and three measured samples for each size in each arm, with
the first size rotated each round. These are fixed-key repetitions of a closed
PermCS workload with repeated run/state/allocator origins, not one larger EVM
message, a transaction batch or a block. Both arms use 24 backend workers and
48 Rayon workers. Timings exclude source/key setup, packing, packed-input
cloning, verification and negative checks. The warmup is excluded below.

| Copies | Baseline median, ms | Candidate median, ms | Candidate change |
| --- | ---: | ---: | ---: |
| 1 | 204.622 | 185.900 | −9.15% |
| 2 | 216.524 | 200.601 | −7.35% |
| 3 | 222.898 | 197.530 | −11.38% |
| 4 | 222.810 | 206.776 | −7.20% |
| 64 | 381.064 | 362.882 | −4.77% |
| 512 | 1,367.370 | 1,408.050 | +2.98% |

| Copies | Inactive before, ms | Inactive after, ms | Boolean child, ms | Slot child, ms |
| --- | ---: | ---: | ---: | ---: |
| 1 | 93.004 | 68.193 | 68.153 | 34.583 |
| 2 | 86.781 | 71.932 | 71.866 | 30.367 |
| 3 | 87.272 | 67.421 | 67.361 | 29.094 |
| 4 | 88.821 | 67.967 | 67.928 | 28.664 |
| 64 | 88.299 | 66.693 | 66.657 | 27.996 |
| 512 | 87.464 | 67.046 | 67.010 | 34.636 |

The inactive wall-stage median improves by 14.849–24.811 ms across the six
sizes. The Boolean child determines the critical path in this panel; the
children run concurrently. Their elapsed spans overlap, so Boolean plus slot
time is not total wall time and should not be added to the outer inactive span.
The native-ABC group's median overhead is only 0.027–0.058 ms for task,
conversion and tracing. Group-specific baseline spans are absent, not
zero-duration work.

Other controls move too. Source-fold medians rise from 10.551–10.729 to
16.030–16.195 ms, adding 5.379–5.611 ms despite unchanged kernel source. At
512 copies the common quadratic layer median rises from 967.223 to 1,035.819 ms,
while the whole proof rises by 40.680 ms. Those are observations, not an exact
additive decomposition or a causal attribution to this scheduling change.
Three samples per size and their full ranges support a local-stage saving,
but do not justify adoption against the mixed complete-proof result. Other
workloads and any combination with separate candidates remain unmeasured here.

The [ranges](data/parallel-matrix-groups-runtime-ranges.csv) preserve individual
samples, minima and maxima, including source folds, common/scatter/PCS phases,
group spans and graph subphases. Concurrent graph subphase sums also overlap;
they are work-duration aggregates, not a sequential breakdown of the proof.
RSS in raw reports is cumulative process high-water, not per-phase memory.

## Retained topology and imbalance

An already-retained same-key topology snapshot has 998 components, 120 active,
815,983 nodes and 1,234,072 patches. No new key setup or graph extraction was
performed for this report. Its all-key native-ABC group has no roots. Its prior
120-active selection has the following inactive closures:

| Group | Roots | Reachable nodes | Dependency edges |
| --- | ---: | ---: | ---: |
| Native ABC | 0 | 0 | 0 |
| Boolean ABC | 2,394 | 581,275 | 859,680 |
| Slot/port | 30,265 | 155,605 | 215,660 |

Thus only two groups carry substantial graph work for this key. The Boolean
group accounts for 78.9% of these reachable-node counts. Root count alone is
misleading: the slot group has far more roots but a much smaller closure.
An equal-cost-per-node model would give only about 1.268× ideal parallel gain;
that is a model, not a wall-time bound or prediction. Different node/factor and
aggregation costs, allocations and contention matter. The measured group
spans supply the actual imbalance evidence.

The native-ABC group means native R1CS row-point matrices. Its emptiness does
**not** mean that native Keccak work is absent: there are 17 Keccak calls per
copy, and their ports contribute to the slot group. The retained inactive
counts came from the prior selection rather than a fresh mask extraction;
the current 1-copy statement also has 120 active IDs. The snapshot is included
as [retained topology](data/parallel-matrix-groups-retained-topology.json),
SHA-256 `d483b679df5045207f099dfffdb4b916f31e48c69ca0ac9f9bffa591bd69c060`.

## Independent artifact audit and provenance

All 38 saved runs report acceptance and rejection of a changed public
coordinate. All 19 baseline/candidate proof pairs are byte-for-byte identical,
including warmup. Three measured proofs within each size also match. Six
header pairs, six statement pairs and validation records agree; counts,
statement repetition, header alignment/count blocks, proof sizes and PCS lane
footers reconcile. The negative flips the first public packet tag from 89 to
88, rather than independently mutating a semantic output/root claim. The audit
did not rerun cryptographic verification; outcomes are retained harness results.

Both arms have 985 source/998 complete components, maximum source tuple width
52, physical tuple words 56, input/output bits 14/13, Ordinary profile with
chunk bits 8, x/y maximum 24 and z maximum 16, protocol 14 and log inverse
rate 1. Program identity is
`404627eb1e0ca3a9d2a62dc3fd4a17d915c8bea74ed5e8ebb57cdd598a6d911f`.
Per copy there are 445 source visits and 35 public rows. One entry anchor
remains unmultiplied; total visits are 480n + 1, actual frame words 15,228n + 1,
packed words 15,653n + 1 and port words 34,038n + 2.

All 19 frozen build/baseline file entries and the root's candidate manifest
hash match. The baseline executable SHA-256 is
`8a4aecbed89f6c69c117494fb56d9e05de218fa92718c08e59f82b0e38cb3c94`;
the candidate is
`8705100bd1304ab4a2d8cb2fb25c9800ebd5b73063f5b08af0449fd23d5ed7d4`.
The candidate changes only `matrices.rs` from its base. Compared with the
older frozen runtime, the only additional relevant source difference is the
previously reviewed `extend_frames` visibility/comment change, not its body.
Compiler/features/profile/native flags and core donor/field/PCS/parallel/verifier
fingerprints match; three local-package fingerprints and the build path differ.
No perfectly isolated bytecode-level timing or code-generation cause is claimed.
The raw report's historical `baseline_commit` field is not build provenance.

Evidence includes raw [baseline](data/parallel-matrix-groups-runtime-baseline.json)
and [candidate](data/parallel-matrix-groups-runtime-candidate.json) reports,
[summary](data/parallel-matrix-groups-runtime-summary.csv),
[individual runs](data/parallel-matrix-groups-runtime-runs.csv),
[audit](data/parallel-matrix-groups-runtime-audit.json),
[proof hashes](data/parallel-matrix-groups-runtime-proof-files.csv),
[artifact hashes](data/parallel-matrix-groups-runtime-files.csv),
[root manifest](data/parallel-matrix-groups-runtime-root-manifest.json) and
[root parity](data/parallel-matrix-groups-runtime-root-parity.json).
Proof binaries and large statements remain on HDD under
`/home/codex/work/evm-message-proof-artifacts/parallel-matrix-groups-paired/`;
read-only audit scripts remain under `parallel-matrix-groups-independent-audit/`.
