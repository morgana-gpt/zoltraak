# Independent static review of the Boolean level prototype

Result: no mathematical or implementation blocker found in the reviewed
three-file production diff. This is a source review, not an independent build,
oracle run or proof verification. The implementation was local and unpublished
when reviewed, so there is no candidate source permalink yet. Exact file and
diff hashes are in source-snapshot.json; production.diff preserves the reviewed
change. No source was edited by this reviewer.

The review covers recursive_tensor.rs, verifier/matrices.rs and verifier/mod.rs
in the boolean-matrix-levels worktree, based on
da8a07ff334acb69759afc43dd7074cff6cc283b. Resource's separate compile/oracle
results are not claimed here.

## Arithmetic and ordering

- Reachability is the same backward child closure as the existing evaluator.
  Levels are computed in ascending original ID order, with every child in an
  earlier level. Constants and empty sums occupy level zero. The counting-sort
  construction keeps IDs increasing within each level.
- factor_starts records an offset for every original ID, including unreachable
  IDs; the final sentinel closes the last range. For a reachable Sum, factor_ids
  is appended in the exact original edge order and factor order. The local
  cursor consumes precisely that order. Repeated descriptors share a weight,
  not a child value or an edge coefficient.
- Fresh suffix weights implement the same coordinate equality products at the
  supplied point. Constant conversion, nonunit coefficients, split arithmetic,
  ordered edge sums and the value==ONE shortcut match the original native
  evaluator. Off-cube values and the affine source coordinate remain present.
- Each callback only reads the graph, completed values, coordinates and factor
  array. Ordered collection completes before serial scatter starts. Induction
  on levels therefore gives the original value at every reachable node. The
  original root order and multiplicity are preserved.
- The all-root result is filtered by enumerating the same immutable group
  directory used to construct the plan. This matches the order of the earlier
  selected matrix vector. Channel scales, slot gamma/tail factors and later
  component weights are unchanged. Only the Boolean group takes this path.

## Root, empty and error behavior

- The setter requires the validated prepared directory before creating a plan.
  Plan construction checks every root exists. Its checked last+1 and level
  arithmetic do not introduce silent narrowing.
- Evaluation checks point rank and root-width coverage before reading factor
  coordinates or entering the pool. For the nonempty selected Boolean group,
  validation already gives every local root the same dimensions; checking the
  full root set therefore adds no stronger point-width requirement.
- Empty selected root lists use the existing evaluator, preserving its
  rank-only/empty result behavior. An empty plan itself also retains rank-only
  validation. Selection-vector length and unprepared-directory errors remain
  outside dispatch. Existing malformed operand split behavior is unchanged;
  this review does not claim a broader error-API repair.
- No recoverable error remains inside a level callback. Missing plans fail as a
  controlled matrix error. The exclusive mutable setter makes the OnceLock
  initialization collision arm unreachable in the current call path.

## Clone, reload and authority

- The plan fields are structural IDs, offsets and suffix descriptors only. No
  transcript point, numeric factor, numeric node value, statement selection or
  private witness data survives in the persistent cache.
- The Matrices-owned graph and directory have no exposed mutation path. The
  private plan is created from that same graph. Cloning Matrices/Program clones
  that graph, directory and plan together, so the IDs continue to refer to the
  same definitions. Verifier itself has no new Clone implementation. This is
  a source-level ownership argument, not a separately executed clone check.
- Both cache and runtime mode are serde-skipped. Reload defaults to the
  selected-root mode with an empty cache; later opt-in derives a new plan from
  the validated reloaded graph. No external plan/index is deserialized.
- Program identity hashes the serialized Program. Because the added fields
  are skipped, setter calls and cached capacity do not affect that identity or
  the verifier relation. Generic and recursive scalar evaluation are unchanged.
- The crate-private evaluator assumes its plan comes from the same graph. The
  only production caller enforces that invariant through Matrices ownership;
  future callers must retain it rather than treat matching IDs/lengths as an
  identity check.

## Dispatch and experimental limits

The actual source-contraction call is made on the dispatcher after the earlier
active-matrix map_collect has returned. Outer matrix groups remain serial.
The level callback's scalar arithmetic has no pool dispatch; the next level
starts after the previous collection has returned. Thus no nested pool is
introduced on the current production call path. The explicit API documentation
correctly keeps nonnested use as a caller requirement.

The default remains selected-root traversal. SerialLevels and ParallelLevels
are explicit opt-ins using the same structural plan; fewer than 96 nodes in a
level run serially. There is no automatic all-root selection-amplification or
whole thin/deep-key policy. That is acceptable for this bounded experiment,
but must remain visible before considering a default change. No universal
performance or adoption conclusion follows from this review.

Recommendation: proceed to the already planned independent value checks and
root-controlled matched proofs, keeping all three modes in the same executable.
No source change was requested by this review.
