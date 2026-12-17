# Parallel evaluation of matrix row-point groups

This experiment changes only the scheduling of required inactive-component matrix evaluations. It is isolated from the Boolean first-message, weighted-row, fixed-XOR and topology-cache experiments. No adoption or speedup is claimed before complete matched proofs.

## Mathematical result preserved

For every selected component i, the source contraction is the sum of its native, Boolean and slot matrix terms. Write these partial sums as M₀(i), M₁(i), M₂(i). The returned value remains M(i) = M₀(i) + M₁(i) + M₂(i). Each term uses the original root, source point and channel scale. Slot terms retain their gamma and slot-tail factors. No matrix is omitted merely because its component has no witness visits: those values are required off the Boolean cube by the existing component-axis product.

The three groups use different row-point coordinates. Their graph values, reachability vectors and factor caches are local to each evaluation. Evaluating those independent groups concurrently therefore preserves each partial result. Ordered collection and reduction retain group order and the earliest group error. Field addition is exact, so the regrouping introduces no numerical approximation.

The existing normalized support, graph, key serialization, verifier relation, source program and proof parameters are unchanged. Input selection dimensions and prepared root groups are checked before dispatch. Root evaluation keeps its existing validation.

## Scheduling and limitations

Only three group jobs are submitted to the existing donor pool. Each graph evaluation remains sequential. The current caller is at the top level of the proof; neither it nor the graph evaluator may introduce a nested donor-pool dispatch. The pool rejects nesting rather than silently running it sequentially.

The tracing dispatcher and parent span are captured on the caller and restored within each job. Group-specific spans distinguish native, Boolean and slot work. Durations of simultaneous child spans overlap and must not be added to recover wall time.

Three tasks cap the available parallelism. If one group dominates, the reduction may be small. Concurrent graph evaluation increases simultaneous scratch allocation and can compete for memory bandwidth/cache. These effects require actual measurements, including small and storage-heavy workloads, before adoption.

## Validation status

Source and mathematical review found no blocker. The native maintained-tool release build passes. The existing arbitrary off-cube contraction oracle passes against both portable and sparse-entry references for Ordinary/Rmfe16 and bit/word source compilation. Native all-target and no-prover library checks pass. The [build manifest](data/parallel-matrix-groups-build.json) and [validation record](data/parallel-matrix-groups-validation.json) retain commands and artifact hashes. Complete paired proof measurements are pending. This document records an experiment, not an integrated runtime change.

The isolated [implementation](https://github.com/morgana-gpt/zoltraak/blob/bdc1a9bdc633fb58b6d489284f7b7582f0fad74e/src/verifier/matrices.rs#L329-L390) is published for review.
