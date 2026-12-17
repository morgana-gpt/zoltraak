# Skipping inactive source folds without changing the proof

## Definition 1. Source and matrix polynomials

For component c, let F_c(X) be its committed-source multilinear polynomial
projected at the instance challenge, including the affine source coordinate.
Let M_c(X) be its operand-weighted fixed-matrix polynomial, including the
initial component interpolation weight. The source sumcheck proves the
polynomial sum Σ_c M_c(X)F_c(X).

For authenticated visit count n_c = 0, every projected source coordinate is
zero. Its affine coordinate is the empty sum of instance equality weights,
which is also zero. Therefore F_c is identically zero, including away from
the Boolean cube.

## Source-fold identity

Omitting every component with n_c = 0 preserves the entire source-round
polynomial. It preserves each round message and hence every subsequent
Fiat–Shamir challenge. The implementation skips their source projections,
dense matrix construction and source-axis folding; active components retain
the original computation.

## Component-fold identity

At the final source challenge u, the component-axis proof multiplies the
multilinear extensions of the two complete vectors (M_c(u))_c and (F_c(u))_c.
Although inactive F entries are zero, the inactive M entries are generally
nonzero. At a non-Boolean component challenge, interpolation has cross terms
between different components. Discarding inactive M values would change this
second polynomial.

The implementation reconstructs every inactive M_c(u) from the authoritative
matrix graph before entering the unchanged component-axis product. Local graph
roots are evaluated together in the same three groups as fresh verification:
native rows, Boolean rows and tuple slots. Channel scales, tuple word weights,
slot zero-padding and the initial component equality weight are all retained.
The full M and F vectors then agree exactly with the original algorithm.

Thus all remaining messages, challenges and committed-source openings are
unchanged. The program identity and accepted relation are unchanged. This
is an arithmetic scheduling identity, not a new assumption about inactive
matrices or a witness-controlled choice of which constraints to enforce.

## Validation and measurements

The existing independent sparse-entry oracle checks selected component values
at non-Boolean source and row challenges, including affine constants, native
coefficients, Boolean channels, duplicate cancellation and slot padding.
Both complete admitted-message proofs pass against the frozen 897-ID
hash-layout snapshot. Each proof is byte-for-byte identical to its baseline,
as are the key ID, statement, header and metadata. They have the same source
frames, public claims, native Keccak calls, profile and thread settings.

| Measured stage | Success baseline → selected folds | Revert baseline → selected folds |
| --- | ---: | ---: |
| Universal contraction | 9.616 → 1.421 s | 9.621 → 1.372 s |
| Cold prove | 21.155 → 12.947 s | 21.104 → 12.863 s |
| Verify | 0.212 → 0.212 s | 0.204 → 0.205 s |
| Proof bytes | 114,529 → 114,529 | 106,609 → 106,609 |
| Peak resident memory | 2,732,444 → 2,652,852 KiB | 2,728,224 → 2,651,692 KiB |

These are one serial proof per case with tracing enabled. Parameters are
protocol fourteen, ordinary Boolean profile, inverse-rate log one, 24 backend
threads, 48 Rayon threads and generic x86_64 release settings. A previously
started focused Lean export finished during the first run. The exact algebra
and byte comparisons establish correctness; these two timing samples do not
establish a general gas-throughput rate.

Cold sparse-support expansion remains about 7.45 seconds in the prove timer.
Graph/key preparation remains about 18.7 seconds separately, and source
compilation about 4.95 seconds. This change specifically removes inactive
source work; the separate sparse-support cache change addresses the remaining
cold reconstruction. [Measurement data](Prover-inactive-components.json)
records phase times and proof hashes.

