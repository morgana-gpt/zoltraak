# Shared prefixes in the fused coefficient evaluator

This verifier change adds no hint, sumcheck, commitment, protocol mode or trusted assumption. Staged transport remains a separate experiment.

## Coefficient polynomial

An additive term contributes Σₖ aₖ eq(p^(2ᵏ),z), where eq(p,z) = ∏ᵢ (1 + pᵢ + zᵢ). Frobenius applies to p, not z. An ordinary point term has only a₀ nonzero.

## Prefix classes

Split p after its last coordinate outside {0,1}, giving p = (r,b) with Boolean suffix b. Group terms with the same prefix r and length. This remains valid when some challenges equal zero or one.

## Exact evaluation identity

Boolean suffixes are fixed by Frobenius. Thus eq(p^(2ᵏ),z) = eq(r^(2ᵏ),z_prefix) eq(b,z_suffix). For group g define A_g,k = Σ_t∈g a_t,k eq(b_t,z_suffix). Its exact contribution is Σₖ A_g,k eq(r_g^(2ᵏ),z_prefix). The factors use disjoint query coordinates, so this holds off the Boolean cube. A is recomputed at each query; no prover-supplied value is trusted.

For m terms of width n and g prefixes, work changes from up to O(64mn) to O(64m + mn + 64gn). Descriptor and public-plan traversal remain. This is not a logarithmic-verifier claim, and does not justify merging PCS projection kernels over a still-variable witness address.

## Descriptor construction

The verifier constructor also skips the 128 coordinate images needed only by the prover. It keeps exactly the same 64 Frobenius coefficients and affine constant. The stored array still exists in prover-enabled builds; its allocation is not claimed to disappear.

## Validation

Validation: 729 mathematical/full-authentication checks and 22 forgery controls pass; six retained factored proofs plus one legacy proof remain byte-identical. These are executable checks, not a completed Lean theorem. The measured candidate combines both implementation changes, without isolating their individual timings.

The [implementation](https://github.com/morgana-gpt/zoltraak/blob/4b1055d03192987285296d0a73b0f3eff8b86a63/src/word_chiplets/factored.rs#L71-L142) shares the prefixes. The verifier-only feature build also passes. The [raw verification comparison](../benchmarks/word-chiplets/results/2026-12-18-fused-coefficients/README.md) measures identical fixed proofs with one warmup and three repetitions; online descriptor work and cleanup are included, while key preparation and proving are excluded.
