# Separate secondary tiling, word matrix and primary tiling

This is the proposed executable experiment, not an implemented protocol or a formal proof project. Existing dense and direct-opening modes remain comparison baselines. It addresses the growth of the verifier's composed coefficient representation as well as prover materialization.

## Tables and public maps

Let W be the committed compact K-word table, with K = GF(2⁶⁴) and challenge field E = GF(2¹²⁸). Let X(c,v,k) be component c's source word k at visit v. Let V(c,v,r) be component c's affine matrix image row r, and D(f,p,u) chiplet family f's port p at dense record u. Use zero extension on invalid components, source words, image rows, and visits. The public maps satisfy X = T1 W, V = Mγ X + bγ, D = T2 V. Here T1 unpacks the compact primary tiling; T2 routes image rows into chiplet ports. This direction fixes the notation: packing physical words implements the inverse of T1 on its live support.

Mγ acts independently at each component/visit: V(c,v,r) = Σ_k Mγ,c[r,k] X(c,v,k) + h_c(v)bγ,c[r], where h_c(v) is the public indicator v < count_c. A constant row is not present at missing visits. Public row/column padding is zero. Any activity mask must be compiled into the map before challenges; entries cannot be silently discarded after interpolation.

Counts, both tilings, static matrix templates, tuple schemas, public boundaries, and the protocol mode are bound into the key/context before the W commitment. Full-E permutation challenges γ are sampled after W is committed. Paired K coordinate rows of Mγ are then derived deterministically; the matrix stage must use these same rows. The key binds the template, not a claimed pre-γ digest of an instantiated matrix. Tuple identity padding and public boundary products retain their existing definitions.

## Local frontier and ordinary port claims

The local Boolean reduction first binds its raw slices, then samples Φ. Its ring terminal relation is T = Σ_p,u Q_p(u)D(f,p,u), Q_p(u) = Φ(α_p eq(r,u)). Run this quadratic sumcheck alongside native FieldMul high rounds and normalization, using the [previous common-round schedule](word-chiplets-common-round-schedule.md). Φ is not passed through either tiling or the matrix.

The common scheduler emits full degree-at-most-three round polynomials. Native low record coordinates are six word-record bits; Boolean RS64's six packed coordinates are bits within a word. They remain distinct. Lift smaller data tables by zero support and preserve explicit selectors. Bind high-terminal values and continuation claims before fresh transition mixing. During the low phase, ring terminal checks and FieldMul normalization are quadratic. At the end, the verifier computes the correct Q MLE once per ring port, using its 64 Frobenius terms; it does not substitute Φ(eq(r,z)) off cube.

Bind all resulting ordinary evaluations d_j = D(f_j,p_j,r_j) before fresh batching weights λ_j. A field-normalization coefficient or Q MLE is a scalar multiplying d_j at this point. Distinct tables remain distinct even when they share a challenge point. A grand-product last-gate frontier can join when exposed; until then its authenticated paired-K terminal claims enter this same port-claim list at their own points. Repeated port indices at distinct points, such as two BigMul queries, remain separate claims.

The bounded interface is a list of `PortEvaluation { family, port, point, value }`, plus the local equations checking it. Its length q is determined by chiplet signatures and terminal-query multiplicity, not by the number of source components or public tiles.

## Stage T2: chiplet ports to one matrix-image evaluation

Let S = Σ_j λ_j d_j. Define the public coefficient table on the regular V domain by A2(y) = Σ_j λ_j Σ_u eq(r_j,u) T2((f_j,p_j,u),y), where y = (c,v,r). The claimed identity is S = Σ_y A2(y)V(y).

Run one quadratic sumcheck over y. It returns one point zV = (χ,τ,ρ) and one claimed value vV = Ṽ(zV). Check the last sumcheck value equals A2̃(zV)vV. A2̃ is evaluated from the separate public T2 plan. Aligned tiles provide products of low equality factors and fixed high selectors; all shorter-domain selectors remain present. This is not evaluation of a naively composed map at a field point.

The stage emits exactly `ImageEvaluation { component_point: χ, visit_point: τ, row_point: ρ, value: vV }`. The q input port claims do not become q times the tile count of matrix/source claims.

## Stage M: one matrix-image evaluation to one regular source evaluation

Project visits first: Xτ(c,k) = Σ_v eq(τ,v)X(c,v,k). The honest prover can compute this from the base source words in one streaming projection. Compute the known affine contribution bV = Σ_c eq(χ,c) h̃_c(τ) Σ_r eq(ρ,r)bγ,c[r].

Define B(c,k) = eq(χ,c) Σ_r eq(ρ,r)Mγ,c[r,k]. Then vV + bV = Σ_c,k B(c,k)Xτ(c,k), using characteristic two. Run a quadratic sumcheck over component and source-column coordinates only. No visit coordinate remains in this matrix sumcheck.

At its terminal point (χ′,κ), require the final value to equal B̃(χ′,κ) xX, where xX = X̃(χ′,τ,κ) is sent before further challenges. The exact public matrix query is B̃(χ′,κ) = Σ_c,r,k eq(χ,c)eq(χ′,c)eq(ρ,r)eq(κ,k)Mγ,c[r,k]. In particular it is not generally eq(χ,χ′) times a single-component matrix MLE. Store the block-diagonal matrix kernel with separate output/input component axes, or evaluate this exact factor contraction; do not divide by a possibly zero equality factor.

The stage emits exactly `SourceEvaluation { component_point: χ′, visit_point: τ, column_point: κ, value: xX }`. A sparse/v-spark-style tensor plan for B is separate from both tiling plans and contains K coefficients, including the deterministically instantiated paired-K γ rows.

## Stage T1: one regular source evaluation to one PCS point

Let A1(j) = Σ_c,v,k eq(χ′,c)eq(τ,v)eq(κ,k)T1((c,v,k),j). Prove xX = Σ_j A1(j)W(j) with one quadratic sumcheck over compact word addresses j. It returns one ordinary point zW and one claimed W̃(zW). The final check uses the separate T1 coefficient MLE A1̃(zW), and the ordinary word PCS authenticates W̃(zW), batched with its already bound OOD claim.

This candidate can use the unchanged ordinary point-opening PCS interface: it requires neither a 128-column basis per additive map nor the identity fallback. T1 still incurs a full-primary reduction pass. Keep its public coefficient factors implicit and fold K words into E only when needed; do not assume a full dense A1 array and full dense E copy of W are necessary. It remains an O(P) prover reduction, and is not automatically faster than direct opening.

## Transcript boundaries

1. Bind the protocol key/template/counts/layouts/boundaries; commit W and its OOD message. Derive γ and instantiate paired K rows.
2. Prepare native, ring, and available product frontiers in their required dependency order. Bind every local slice, RS message and phase-transition value before its checking challenges. Run common full-polynomial rounds on one parent transcript.
3. Bind ordinary port values and check local terminal equations. Sample λ only after those values are fixed.
4. Run T2 sumcheck; bind vV before M sumcheck challenges. Run M sumcheck; bind xX before T1 challenges. Run T1 sumcheck; bind the W terminal value before fresh OOD/opening batching challenges.
5. Finish the ordinary PCS and require transcript exhaustion. The staged mode is keyed/versioned separately; the verifier never retries another format.

V and X need no additional commitments in this sequential GKR-style cascade: each scalar obligation is reduced to the next layer and ultimately to the previously committed W. This does not authorize independent proof transcripts with unbound intermediate tables. Each new sumcheck/degree contributes to the pinned soundness accounting and grinding policy.

## Preprocessing, online verifier work and materialization

Write P for live primary words, I for live canonical image words, S_M for static matrix nonzeros, t1/t2 for the separate public tile counts, and q for ordinary port queries. Preprocess and validate the separate plans once per key/count instance. Store shared selector/equality factors and compressed tensor DAG nodes. Never form a T1 × matrix-edge × T2 route directory.

| Boundary | Values carried to the next layer | Transparent online verifier cost |
|---|---|---|
| Local common frontier | q ordinary port evaluations | Local rounds plus at most 64 equality terms per Boolean port; independent of source fragmentation |
| T2 | One V evaluation | Sumcheck rounds and evaluation of the T2 routing coefficient; naïve tile traversal O(q t2 log I), shared-DAG cost proportional to reachable T2 plan |
| M | One X evaluation | Sumcheck rounds and one block-diagonal matrix query; direct sparse evaluation O(S_M), shared-DAG cost proportional to reachable matrix plan |
| T1 | One W evaluation | Sumcheck rounds and one T1 routing coefficient; naïve O(t1 log P), shared-DAG cost proportional to reachable T1 plan |
| PCS | One ordinary point plus OOD | Existing PCS verification cost |

These costs are additive in separate plans. They are not an O(log N) verifier claim. The existing [matrix key evaluates a public tensor DAG](https://github.com/morgana-gpt/zoltraak/blob/7952e0ac4e8d4bbc1c7c8b88d6c90459d1c83360/src/verifier/matrices.rs#L331-L341); it is not already a succinct proof of arbitrary sparse-matrix evaluation. If a plan remains large after compression, logarithmic online verification requires an authenticated/preprocessed sparse-evaluation subprotocol for that plan. Merely calling the storage format v-spark does not supply it. Key construction and key-validation time must be reported separately from online verification, with any amortization stated.

Honest prover costs include local dense chiplet reductions, a T2 reduction over I, a source visit projection over P, a small projected matrix/source contraction, and a T1 reduction over P. A rectangular implementation that allocates C × max_count × max_rows or C × max_count × max_width can be much larger than I/P: retain ragged dyadic sparse cubes and their zero selectors. The current fused M-plus-gather generation may remain a streaming data-generation optimization, while the authentication proof has three explicit layers; it does not require materializing all matrix images as a second complete copy. No performance gain is claimed before measuring the added phase passes.

## Concrete sparse folding and first-prototype buffers

Fix the public used-image-row mask from the invocation directory before challenges. Canonical V and Mγ use that same row mask; unreferenced rows are zero by definition. This permits sparse row storage without deleting entries from an already fixed off-cube polynomial.

- **T2:** process visit bits first, then row bits, then component bits. Keep a separate live prefix for each used (component,row), with count_c words, never max_count words per component. The first prototype may gather one canonical K image copy (8I bytes) from the already generated D buffers and then release D after local frontiers have finished. Materialize A2 only on those prefixes (16I bytes). On the first bind, produce at most I/2 E data values; coefficients fold in place. Later visit rounds retain only the shortened prefixes. Once visits are bound, keep sparse local row values; bind rows before assembling the small component vector. A missing pair member is zero in every round, including all rounds after a small prefix reaches length one. Skipping those rounds without their zero selectors would be wrong. Peak temporary storage during canonical gathering includes D plus this extra 8I copy; no zero-copy claim is made for the first prototype.
- **M:** stream Xτ from the source frames, storing Σ_c width_c E values, and construct B on the same local column prefixes. At most two such projected E arrays are needed, plus an equality-weight table of at most max_count E values if not streamed. Bind column bits before component bits, so no C × max_width padded allocation is needed. This implements the quadratic coefficient-table formulation above. Its verifier evaluates B̃ by the exact two-component-axis matrix query. The alternative product-form eq(χ,c) M̃(c,ρ,k) X̃(c,τ,k) would require cubic component rounds; it is not the selected quadratic formulation.
- **T1:** retain the committed compact K words and a coefficient prefix of P E values. The first bind creates at most ceil(P/2) E word values; do not pre-expand the entire W domain into E. Continue folding live prefixes with missing partners zero. The coefficient plus first folded-word buffers are bounded by about 24P bytes, excluding the existing K witness/commitment buffers and allocator capacity. The current dense baseline instead allocates two full power-of-two-domain E tables. An implicit-factor T1 implementation can reduce this further, but is not required for the initial staged comparison.

These bounds describe the actual proposed allocations, not only the algebraic virtual domains. Sparse/dyadic folding must agree with the full zero-padded cube at non-Boolean challenges; small/ragged/empty prefix checks and retained stream controls are part of the first executable validation. Key preprocessing records I, P, Σ widths, tile counts and projected buffer capacities so large padding cannot be hidden in reported throughput.

## Current verifier audit and first implementation boundary

The current [factored verifier constructs the entire composed pullback](https://github.com/morgana-gpt/zoltraak/blob/7952e0ac4e8d4bbc1c7c8b88d6c90459d1c83360/src/word_chiplets/protocol.rs#L652-L667) and [evaluates 64 Frobenius equality terms per surviving additive source point](https://github.com/morgana-gpt/zoltraak/blob/7952e0ac4e8d4bbc1c7c8b88d6c90459d1c83360/src/word_chiplets/factored.rs#L71-L90). In a prover-enabled build that same construction also [builds 128 coordinate images](https://github.com/morgana-gpt/zoltraak/blob/7952e0ac4e8d4bbc1c7c8b88d6c90459d1c83360/src/word_chiplets/factored.rs#L172-L200), which its verifier does not use. Verifier-only builds omit that array but retain the 64-term evaluation cost. Identity fallback changes the prover basis; it does not change this verifier polynomial.

Implement the bounded native-plus-ring common frontier, then separate T2/M/T1 reducers with the above scalar interfaces and independent public plans. Begin with FieldMul/And/Add, nonunit K coefficients and affine constants; exercise unequal/ragged counts and full-E paired permutation rows. Retain existing modes. Measure whole proof and each new phase, peak memory, key preprocessing and online verification on the same homogeneous and fragmented fixtures. Expose exact plan-node/tile counts alongside timings. Add grand-product common rounds only when its final-gate frontier is available; its existing paired terminal obligations can remain authenticated through the staged transport meanwhile.
