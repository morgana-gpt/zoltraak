# Boolean matrix evaluation by dependency levels

This is a read-only implementation proposal. No source, protocol, key, program,
proof, or public input changed, and no new build, oracle, or proof ran for this
review. The first prototype should accelerate only the Boolean matrix group.
The three groups remain serial at the outer call site, and the existing
selected-root evaluator remains available as the fallback.

## Why this is a bounded candidate

The current validated key has 998 components and 815,983 authored graph nodes.
Its full Boolean closure contains 646,960 nodes in 29 dependency levels, with
716 distinct authored suffix descriptors. Its widest two levels contain 57,093
and 57,075 nodes; only level zero, with one scalar, contains fewer than 96
nodes. The slot closure has 169,023 nodes in 22 levels, and 535 distinct
authored suffixes. Native ABC has no roots in this key; native Keccak still has
real work, including slot matrices. These are source geometry measurements,
not runtime or speedup measurements. [Published extraction and definitions](https://github.com/morgana-gpt/zoltraak/blob/26ee1e33b800f2526d38e2eadf85b46968bbc0a5/benchmarks/prover-matrix-levels/README.md#L3-L22).

For the retained one-copy selection, the existing inactive Boolean closure has
581,275 nodes. Evaluating all Boolean roots adds 65,685 nodes, or 11.30%.
Another valid subset can have a much larger ratio: root count does not bound
dependency-closure size. A root-count threshold is therefore only a performance
heuristic. The first controlled prototype should explicitly opt in to this
measured key/closure through an experimental caller option. The plan itself
must remain generic and must not hardcode an EVM identity or key hash. Do not
silently make an all-root plan the default for arbitrary selections. Empty
selections, tiny keys, narrow/deep graphs and
sparse root selections can retain the original evaluator. A later default
policy needs its own measured selection cases. No universal speedup is claimed.

## Private structural plan

Derive a plan from the union of **all local roots in the Boolean group** after
the same graph and local-root directory have been validated. Do not use the
single global matrix root: its channel and component coordinates are different
from the local evaluation point. Do not cache field values across calls or
across groups. The native, Boolean and slot points can differ even for the same
node ID. The existing group points and subsequent aggregation are fixed by the
current source-contraction implementation. [Current evaluation and aggregation](https://github.com/morgana-gpt/zoltraak/blob/0875ad40dcae83a942dd0697ea0762fed63a175c/src/verifier/matrices.rs#L325-L368).

The plan needs an ordered root list, the exact dependency closure, node IDs
grouped by level, level offsets, the largest used ID, and a suffix-factor
sidecar. Define level(v)=0 for a node with no children and otherwise
level(v)=1+max(level(child)). The existing child-before-parent validation allows
one ascending derivation. Keep node IDs ascending inside each level for stable
scatter order and reasonable locality. Preserve root order and duplicate roots.

Use a private cache owned by the immutable validated matrix graph, for example a
prover-only, serde-skipped OnceLock in Matrices. The cache must not be supplied
externally or reused against another graph merely because IDs and lengths fit.
Derive it once during trusted construction or from the validated deserialized
graph. The graph remains authoritative and continues to determine serialization,
key identity and verifier evaluation. Use checked sizes; the first version can
use usize rather than impose an unnecessary u32 key-size restriction.

The existing native node representation already recognizes constants, aliases,
two-child splits and general sums. Its alias/split recognition preserves the
child dependency set, including the collapse of repeated same-child references;
the published authored levels therefore also describe the native dependencies.
Keep the native operation body and its edge/factor order for isolation.
[Native compilation](https://github.com/morgana-gpt/zoltraak/blob/0875ad40dcae83a942dd0697ea0762fed63a175c/src/recursive_tensor.rs#L239-L298).

## Factors and evaluation dataflow

For suffix s=(axis,low,high,block), compute at each new point p the weight
W_s(p)=product over j=0..high-low-1 of p[axis][low+j] when block's jth bit is 1,
and 1+p[axis][low+j] otherwise. These are the existing coordinate equality
factors, including every off-cube contribution. Intern the descriptors when the
plan is constructed and assign IDs in first-occurrence order. Compute a fresh,
immutable native-field weight array once per evaluation. The 716 authored
descriptors are an upper bound on the Boolean sum-node descriptors actually
needed after native alias/split recognition; measure the latter during plan
construction rather than assume equality.

Attach factor IDs to original sum-node factor occurrences through a flat
sidecar with node/edge ranges. This avoids a mutable HashMap and avoids repeated
factor-key lookup in each parallel callback. It need not duplicate the graph's
algebra or coefficients. One-bit split nodes can continue to read the supplied
point directly. Preserve coefficient conversion, characteristic-two addition,
the existing exact multiplication order and the value==ONE shortcut.
[Current factor and node evaluator](https://github.com/morgana-gpt/zoltraak/blob/0875ad40dcae83a942dd0697ea0762fed63a175c/src/recursive_tensor.rs#L550-L609).

For each Boolean level:

1. Borrow the already completed values and the fresh factor array read-only.
2. Use ordered parallel::map_collect to evaluate each node into one temporary
   result. No callback mutates the shared values, graph, transcript or factors.
3. After map_collect returns, scatter the results to their original node IDs in
   order. Only then start the next level.

Evaluate the scalar level serially and permit a small-level serial fallback.
On this key that leaves at most 28 parallel dispatches and synchronization
points for Boolean evaluation, rather than parallelizing all 51 Boolean/slot
levels initially. Keep slot and native groups serial. **Do not combine this
with outer three-group parallel dispatch.** The pinned pool explicitly rejects
nested dispatch; even a one-worker outer dispatch marks the caller as a pool
task. Its ordered map_collect blocks before returning.
[Pinned pool contract](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/parallel/src/lib.rs#L283-L305),
[ordered collection](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/parallel/src/lib.rs#L569-L586).

Keep this specialized to the private prover/native-field path. Do not add
Send/Sync requirements to the generic symbolic or recursive Scalar APIs.
Parallel field operations must have no hidden dispatch. Future callers must
retain this nonnested call-path contract. No new unsafe code is needed.

## Equivalence and validation obligations

For a validated immutable graph D, an ordered root list R, its derived plan P,
and any well-shaped field point p, the planned evaluator must return exactly
the current ordered evaluation of R, including arbitrary off-cube p.

The argument is induction on levels. Before level k, every completed child
contains its original native graph value. Factor table entries are precisely
the same equality products. Each independent callback therefore produces the
same constant, alias, split, or ordered sum as the serial evaluator. The barrier
and scatter establish that invariant for level k. Returning original root IDs
preserves order and multiplicity. No field value depends on thread scheduling,
and the existing channel scales, slot gamma weights, slot tail and subsequent
component weights remain unchanged. This also preserves the interleaved affine
source coordinate: it is evaluated as part of the same polynomial, not removed
because a component has no visits. Inactive matrices are not dropped.

Validate the selected-vector length and prepared directory as today. Check
rank, root existence and point coverage before factor preparation or dispatch;
do not turn malformed input into a panic in a worker. Empty requested roots
retain the current rank-only check and empty result, with no additional full
group point-width requirement. For a nonempty selection inside validated
Matrices, every local root in a group has the identical declared shape, so
coverage of a requested root implies coverage of every all-group root.
This implication is specific to the validated directory; it is not true for a
generic Description subset API. [Uniform group dimensions](https://github.com/morgana-gpt/zoltraak/blob/0875ad40dcae83a942dd0697ea0762fed63a175c/src/verifier/matrices.rs#L150-L199),
[current root validation and empty behavior](https://github.com/morgana-gpt/zoltraak/blob/0875ad40dcae83a942dd0697ea0762fed63a175c/src/recursive_tensor.rs#L498-L520).

After graph and point validation, node evaluation has no recoverable per-node
errors. Keep such errors outside the pool, preserve deterministic error
selection if any remain, and retain the old public/generic evaluator for
verification and fallback. Cache initialization must not bypass validation.
No selected-component metadata, private witness value, transcript challenge or
numeric result belongs in the persistent structural cache.

## Bounded implementation and comparison

The existing evaluator allocates a dense values array through its largest used
ID. For this entire 815,983-node graph, 16-byte field elements give a safe
13,055,728-byte upper bound for that array, not a promise that every group has
contiguous IDs. The widest Boolean level adds at most 913,488 bytes of result
storage. Level-ID arrays, offsets and factor occurrence IDs are additional
persistent memory; record their actual sizes. Do not duplicate all native nodes
or allocate a full second graph of field values. Serial scatter and dispatch
costs can limit the gain, so the histogram is encouraging rather than conclusive.

Implement the structural plan and immutable factor array with a serial
execution control first, then enable the same levels in parallel. This separates
saved reachability/HashMap work from scheduling gains. Keep setup time separate.
Record root validation, plan construction, factor preparation, per-level
evaluation, scatter, aggregation, total source contraction, and whole-proof time.
Use outer/per-level wall spans; summed worker spans are overlapping work, not
additional elapsed time. Preserve the original native/Boolean/slot work split.

Before root-controlled timing, check exact planned closure and levels against
the original traversal, compare serial and planned values at arbitrary off-cube
points and all source views, and check deserialized-graph fallback, repeated
roots, empty selection and dimensions. The final actual proof comparison must
retain the same key, statements, parameters and expected proof bytes, including
negative-statement verification. No such implementation or validation run is
claimed by this memo.

Recommendation: proceed with this bounded Boolean-only prototype. The real
frontier width and only 716 authored factor descriptors justify testing it ahead
of another broad graph rewrite. Keep the outer-group candidate unadopted, the
fallback explicit, and all-root selection amplification visible.
