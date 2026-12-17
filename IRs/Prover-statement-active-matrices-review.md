# Statement-derived active source-check matrices (review proposal)

Status: read-only design for review. No implementation, protocol/parameter change, or proof run. This is a new execution-IOP variant, not permission to omit inactive matrix values under the current verifier.

An independent read-only review checked the conditional algebraic equivalence and degree argument against the current source/affine convention. It did not establish a complete new IOP soundness proof or approve an unimplemented deferred-mask/aggregation format. The binding requirements and recursive-accumulator limits below remain part of the design review.

## Definitions and exact claim

Fix the physical component index set C (the same indices as the validated count vector and matrix directory), padded to a Boolean cube. Let n_c be its bounded integer visit count and a_c = 1 exactly when n_c > 0; padded indices have a_c = 0. These are physical components, not opcode bytes or witness-dependent logical call labels.

At fixed existing channel/row operand weights, write M_c(x) for the fixed key's contracted source matrix. Let F_c(x;y) be the component's projected source at the existing instance point y, including its virtual affine coordinate. Write χ_c(z) for the Boolean component equality selector.

The proposed matrix is defined on Boolean component values and then re-extended:

M_A(x,z) = Σ_c χ_c(z) · a_c · M_c(x).

It is not the pointwise product of the old matrix MLE and the mask MLE. That product would generally have component degree two and retain different off-cube cross terms.

**Proposed equivalence statement.** For every valid program, validated statement/header and committed table whose source view is the validated tiling map, F_c is identically zero whenever n_c = 0. Consequently, for every choice of existing operand weights, y and gate-component point z₀,

Σ_c Σ_x χ_c(z₀) M_c(x) F_c(x;y) = Σ_c Σ_x χ_c(z₀) a_c M_c(x) F_c(x;y),

where x ranges over the Boolean source cube. All other gate, permutation, accelerator and commitment checks remain unchanged. Thus the underlying witness relation is unchanged. This is not equality of accepted proof byte strings; the new IOP and its domain-separated transcript differ.

## Why the zero-source hypothesis holds here

The current header check admits a tile for component c only when its selected dyadic count bit is set. A zero count therefore permits no tile for that component. The initial tiling map, rather than unconstrained prover advice, defines its witness source. It is zero at Boolean component c for every local/instance point. Unused committed storage need not itself be zero: without an admissible tile it has no image in that component's source view.

The affine coordinate is also count-dependent. Write x=(x₀,x′), let W_c(x′;y) be the projected non-affine source columns, and define P_n(y)=Σ_{0≤i<n}χ_i(y). The complete augmented source is

F_c(x;y) = (1+x₀)W_c(x′;y) + x₀χ₀(x′)P_{n_c}(y).

Here χ₀(x′) selects source-local index zero; the affine contribution is not simply an unconditional one. For n_c=0, both W_c and P_{n_c} vanish, so F_c is identically zero. An affine convention equal to one for unused components would invalidate the argument. The existing terminal count-prefix support Σ_cχ_c(z)P_{n_c}(y) stays unchanged; it is not the new positivity-mask MLE and must not be multiplied pointwise by that mask.

Counts and header are bound in the statement/transcript before challenges. Derive a_c from that exact validated count vector. Do not derive it from a projected source value, zero gate output, observed host workload, or witness-selected subset. An active component can project to zero at a particular point and must still have a_c = 1. Counts are integers/bit strings; a natural-number cast into a characteristic-two field would retain only parity and is invalid for testing positivity. Recursive nonzero checks must use the authenticated bounded word encoding, e.g. OR of its bits. Let k be the validated instance width, so y has k coordinates. The native bound is n_c ≤ 2^k, and the full-capacity endpoint n_c=2^k is positive whenever representable in the count word; at that endpoint P_{n_c}(y)=1. OR of only the low k bits would miss it. Use the full canonical u32 encoding, or sufficient k+1 bits with the remaining bounds/upper zeros checked. The existing recursive [support gadget](https://github.com/morgana-gpt/zoltraak/blob/52da76253bf64c63fb5994741f73fb3b29380779/src/programs/aggregate/gate.rs#L96-L111) already decomposes Y+1 count bits, where Y is its fixed instance-width bound.

## Sumcheck and degree bounds

The actual source-check matrix factor must include the existing gate-component weight in its Boolean values:

G_A(x,z) = Σ_c χ_c(z) χ_c(z₀) a_c M_c(x).

G_A and the source MLE F are individually multilinear. Their product has individual degree at most two in every source/component variable, so the source-check sumcheck retains its quadratic degree bound and round dimensions. Earlier cubic gate checks and RMFE projection degrees need not change. The active mask is a fixed public coefficient during these checks, not an additional random-coordinate polynomial factor.

The new terminal matrix obligation is

m = Σ_c a_c χ_c(z₀) χ_c(z) M_c(u).

This formula uses original component coordinates; compactly reranking the active set is not the same statement. Multiplying the current terminal matrix value by a mask evaluation is also not this formula.

Native-word, Boolean-bit and mixed source views all use the same component-count/tiling argument. For RMFE, apply the change at the existing original-source contraction after low-instance normalization, not to an intermediate encoded table. An active component with zero constraints or only constant/affine ports must remain active. Keccak/Mul256 source receipts may be masked at zero count, but their existing positive-count accelerator checks and fixed Keccak round-matrix obligations remain intact. With no active components the source-check matrix is zero; entry/permutation/public-boundary checks must still run, and can reject that statement independently.

## Work that can disappear

The prover already forms and folds M_c for active components during source-coordinate rounds. It can use those folded values and literal zeros for inactive components in the new component-axis product. The expensive current reconstruction of inactive matrices is then unnecessary.

A standalone verifier can check the terminal formula by evaluating only active authoritative local roots and applying their original χ_c(z₀)χ_c(z) weights. The actual work is the reachable DAG closure of those roots; shared dependencies prevent assuming a saving proportional to the inactive count. It cannot simply trust the prover's folded numbers or an injected cache. No per-statement graph/key recompilation is mathematically required: keep the fixed program tensor and change the statement-derived functional used to query it.

## Deferred verification, extraction and versioning

The current fresh obligation omits the active set because its matrix functional is statement-independent. The new obligation must retain a binding to the exact statement-derived mask, or to the validated counts from which it is reconstructed. An unchecked privately supplied mask would allow active constraints to disappear and is unacceptable.

Equivalently, the new fresh functional on the original fixed tensor has component weight

W_A(t) = Σ_c a_c χ_c(z₀)χ_c(z)χ_c(t).

W_A is the re-extension of a Boolean product. It is not the pointwise product of the mask MLE and the current factorized weight. Its individual degree is one, so a fold of fixed T against W_A can still use degree-two sumcheck. But the arbitrary active pattern destroys the current per-coordinate factorization. The aggregation prover, recursive circuit, serialized fresh record and extracted verifier must all represent/evaluate this masked weight correctly. A full component-weight table or a sum over active IDs are possible representations; they have different costs and neither is free. Different child masks must retain their own coefficients when claims are batched, rather than being replaced by their union.

If the representation is a list of active IDs, require a bounded, duplicate-free canonical set of original physical IDs, for example a strictly increasing list with each ID below the physical component count. It must include every positive-count component exactly once and exclude zero-count/padded indices under this exact-mask specification. Duplicate selectors cancel in characteristic two, so an unchecked list sum is not set membership. A fixed bitmap likewise needs Boolean entries, the exact physical length and zero cube padding. Either representation must remain bound to the same validated counts.

The current inherited accumulator is a generic point evaluation of the original fixed tensor. Folding masked fresh claims to that kind of accumulator can reintroduce a full-key evaluation at the final generic point. This proposal eliminates the per-execution inactive reconstruction and allows active-only standalone fresh checks; it does not by itself eliminate every global tensor cost in recursive aggregation. Keeping active-only final root work would require a further accumulator/folding design, or statement-specific tensors with corresponding cross-statement handling.

For a fixed statement/header, symbolic extraction can hardcode the mask and active roots. A general recursive verifier must instead authenticate the same mask from the same child counts, including exact zero/nonzero constraints; its old fresh-weight gadget is insufficient. Existing accelerator extraction limitations remain unchanged.

Use a new execution protocol domain/version, versioned fresh/folded record semantics and compatible extraction/aggregation formats. Bind the selection rule and validated statement before Fiat–Shamir challenges; reject cross-version proofs explicitly. The WHIR parameters/security tables need not change merely because the same degree bounds remain, but the revised reduction and its soundness accounting still need review. Proof bytes and potentially protocol-bound key IDs change.

## Assessment

No mathematical obstruction was found under the current validated tiling and affine-prefix conventions. This is a plausible protocol-level fixed-cost reduction. It is not a drop-in implementation optimization: exact mask binding, terminal functional evaluation, aggregation representation and version separation are necessary. Review those interfaces before choosing an implementation or claiming end-to-end aggregation savings.

## Inspected source anchors

All links below name the verified published combined baseline 60d0e473d0f085d80609c4c65236e1531f6aa7dc. Later tracing/allocation changes do not alter these protocol definitions. This document is a reviewed design proposal only; none of the protocol changes described here is implemented.

- Validated count bounds and tile membership: [shape.rs:371–419](https://github.com/morgana-gpt/zoltraak/blob/60d0e473d0f085d80609c4c65236e1531f6aa7dc/src/verifier/shape.rs#L371-L419). Affine prefix and authenticated copy map: [tiling.rs:105–150](https://github.com/morgana-gpt/zoltraak/blob/60d0e473d0f085d80609c4c65236e1531f6aa7dc/src/verifier/tiling.rs#L105-L150).
- Active source folding, count-derived affine entry, and currently required inactive reconstruction: [open.rs:47–134](https://github.com/morgana-gpt/zoltraak/blob/60d0e473d0f085d80609c4c65236e1531f6aa7dc/src/verifier/prover/open.rs#L47-L134). Quadratic terminal check and fresh claim construction: [execution.rs:85–124](https://github.com/morgana-gpt/zoltraak/blob/60d0e473d0f085d80609c4c65236e1531f6aa7dc/src/verifier/execution.rs#L85-L124).
- Current fresh/accumulator representation and final checks: [tensor.rs:55–113](https://github.com/morgana-gpt/zoltraak/blob/60d0e473d0f085d80609c4c65236e1531f6aa7dc/src/verifier/tensor.rs#L55-L113). Authoritative fresh evaluation and selected-root contraction: [matrices.rs:288–365](https://github.com/morgana-gpt/zoltraak/blob/60d0e473d0f085d80609c4c65236e1531f6aa7dc/src/verifier/matrices.rs#L288-L365).
- Current factored fresh weight: [weights.rs:78–98](https://github.com/morgana-gpt/zoltraak/blob/60d0e473d0f085d80609c4c65236e1531f6aa7dc/src/verifier/prover/fold/weights.rs#L78-L98). Reduction to common fixed-tensor point: [fold.rs:63–81](https://github.com/morgana-gpt/zoltraak/blob/60d0e473d0f085d80609c4c65236e1531f6aa7dc/src/verifier/prover/fold.rs#L63-L81). Recursive fresh-weight gadget: [aggregate/fold.rs:212–256](https://github.com/morgana-gpt/zoltraak/blob/60d0e473d0f085d80609c4c65236e1531f6aa7dc/src/programs/aggregate/fold.rs#L212-L256).
- Fixed-statement extraction, version and active-Mul256 limitation: [extract/mod.rs:51–82](https://github.com/morgana-gpt/zoltraak/blob/60d0e473d0f085d80609c4c65236e1531f6aa7dc/src/verifier/extract/mod.rs#L51-L82).
- Counts in statement transcript: [description.rs:292–321](https://github.com/morgana-gpt/zoltraak/blob/60d0e473d0f085d80609c4c65236e1531f6aa7dc/src/description.rs#L292-L321). Program identity and header domain binding: [shape.rs:277–285](https://github.com/morgana-gpt/zoltraak/blob/60d0e473d0f085d80609c4c65236e1531f6aa7dc/src/verifier/shape.rs#L277-L285), [shape.rs:338–356](https://github.com/morgana-gpt/zoltraak/blob/60d0e473d0f085d80609c4c65236e1531f6aa7dc/src/verifier/shape.rs#L338-L356).
