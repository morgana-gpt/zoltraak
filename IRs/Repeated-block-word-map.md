# Repeated word matrices without transport tilings

This experimental backend links the existing word chiplets directly to a
committed array of component frames. A component frame is the fixed list of
64-bit words for one invocation of a DSL component. A chiplet is a batch
protocol for a fixed operation, such as field multiplication or integer
addition. Its ports are the arrays of operands and auxiliary values checked by
that protocol.

The experiment changes the public linear map between these two arrays. It
does not change the component DSL or replace the chiplet relations. Verifier
time is deliberately allowed to grow with the number of component invocations.
The public map description must remain compact.

## Committed component frames

Let component i have frame width wᵢ and public invocation count nᵢ. Set
s₀ = 0 and sᵢ₊₁ = sᵢ + nᵢwᵢ. The committed array W uses the address

    address(i, t, b) = sᵢ + t wᵢ + b,

where 0 ≤ t < nᵢ and 0 ≤ b < wᵢ. Thus frames are stored consecutively in
component order, without a dyadic decomposition or a transpose across visits.
Its live length is exactly Σᵢ nᵢwᵢ.

The existing dyadic primary layout also has this live length. This proposal
changes the ordering and removes its layout machinery; it does not claim a
reduction in the number of committed live words. The commitment scheme can
still pad its complete array to its required domain size.

## One repeated affine block

A public block contains a source offset s, destination offset d, repetition
count n, source stride u, destination visit stride v, destination row stride h,
and a sparse affine matrix (M, b). For each repetition t and output row a it
contributes

    D[d + t v + a h] += b[a] + Σⱼ M[a,j] W[s + t u + j].

The matrix and its constants are stored once. Repetition counts and offsets
are integers, not field elements. Addition in this equation is addition in
K = GF(2⁶⁴), so combining contributions uses XOR. Multiplication by a matrix
coefficient is field multiplication, not multiplication of unsigned integers.

A component-to-chiplet block normally has u equal to its component's frame
width. Its output rows select the chiplet ports. For port-major arrays,
v = 1 and h is the padded number of invocations of that chiplet. The destination
offset selects the invocation chunk for one particular chiplet call in that
component. A component can contain several calls to the same chiplet. These
strides permit arbitrary unaligned offsets without a dyadic tile list.

The reusable matrix implementation also supports E-valued coefficients. This
transport supplies K-valued words to the chiplet ports; it uses the explicit
pair of K-valued rows when representing an E-valued compressed tuple.

The complete affine map is D = A W + b, obtained by adding all its blocks.
The generic matrix algebra can add overlapping contributions. The program
planner must derive the intended chiplet port coverage from the fixed source
program, rather than accept a prover-supplied choice of wiring.

Chiplet padding remains local to each chiplet. Constant terms apply only to
the n live repetitions of their blocks; they must not populate padding slots.

## Binding chiplet claims to the commitment

Each existing chiplet protocol first fixes a terminal claim about its port
arrays. Independent batching challenges are sampled after these claims are
fixed. Write the resulting combined claim as

    T = Σₖ q[k] D[k].

The coefficients q are in E = GF(2¹²⁸), the challenge field containing K.
A Boolean chiplet bridge uses a map Phi: E → E that is linear over GF(2),
sampled after its Boolean slice claims have been fixed. In particular,
Phi(x + y) = Phi(x) + Phi(y); Phi need not be linear over K. Its address
weights can have the form Phi(α eq(r,t)). Such bridges can produce
additive-map coefficients, including Frobenius terms; the exact
coefficient at each discrete address must be used. Applying Phi to an equality
evaluation at an arbitrary field point is not a substitute for extending its
Boolean-address coefficient table multilinearly.

The repeated map gives the equivalent linear-opening obligation

    T + Σₖ q[k] b[k] = Σⱼ (Σₖ q[k] A[k,j]) W[j].

This is a functional opening of the same committed W. The prototype reuses
the existing word opening protocol and chiplet checks. It does not commit an
additional image table or add a separate proof for either transport tiling.
Keccak input, hidden midpoint and output obligations all remain present.

Permutation compression is sampled at its existing point in the transcript.
Its full E-valued coefficients must be retained, either directly or through
the established exact pair of K-valued rows. Truncating a challenge to K is
not an admissible implementation of the map.

## Temporary verifier cost

The initial verifier enumerates repetitions and sparse matrix entries to
evaluate the exact public functional required by the word opening. An
alternative equivalent interface evaluates the matrix's multilinear extension
at the verifier's row and column challenges. Neither interface requires
trace-sized hints in the proof.

Enumeration can cost proportionally to the expanded map, with additional
address-equality work. The stored description remains proportional to the
base matrices and block count. This experiment makes no claim of succinct
verifier time. A future carry-based evaluator or an additional evaluation
argument can change this cost without changing D = A W + b.

## Admission and comparison criteria

All offsets, strides, matrix dimensions and public counts are checked with
overflow-safe integer arithmetic. Every live source and destination address
must fit its declared domain. The key binds the source program, counts,
layout convention and protocol mode before the witness commitment. The old
tiling modes remain separately keyed comparison backends.

The integration gate must cover arbitrary shifts and non-power-of-two widths,
nonunit field coefficients, affine constants, zero-visit components, partial
chiplet batches, full extension-field permutation compression and Boolean
bridge coefficients. It must reject wrong arithmetic, missing resource
interactions, changed public outputs and proofs under the wrong layout key.

Matched measurements must use identical source programs, frames and public
boundaries. Record packing, matrix application, chiplet proofs, adjoint and
commitment opening separately; report verifier evaluation separately from
prover time. Keep witness generation and key preparation visible. Include
few-large, many-small and skewed component visit distributions, followed by
the connected EVM workload. These measurements decide whether removing the
transport tilings improves the prover; verifier succinctness is outside this
prototype's acceptance criterion.

## Status

The isolated `experimental-repeated-block-chiplets` task branch has a complete
prototype. The generic map passed native/portable algebra checks, and the
backend passed 28 complete valid proof cases, 14 actual false-proof rejections
and its layout/key/malformed controls. A verifier-only build also passed.

The first [matched arithmetic and connected EVM comparison](../benchmarks/word-chiplets/results/2026-12-18-repeated-block-comparison/README.md)
shows a prover regression against the best existing backend in every measured
workload. The repeated layout is functional; its first implementation still
performs expensive generic matrix loops, dense terminal-weight preparation
and dense opening work. The comparison records those costs separately. Fast
verifier evaluation remains outside this prototype's scope.

A checked [map-loop follow-up](../benchmarks/word-chiplets/results/2026-12-18-repeated-map-loop-comparison/README.md)
retains every measured proof stream while specializing row routing and trivial
field coefficients. The two remeasured arithmetic workloads remain slower than
their controls; dense coefficient preparation and opening remain next targets.
The EVM timings above refer to the initial runtime, before this follow-up.

## Direct coefficient preparation

The checked direct path prepares the adjoint from existing terminal
functionals directly. It preserves their complete target T, the existing
challenges and the same final source coefficient vector. Only structurally
zero affine rows may be omitted: their constant is zero and their term list
is empty. A row that happens to evaluate to zero on a witness is not such a
row. A nonzero constant-only row still contributes to the affine correction.

For additive endpoints with the same point, Phi map and live invocation
interval, write qₐ(t) = β Phi(αₐ e(t)), where e(t) is their shared address
equality weight. Then source column j receives Σₐ M[a,j] qₐ(t). When the
relevant coefficients are one, additivity gives

    Σₐ qₐ(t) = β Phi((Σₐ αₐ) e(t)).

A common K coefficient can remain outside this expression. General K
coefficients cannot be moved inside Phi. Different points, maps or invocation
intervals also require separate handling. A bounded implementation can group
only the exact common cases and keep the existing row-stream computation as
its fallback.

For a constant-only row, its live-range contribution can use
Σₜ Phi(α e(t)) = Phi(α Σₜ e(t)), with its K constant outside Phi. The interval
sum must retain every high-coordinate selector for the live range. These
identities permit removing dense image-weight arrays and their native copy;
the source coefficient array and existing opening costs remain. The
[implemented row-stream path and paired measurements](../benchmarks/word-chiplets/results/2026-12-18-functional-adjoint-comparison/README.md)
omit weight generation for zero rows, fold constant-only rows into the affine
correction, and stream the other rows using bounded scratch. They reduce two measured complete-prover medians by 17.1% and 22.2%
against the prior repeated-map implementation. Those results precede the
[compatible ADD column-grouping follow-up](../benchmarks/word-chiplets/results/2026-12-18-column-grouping-comparison/README.md).
That implementation combines unit-column input scales only under the same
complete point, map and outer batch, and selects grouping only when fewer
weight functions result. Its public planning budget otherwise falls back to
the existing row stream. All four paired medians are lower by 1.3–6.0%, with
three overlapping sample ranges and identical proof streams. Scratch and the
primary output allocation remain unchanged. No closing protocol changed.
