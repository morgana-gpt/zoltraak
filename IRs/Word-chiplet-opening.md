# Opening chiplet claims against the word commitment

This document specifies the transport between the committed word vector and chiplet claims. It sits below the [Word DSL](Word-DSL.md): it does not define EVM transitions or introduce another execution component. The implementation offers a dense closing reduction, a direct factored reduction and an experimental staged reduction. Each authenticates the two public tilings and the affine matrix against the original commitment. The latter two modes are explicit key choices before commitment.

## Definition 1. Committed vector and image vector

Let K = GF(2⁶⁴) be the word field and E = GF(2¹²⁸) its challenge extension. The committed vector W has 2ⁿ entries in K, including public padding positions. A component visit contributes its physical component-frame words to W.

The first public tiling T₁ places the component-frame columns. The public K-linear matrix M computes chiplet port expressions; b supplies their affine constants. The second public tiling T₂ gathers these expressions by chiplet and port. Thus the chiplet image vector is D = T₂(M(T₁W) + b). Layouts include their live ranges and padding rules. The prover cannot choose a new layout after seeing a challenge.

M can include challenge-dependent permutation coefficients at the prescribed transcript stage. An E-valued permutation coefficient is represented by its paired K rows. It is not truncated to one K coefficient.

## Definition 2. Image claim and coefficient vector

An image claim is a scalar equation t = Σⱼ λⱼDⱼ in E. Its coefficient vector λ is public or derived from preceding reductions in the same transcript. Some terms are ordinary multilinear evaluations. Ring-switching also produces additive transforms of Boolean equality weights; these must retain their transforms during transport.

For p ∈ Eᵐ and x ∈ {0,1}ᵐ, define eq(p,x) = ∏ᵢ ((1 + pᵢ)(1 + xᵢ) + pᵢxᵢ). Addition here is field addition. A transformed image weight has the form βΦ(α eq(p,x)), where Φ is a fixed additive map E → E. Its coefficients, α, β and p have been fixed by the preceding protocol when this claim is transported.

## Definition 3. Pullback to committed words

The pulled-back coefficient vector is q = T₁ᵗMᵗT₂ᵗλ. The affine contribution is d = ⟨λ,T₂b⟩. The image claim is therefore exactly ⟨q,W⟩ = t + d. Characteristic two makes subtraction and addition identical.

This identity accounts for both tilings and the matrix. It does not turn the original image claim into an ordinary point evaluation of W. The dense closing implementation materializes q, proves its inner product with W by a preliminary full-stack sumcheck, then invokes the commitment opening.

## Definition 4. Factored source term

A public image tile preserves a prefix of f visit coordinates and fixes the remaining image-address coordinates. Write h = eq(p_high,image_address_high). Suppose its selected matrix row contains the source term c·W_source, with c ∈ K. For a transformed image claim, its weight on a source visit x is βcΦ(αh eq(p_low,x)). The matrix coefficient c remains outside Φ: an additive map need not be K-linear.

Define Ψ(v) = βcΦ(αhv). Extend p_low with the fixed source-address bits, giving a full n-coordinate source point s. The tile contributes q_x = Ψ(eq(s,x)) on the committed domain. Fixed source-address factors make this weight zero outside the source tile because Ψ(0) = 0. Public row constants contribute βΦ(αh)·b_row separately to d. Ordinary point terms use the same construction without Φ.

Terms with the same full source point can combine their additive maps. Terms with different fixed source selectors cannot simply be identified. The [implementation](https://github.com/morgana-gpt/zoltraak/blob/ca7f61532c73a9b829cf632693a5244de7cb42f1/src/word_chiplets/factored.rs#L101-L233) performs this pullback without materializing q.

## Definition 5. Transparent coefficient polynomial

The implementation represents Ψ(v) as Σᵢ₌₀⁶³ aᵢv^(2ⁱ). This covers the map class produced by its ring-switching interface. On Boolean x, Ψ(eq(s,x)) = Σᵢ aᵢeq(s^(2ⁱ),x), where the Frobenius power is applied coordinatewise to s.

Consequently the multilinear extension of this coefficient vector at an arbitrary verifier point z is q̂(z) = Σᵢ aᵢeq(s^(2ⁱ),z). It is generally different from Ψ(eq(s,z)): the latter expression would also raise z to Frobenius powers and is not the required multilinear extension. The [verifier evaluator](https://github.com/morgana-gpt/zoltraak/blob/ca7f61532c73a9b829cf632693a5244de7cb42f1/src/word_chiplets/factored.rs#L71-L92) uses the former expression.

## Definition 6. Direct factored opening

The factored PCS entry point accepts this transparent coefficient functional and its aggregate target. It also accepts the existing out-of-domain claim for W. The commitment, functional, target and out-of-domain claim are fixed before a fresh batching challenge λ₀. It opens ⟨q + λ₀eq(p_ood,·),W⟩ = t + d + λ₀v_ood using the existing WHIR lane-projection machinery. The verifier evaluates the same combined transparent polynomial.

The [PCS entry point](https://github.com/morgana-gpt/leanVM/blob/4b8eac759ef6cdeffdffb17e15ec5c5a4406bc32/crates/experimental_prover/pcs/src/stack_open.rs#L175-L242) bypasses the preliminary dense closing sumcheck. Ring-switching and the two tilings have already determined q; none is omitted. This interface does not implement the separately planned common-round scheduler for native chiplet, ring-switching and product-tree sumchecks.

## Definition 7. Identity basis for fragmented coefficients

Sparse factorization can create too many PCS basis columns when source tiles have different supported lane weights. The alternative identity basis retains the same q and target. Split the committed address into a high lane index ℓ and m low within-lane coordinates x. For each within-lane address j, use Kⱼ(x) = 1 if x = j and zero otherwise. Set A(ℓ,j) = q_(ℓ,j). Its witness projection is simply P(ℓ,j) = W_(ℓ,j), so Σℓ,ⱼ A(ℓ,j)P(ℓ,j) = ⟨q,W⟩. The existing out-of-domain claim remains one additional factored column.

This initial A matrix has 2ᵐ + 1 columns, independent of the number of source fragments, and 2ⁿ + 2^(n−m) E elements. The [PCS construction](https://github.com/morgana-gpt/leanVM/blob/e1fb7dc2f668d6dd0fb61b26a77d9f5a0216d392/crates/experimental_prover/pcs/src/stack_open/basis.rs#L642-L684) uses direct coordinate projection and matching lift. It materializes the exact pulled-back coefficients but still bypasses the preliminary full-stack sumcheck. It does not pass an untransported image claim to WHIR.

Selection compares public factor geometry with the identity allocation bound. It changes an internal representation of the same functional, not the verifier's coefficient polynomial, target or challenge order. Few large sources retain their smaller sparse basis. Seven retained complete proof streams remain byte-identical; the [identity-basis evidence](../benchmarks/word-chiplets/results/2026-12-18-identity-basis/README.md) records the checks and timing limits.

## Definition 8. Separate staged transport

The staged reduction first finishes the existing local chiplet protocols. An additional quadratic sumcheck turns their additive word functionals into a bounded collection of ordinary port evaluations. It then authenticates three public maps separately: T₂ reduces to one matrix-image evaluation, M reduces to one component-source evaluation, and T₁ reduces to one ordinary committed-word evaluation. The last evaluation and the initial out-of-domain claim use the existing PCS. Intermediate tables need no independent commitments: the sequential transcript reduces every obligation to the already committed W.

The [staged transport plan](../docs/word-chiplets-staged-transport-plan.md) defines the coefficient identities, affine masks and scalar handoffs. Its proposed common-round scheduler is still unimplemented; the current experiment pays for the additional frontier pass after the local protocols. No claim is passed directly to the PCS while skipping the intervening maps.

The [implicit T₁/T₂ kernels](../docs/word-chiplets-staged-kernel-plan.md) avoid full coefficient tables, read image data through segment views and bind packed K words before materializing half-sized E values. They preserve the staged proof stream. The [matched measurement](../benchmarks/word-chiplets/results/2026-12-18-implicit-tiles-comparison/README.md) reports a 743 to 566 ms reduction for 1,048,576 additions, with the extra frontier still about 227 ms. This remains slower than the separately measured old-RS64/direct-opening baselines. The whole-process memory peak does not improve. The subsequent [packed-frontier comparison](../benchmarks/word-chiplets/results/2026-12-18-packed-frontier-comparison/README.md) removes another expansion and reports 562 to 456 ms against its exact implicit-T₁/T₂ reference, with unchanged proof bytes and verifier time. Those stages still do not reach the old-RS64/direct prover baseline.

The staged verifier evaluates each separate public plan. A bounded scalar handoff does not imply logarithmic verification in the matrix or tile-description size.

## Current costs and limits

The default dense closing mode and opt-in direct closing mode are keyed choices before commitment. Within direct mode, sparse factorization avoids the full-stack coefficient table; the identity basis caps fragmentation at linear space while retaining that table. Both bypass the preliminary dense closing sumcheck. The current implementation still prepares the factored descriptor before selecting its basis, so the identity path retains that preparation cost.

The [earlier distribution measurements](../benchmarks/word-chiplets/results/2026-12-18-factored-distribution/README.md) include the unfavorable pre-optimization results. Sharing complete lane weights and then adding the identity basis substantially reduces those regressions, but the retained identity diagnostics still trail the dense baseline on fragmented workloads. Direct mode remains opt-in. These are executable checks and measurements of an experimental protocol. They do not establish a completed Lean soundness theorem or complete EVM execution.

The direct verifier now shares Boolean-suffix equality factors among source points with a common challenge prefix and skips unused prover-only coordinate images. The [exact identity](../docs/word-chiplets-fused-coefficients.md) holds off the Boolean cube and is computed entirely by the verifier. It adds no hint or proof bytes. The [warmed comparison](../benchmarks/word-chiplets/results/2026-12-18-fused-coefficients/README.md) verifies the same retained proofs; it does not measure proving-time gains or establish logarithmic public-plan traversal.

The direct prover also defers its 128-coordinate map images until public basis selection. Identity selection never consumes them; sparse selection reconstructs the complete descriptor. The [construction](../docs/word-chiplets-lazy-projections.md) and [matched comparison](../benchmarks/word-chiplets/results/2026-12-18-lazy-projections/README.md) record modest fragmented-case gains and unchanged proof bytes. The [native frontier bypass design](../docs/word-chiplets-native-frontier-bypass.md) is implemented as a separate keyed opt-in mode: whole ordinary claims join T₂ directly, and a claim with any additive term goes entirely through the frontier. Its [complete-proof controls](../benchmarks/word-chiplets/results/2026-12-18-native-bypass-checks/README.md) pass, including preservation of previous formats. Matched performance results are still pending.
