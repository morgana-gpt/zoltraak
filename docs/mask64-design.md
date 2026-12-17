# Mask-only folding for 64-bit shifts

The local protocol has two raw word ports: an amount a and a mask m. It proves 0 ≤ a < 64 and one of two public mask conventions:

* LowPrefix: m = 2ᵃ − 1, including m = 0 at a = 0.
* LeftRetained: m = 2^(64−a) − 1, including the all-ones word at a = 0.

Only the mask is a new result word. The protocol does not commit a power-of-two word or intermediate fold states. These conventions concern shifts within a word; selecting the correct neighboring EVM limbs and handling oversized full-EVM shift amounts remain the surrounding program's obligations.

## The fold

For LowPrefix, begin with the 64 mask bits. At current width w, let h = w/2, split the current word into h-bit halves L and H, and take b to be bit log₂(w)−1 of the amount. Thus the first branch bit is amount bit 5, followed by bits 4 through 0.

For every bit position in those halves, check H = b·(L XOR H XOR ones_h). Then fold to L XOR H XOR repeat_h(b). If b = 0, the equation forces H = 0 and the fold retains L. If b = 1, it forces L = ones_h and the fold retains H. Repeating down to width 1 and requiring that final bit to be zero proves exactly the prefix mask for a.

The six levels have 32, 16, 8, 4, 2 and 1 products: 63 in total. Their equations occupy bits 0 through 62 of one packed AND relation. The remaining bit checks the terminal linear zero. Every transformed operand bit is GF(2)-affine in the original amount and mask bits.

For LeftRetained, apply the same checker to NOT(reverse_bits(m)). Reversing a low-(64−a) mask and complementing it gives the low-a mask, including both boundary cases. This changes only the public affine transformation and the mode-bound header.

## Proof and raw-word binding

The protocol reuses the word AND arithmetic front end: RS64 packs the 64 residual bit positions, and a cubic sumcheck reduces the invocation coordinates. There is no GKR circuit or committed intermediate fold data.

Before ring switching, the prover sends 64 raw slice claims for each original port. The verifier enforces the amount's six-bit range and reconstructs all three transformed slice vectors from those 128 raw claims. It checks their interpolation inner products against the arithmetic terminal values. No shifted, complemented or parity-folded bit claim is passed to the universal K-linear matrix as if it were a raw word.

Every affine constant is multiplied by the public live-prefix selector Σ_(u<count) eq(r,u). A constant-one bit applies to live invocations, while absent padded invocations contribute zero. This matters both for the fold's ones_h constants and for LeftRetained's initial complement.

Only after all raw claims are fixed are the two port scales and ring-switch map sampled. The returned word weights are Φ(α_amount eq(r,u)) and Φ(α_mask eq(r,u)), with the scales inside Φ. The public word transport and commitment must authenticate the sum of these two functionals. The six-bit range check is an additional random-point linear check; its degree contribution must be included separately from the RS64 product-polynomial bound.

## Deriving the power without a witness word

Let K = GF(2)[X]/(X⁶⁴ + X⁴ + X³ + X + 1), in the polynomial bit basis. XOR is addition in K. For a proved low-prefix mask m = 1 + X + ⋯ + X^(a−1), the geometric identity gives p = 1 + (X+1)m = Xᵃ. This is an affine K-linear view of the committed mask, using constant 1 and coefficient X+1 = 0x03.

For LeftRetained, the same affine expression gives p′ = X^(64−a). At a = 0 it is X⁶⁴ = 0x1b, not zero and not 1. This avoids a separately committed inverse-power witness and handles the zero-shift case uniformly.

The following lowerings use the proved mask and these field-affine views. Every multiplication by 0x1b below is a multiplication by a fixed coefficient in K, not an integer multiplication by 27.

* Right shift: And64(v, NOT(m), c), followed by FieldMul64(p, r, c).
* Left shift: use LeftRetained, And64(v, m, c), then FieldMul64(p′, r, 0x1b·c).
* Right funnel from neighboring words low and high: l = low AND NOT(m), h = high AND m, then FieldMul64(p, r, l + 0x1b·h).

The field multipliers are nonzero, so these equations fix r uniquely. Their actual word results are the ordinary truncated shifts and funnel, since the retained bit ranges prevent unintended polynomial reduction before the X⁶⁴ correction. The amount-zero cases follow directly: p = 1 for LowPrefix and p′ = 0x1b for LeftRetained.

The mask itself contributes two external image words, or 16 bytes per invocation; if the amount already exists, its new committed result costs 8 bytes per invocation. Conjunction results c, l and h are still word results that must be committed when the surrounding lowering uses them across chiplets. The affine powers p and p′ need no additional committed word. These are representation counts, not a measured performance comparison against a local Boolean shift circuit.

## Current validation boundary

Local actual-transcript controls accept 136 cases covering both modes and all 64 amounts, plus ragged batches. They reject 324 wrong-mask, public-mode, count, amount-range and trailing-data cases. An independent native field check verifies 3,200 geometric-power, shift and funnel identities, including amount 0 and amount 63.

Those controls exercise the local reduction and exact word-functional closure. Complete protocol acceptance additionally requires the shared-transcript word transport and commitment opening. A comparison with the local Boolean variable-shift baseline remains pending; no efficiency claim is made here.
