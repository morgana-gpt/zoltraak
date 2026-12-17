# Packed Boolean first-message mathematical review

Recommendation: **the proposed identity is correct and suitable for a separate
candidate, under the conditions below**. This is a source/algebra review only.
No implementation, executable checks, build, verifier or proof was run.

The reviewed published source is
`48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a`; its `cubic.rs` bytes equal the
current checkout at review time (SHA-256
`1a6efe274f788b29c8c6745ca1b2e894687dc6ac493cb09ebbf6376359bdcc55`).

## Identity, without a valid-row assumption

Work in the characteristic-two field used by the current implementation. For
one adjacent pair let a₀,a₁,b₀,b₁,c₀,c₁ be arbitrary bits, α,β arbitrary field
weights, and define e₀ = a₀b₀ + c₀, e₁ = a₁b₁ + c₁ and
d = (a₀+a₁)(b₀+b₁). The three quantities e₀,e₁,d remain bits.

Set A(X) = a₀+(a₀+a₁)X, and likewise B(X), C(X). Direct expansion gives
A(X)B(X)+C(X) = e₀+(e₀+e₁+d)X+dX². Multiplying by
W(X) = α+(α+β)X gives exactly:

- h₀ = αe₀.
- h₁ = βe₀ + αe₁ + αd.
- h₂ = (α+β)(e₀+e₁) + βd.
- h₃ = (α+β)d.

These are the coefficients of the polynomial used by
[local_round_part](https://github.com/morgana-gpt/zoltraak/blob/48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a/src/verifier/prover/cubic.rs#L383-L398)
when κ=1. The algebraic equality even holds for arbitrary field-valued a,b,c;
the packed-bit projection representation additionally requires their original
values, and therefore e₀,e₁,d, to be bits. Never assume e₀=e₁=0 merely because
the caller normally supplies valid rows. All residual planes must be computed.

## Exact six projections and row-tail placement

For a row of logical length L, let m = ceil(L/2). Zero-extend ABC beyond L.
For each weight w, let uᵢ = w.axes[0][i], interpreting a missing coordinate as
zero, and let t = tail(w,row.index). Define the pair-indexed projections:

P_even(v) = Σ from j=0 to m−1 of u₂ⱼ vⱼ.

P_odd(v) = Σ from j=0 to m−1 of u₂ⱼ₊₁ vⱼ.

With E₀=P_even(e₀), O₀=P_odd(e₀), E₁=P_even(e₁), O₁=P_odd(e₁),
D_even=P_even(d), D_odd=P_odd(d), the row/weight contribution is:

- H₀ = t E₀.
- H₁ = t (O₀ + E₁ + D_even).
- H₂ = t (E₀ + O₀ + E₁ + O₁ + D_odd).
- H₃ = t (D_even + D_odd).

Sum these four-vectors over all rows and weights. The current
[weight assembly and tail](https://github.com/morgana-gpt/zoltraak/blob/48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a/src/verifier/prover/cubic.rs#L112-L119)
are linear in each weight, so moving the row-tail multiplication after the six
projections is exact. This supports arbitrary scales, arbitrary coordinate
values, multiple weights, zero weights and cancellation among weights. No
equality-table-specific identity is required. Different weights can have
different tails: scale each weight's projected four-vector separately, or first
form the exact effective coordinate weights. A single common tail cannot be
factored across unequal tails.

“Multiply the row tail once” means once **per resulting coefficient per
row/weight**, typically four scalar field multiplications, rather than once
per pair. It does not by itself mean one scalar multiplication total.

## State and layout requirements

The specialization applies only with BooleanRows present, axis0,
challenges.empty(), lookup=[0,1] and κ=1. The
[constructor](https://github.com/morgana-gpt/zoltraak/blob/48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a/src/verifier/prover/cubic.rs#L99-L110)
establishes these conditions. Actual
[ordinary capture](https://github.com/morgana-gpt/zoltraak/blob/48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a/src/verifier/prover/layer.rs#L76-L110)
preserves original instance order; the first sumcheck pairing is instances
2j and2j+1, not neighboring components or neighboring matrix rows. The
[Ordinary/RMFE selection](https://github.com/morgana-gpt/zoltraak/blob/48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a/src/verifier/prover/layer.rs#L529-L559)
keeps the RMFE construction separate. Native and already-folded ABC values
must retain their existing paths.

The first-message routine must remain read-only. Do not replace the stored A/B/C
vectors with residual/difference planes. After the existing first bind r,
each pair has A′ = a₀+r(a₀+a₁), and likewise B′,C′; an odd missing sibling
therefore gives (1+r)a₀. Existing
[Boolean lookup binding](https://github.com/morgana-gpt/zoltraak/blob/48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a/src/verifier/prover/cubic.rs#L23-L46)
and [weight folding](https://github.com/morgana-gpt/zoltraak/blob/48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a/src/verifier/prover/cubic.rs#L239-L245)
must run unchanged, including the separate
[axis-weight fold](https://github.com/morgana-gpt/zoltraak/blob/48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a/src/verifier/prover/cubic.rs#L282-L284).
After any bound challenge, the evaluated operands are generally field-valued;
the empty-challenge guard must stop this bit-only path from being reused.

## Padding, missing data and affine constants

- A missing operand vector or missing packed word is zero. Ignore all physical
  bits beyond logical length L, even if the final word or extra words are dirty.
  This must reproduce [BooleanRows.value](https://github.com/morgana-gpt/zoltraak/blob/48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a/src/verifier/prover/cubic.rs#L23-L38).
- Mask A/B/C to their live length **before** computing residual/difference
  planes. Handle a full64-bit word without a shift-by64. A row of length0
  has no pairs and contributes zero.
- For odd L, retain the last pair. Its missing odd ABC is zero, so e₁=0 and
  d=a₀b₀. **Do not zero its odd weight β merely because its source sibling is
  absent.** The current buffer is rounded to even and still receives that
  coordinate from the weight axis. The off-cube h₂/h₃ terms depend on it.
- Missing weight coordinates are zero, matching the current zip semantics.
  Ignore coordinates beyond the rounded pair extent; ABC is zero there.
- Pairs do not cross64-bit word boundaries because the pairing starts at
  instance0 and the word width is even. The final pair mask uses ceil(L/2),
  rather than dropping an odd final instance.
- Boolean affine constants are already included in captured A/B/C, as seen in
  [Boolean map evaluation](https://github.com/morgana-gpt/zoltraak/blob/48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a/src/verifier/prover/tables.rs#L161-L171).
  There is no extra constant plane to omit or add. Missing rows/columns remain
  their existing zero extensions; an all-ones constant column is live only
  through L.

The most material layout risk is confusing **source liveness** with **weight
support** at an odd last pair. The former zeroes ABC; it does not zero β.

## Equivalence statement and recommendation

For every valid layout of arbitrary original Boolean ABC vectors and arbitrary
weights in the initial state above, the six-projection formula equals all four
coefficients of Cubic.message. If it does not modify state, then every first
bind produces the same state as before. Consequently all later messages and
terminal values are unchanged for every challenge sequence. The degree stays
at most3 and no protocol, matrix, statement or EVM semantics changes.

No mathematical soundness gap was found under those conditions. Proceed with a
separate representation candidate, retaining the existing general fallback.
Its acceptance criterion should be exact coefficient/state/proof-byte parity,
including arbitrary invalid Boolean residuals, dirty tails, missing operands,
odd lengths and multiple weights. This review supplies no executable evidence
or speedup claim.
