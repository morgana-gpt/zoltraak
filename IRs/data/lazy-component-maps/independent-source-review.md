# Independent source review: per-component static maps

Conclusion: no blocker found in published commit
f5a0db850380963e807107a6d73152caa1002ab4, based on
1bb30176777c0132a928adb5bb238407be60c51b. The production change is confined to
tables.rs and layer.rs. This is a read-only source/mathematical review; the
reviewer ran no build, oracle, key setup, proof or verification and edited no
source. Resource's separate check results are not represented as reviewer runs.

## Exact arithmetic equivalence

Let E be the existing immutable normalized support, and E_c its entries for
component c in their original order. The existing
[component index](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/verifier/entries.rs#L20-L46)
returns exactly that contiguous original slice. The old eager constructor
accumulated all components' rows while traversing E; the new
[single-component constructor](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/verifier/prover/tables.rs#L233-L250)
traverses E_c. Thus each channel/row has the identical affine constant and
ordered list of column/coefficient terms. Row growth, zero-coefficient handling,
conversion to the native field and Map::for_component are unchanged.

Consequently the same Map variants, mixed-view partition, Boolean columns,
native terms and static weighted-bit tables are constructed. Each affine map
k + sum_j a_j x_j is identical for arbitrary source values, including invalid
assignments; this does not rely on a valid witness. The fingerprint body only
changes how its component channels are located, retaining the same row suffix,
gamma/beta combination, absent-column behavior and output arithmetic.
[Fingerprint access](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/verifier/prover/tables.rs#L304-L320).

This preserves every component's static maps when requested. It does not skip
an inactive component's matrix polynomial: later inactive M_i recovery is a
different graph-evaluation path, untouched by this diff.

## Initialization and changing statements

The directory contains one OnceLock per validated key component. The
[accessor](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/verifier/prover/tables.rs#L253-L263)
initializes it only from that same key's component metadata and normalized
support. The cache contains static constants/coefficients/tables, not witness
columns, visit counts, transcript points, gamma/beta or evaluated values.

Scatter requests a component only when its authenticated instance count is
positive. Zero-count Parts retain empty input/channel vectors as before. A
component first activated by a later statement obtains the same immutable maps
on demand; previously initialized maps may remain without affecting the new
selection. The row application jobs still include only positive-count Parts.
[Scatter requests and jobs](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/verifier/prover/tables.rs#L413-L445),
[map application](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/verifier/prover/tables.rs#L513-L533).

The bus can safely obtain the directory without the previous incidental
"scatter prepares all maps" expectation. Every live fingerprint job requests
its own component before applying the unchanged function. That removes an
initialization-order precondition, not a protocol or witness-validity check.
[Bus path](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/verifier/prover/layer.rs#L273-L318).

## Worker-first reload and locking

On a fresh reloaded key, both the map directory and normalized support can be
empty. The dependency order is directory completion, then component lock,
then support lock if needed. Support derivation reads the validated program;
it never requests component maps. There is therefore no reverse dependency or
initialization cycle. Concurrent requests for the same component publish one
complete immutable map, and different components can wait on the one support
derivation without needing each other's maps.

Support expansion, normalization/index construction and map compilation do not
dispatch to the worker pool. Static weighted-bit construction is also serial;
the checked [BitColumnWeights wrapper](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/kernels/packed/column_fold.rs#L136-L143)
delegates to a serial constructor in the current target path. The existing
caller's bus pool can therefore perform first
access without a nested pool invocation or a dispatcher-dependent lock cycle.
No new unsafe operation is introduced.

This is source-level reasoning. The added worker-first/reloaded-source check
was inspected but not executed by this reviewer. No prediction of cold speedup
is made before the root-controlled measurements.

## Ownership, identity and boundaries

PreparedMaps is still a private Verifier-side cache, not part of serialized
Program/Matrices data or the key identity.
[Verifier::new](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/verifier/mod.rs#L123-L147)
creates empty caches;
cloning or reloading a Program does not transport a separate map cache into a
new Verifier. The existing graph-derived fallback supplies genuine normalized
support after reload, with no external component index or map accepted.

The crate-private accessor takes a key argument and relies on its cache being
owned by that same key. All production callers satisfy this: both obtain
s.key.maps and pass s.key. Future callers must preserve that ownership
invariant; equal directory lengths alone are not a key identity check.

Component/channel bounds are still supplied by validated program shape and
the existing jobs. Out-of-range indices would remain internal contract errors,
not a new public acceptance path. No serialization, graph authority, equation,
transcript, parameter or verifier decision is changed by this slice.

Recommendation: proceed with the planned cold/warm actual comparison. Keep the
first-use scatter/maps span distinct from eager-key setup and from the required
inactive graph polynomial recovery. No source repair is requested by this
review.
