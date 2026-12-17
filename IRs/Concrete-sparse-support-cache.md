# Sparse construction support cache

## Definition 1. Authoritative matrix graph

The **authoritative matrix graph** describes every coefficient of the fixed
program tensor T. Its validated shape, graph and root form the serialized
verification key and determine the program ID. Proof verification evaluates
this graph. A prover cache does not change these coefficients, the key
serialization or the accepted execution relation.

The graph compiler initially receives a `SparseProgram`: protocol shape,
component metadata, authored box hints and a finite list of matrix entries.
The original list's order and duplicates are preserved while compiling the
graph, so this optimization also preserves the graph's exact representation
and program ID.

## Definition 2. Sparse support

A **matrix coordinate** consists of a component ID, channel, row and source
column. An absent source column denotes the affine constant coordinate.
The **sparse support** contains one nonzero coefficient per matrix coordinate.
If several construction entries share coordinate q, their support coefficient
is Σᵢ coefficientᵢ in F₂¹²⁸. A zero sum contributes no support entry.

The construction list omits the distinguished Keccak component's fixed call
port. Its canonical fixed entries are added when preparing the support.
Native Mul256's canonical port is present in the ordinary construction list
and is validated by the graph compiler. Support entries are sorted by
component, channel, row and optional column, exactly as the existing graph
expansion path sorts them.

## Definition 3. Trusted construction path

`Verifier::from_sparse` consumes a single `SparseProgram`. It first validates
the shape, entries and canonical native ports and compiles the authoritative
graph from that original construction input. It then validates the graph
and computes its program ID. With proving enabled, it normalizes the consumed
construction entries plus the fixed Keccak entries in place, and seeds a
private, initially empty `OnceLock` in that same fresh `Verifier`.

There is no API accepting a graph and an independently supplied cache. The
cache is not a public or serialized field of `Program`, and the verifier
offers no mutable graph accessor. Normalization occurs after graph
construction; even an invalid zero entry must be rejected before it could
be removed by normalization.

`Verifier::from_rcs` lowers an RCS program through this construction path.
The existing Boolean source expansion remains available as
`Verifier::from_sparse(SparseProgram::from_rcs_bits(…))`. Without the prover
feature these constructors compile the same graph and discard the sparse
construction input before preparing the verifier.

## Definition 4. Graph-authored and verification-only paths

`Verifier::new(Program)` retains its existing behavior. Authored or
deserialized graph keys validate and compute their IDs from the graph;
their private support cache starts empty and expands from that graph if
proving later requests it.

The maintained message proof tool's proving arm uses `Verifier::from_rcs`.
Its verification-only arm keeps the graph-only construction path, avoiding
an unused prover cache. Typed DSL, XMSS and aggregate prover construction,
and native-product proof construction use the new trusted path. The
aggregate constructor retains its existing guard against unsupported
recursive Mul256 verification.

## Definition 5. Cost accounting

Both paths perform graph compilation, graph validation and program-ID
preparation. The new constructor additionally normalizes existing sparse
entries during key preparation. The graph-only constructor instead expands
the graph's support when the first proof builds its linear maps. Subsequent
proofs reuse the same existing support and map caches in both cases.

The maintained tool reports `key_prepare_ms` separately from `prove_ms`.
With tracing enabled, `Matrix graph compilation`, `Matrix graph validation
and identity`, and `Sparse support normalization` record construction costs;
`Tiled scatter and linear maps` records the proof's map preparation. A warm
proof timer therefore does not stand in for key preparation or the first
proof. Memory measurements must include both the authoritative graph and
the retained sparse support.

## Definition 6. Implementation and validation

The [verifier constructor](../src/verifier/mod.rs) owns the private cache.
The [checked graph compiler](../src/verifier/program.rs) shares its original
compilation path with `SparseProgram::compile`.
[Support normalization](../src/verifier/entries.rs) combines coefficients
in place; [fixed Keccak support](../src/verifier/keccak.rs) supplies the same
canonical call entries used by graph-support parity checks. The graph
remains the sole verification authority.

Focused parity checks compare exact support, serialized graph bytes and
program IDs against fallback graph expansion. They include mixed and native
operands, aligned boxes, ordinary and RMFE Boolean profiles, Boolean source
expansion, Keccak at zero and nonzero component IDs, optional native Mul256,
duplicate cancellation and zero entries. Deserialized keys retain the
fallback, and an invalid fixed-component zero entry rejects before
normalization.
