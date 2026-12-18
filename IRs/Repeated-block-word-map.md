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

The coefficients q are in the extension field E. Boolean chiplet bridges can
produce additive-map coefficients, including Frobenius terms; the exact
coefficient at each discrete address must be used. Evaluating a nonlinear
bridge at an arbitrary point is not a substitute for extending its Boolean
coefficient table multilinearly.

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
